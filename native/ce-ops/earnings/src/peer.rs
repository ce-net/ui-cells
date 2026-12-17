//! CE cluster replicates small files. The drive is untrusted input. Provision
//! org and full public keys separately from the owner-controlled CE inventory.
use super::{bounded, Counters, Fleet};
use ed25519_dalek::{pkcs8::DecodePrivateKey, Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const DOMAIN: &[u8] = b"ce-net/ops/snapshot/v1\0";
pub const TTL: u64 = 60;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Roster {
    pub org: String,
    pub members: BTreeMap<String, String>,
    /// Mac-only pull endpoints from the protected CE owner inventory.
    /// An absent entry means passive, synced-drive delivery.
    #[serde(default)]
    pub pull: BTreeMap<String, std::net::SocketAddrV4>,
}

fn key(s: &str) -> Option<VerifyingKey> {
    let pk = VerifyingKey::from_bytes(&hex::decode(s).ok()?.try_into().ok()?).ok()?;
    (!pk.is_weak() && hex::encode(pk.to_bytes()) == s).then_some(pk)
}
impl Roster {
    pub fn for_home(home: &Path) -> Option<Self> {
        let path = home.join(".config/ce-os/ops-fleet.json");
        let path = if cfg!(target_os = "linux") && !path.exists() {
            "/etc/ce-os/ops-fleet.json".into()
        } else {
            path
        };
        let roster = Self::read(&path);
        if roster.is_none() && path.exists() {
            eprintln!("Invalid CE fleet configuration at {}", path.display())
        }
        roster
    }
    pub fn read(path: &Path) -> Option<Self> {
        let roster: Self = serde_json::from_str(&bounded(path, 1024 * 1024)?).ok()?;
        key(&roster.org)?;
        let names: BTreeSet<_> = roster.members.values().collect();
        if roster.members.len() > 5000
            || !roster.pull.iter().all(|(pk, addr)| {
                roster.members.contains_key(pk)
                    && (addr.ip().is_private()
                        || matches!(addr.ip().octets(), [100, 64..=127, _, _]))
                    && addr.port() != 0
            })
            || names.len() != roster.members.len()
            || !roster.members.iter().all(|(k, v)| {
                key(k).is_some()
                    && !v.is_empty()
                    && v.len() <= 63
                    && v.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
            })
        {
            return None;
        }
        Some(roster)
    }

    pub fn collect(&self, drive: &Path, extra: &[String], at: u64) -> Fleet {
        let mut rows = BTreeMap::new();
        let mut add = |line: &str| {
            let Some(report) = self.verify(line, at) else {
                return;
            };
            let name = &self.members[&report.node];
            let row = rows.entry(name.clone()).or_insert((0, Counters::default()));
            if report.ts > row.0 {
                *row = (report.ts, report.counters)
            }
        };
        for pk in self.members.keys() {
            if let Some(raw) = bounded(&drive.join(format!("{pk}.json")), 4096) {
                add(&raw)
            }
        }
        for line in extra {
            add(line)
        }
        Fleet {
            members: self.members.len(),
            nodes: rows.into_iter().map(|(k, (_, v))| (k, v)).collect(),
        }
    }

    fn verify(&self, line: &str, at: u64) -> Option<Report> {
        if line.len() > 4096 {
            return None;
        }
        let e: Envelope = serde_json::from_str(line).ok()?;
        let r = e.report;
        if r.org != self.org
            || !self.members.contains_key(&r.node)
            || r.ts > at.saturating_add(10)
            || at.saturating_sub(r.ts) > TTL
        {
            return None;
        }
        if r.counters.ledger.as_ref().is_some_and(|l| !l.valid(r.ts))
            || r.counters
                .work
                .as_ref()
                .is_some_and(|w| [w.active, w.queued, w.done].into_iter().any(|v| v > 131072))
        {
            return None;
        }
        let sig = Signature::from_slice(&hex::decode(e.signature).ok()?).ok()?;
        key(&r.node)?.verify_strict(&r.bytes(), &sig).ok()?;
        Some(r)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    report: Report,
    signature: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    org: String,
    node: String,
    ts: u64,
    counters: Counters,
}
impl Report {
    fn bytes(&self) -> Vec<u8> {
        let mut input = DOMAIN.to_vec();
        serde_json::to_writer(&mut input, self).expect("fixed report schema");
        input
    }
}

pub struct Publisher {
    org: String,
    signer: SigningKey,
}
impl Publisher {
    pub fn load(credential: &Path, identity: &Path) -> Option<Self> {
        let pem = bounded(credential, 1024)?;
        let signer = SigningKey::from_pkcs8_pem(&pem).ok();
        let org = bounded(&identity.join("owner-root.pub"), 128)?
            .trim()
            .to_owned();
        key(&org)?;
        let p = Self {
            org,
            signer: signer?,
        };
        (p.node() == bounded(&identity.join("sovereign.pub"), 128)?.trim()).then_some(p)
    }
    pub fn node(&self) -> String {
        hex::encode(self.signer.verifying_key().to_bytes())
    }
    pub fn sign(&self, ts: u64, counters: Counters) -> String {
        let report = Report {
            org: self.org.clone(),
            node: self.node(),
            ts,
            counters,
        };
        let signature = hex::encode(self.signer.sign(&report.bytes()).to_bytes());
        serde_json::to_string(&Envelope { report, signature }).expect("fixed envelope schema")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn signer(n: u8) -> Publisher {
        Publisher {
            org: hex::encode(SigningKey::from_bytes(&[30; 32]).verifying_key().to_bytes()),
            signer: SigningKey::from_bytes(&[n; 32]),
        }
    }
    #[test]
    fn validate_org_origin_time_integrity_and_count_once() {
        let p = signer(1);
        let mut roster = Roster {
            org: p.org.clone(),
            pull: BTreeMap::new(),
            members: [(p.node(), "alpha".into())].into(),
        };
        let mut c = Counters::default();
        let raw = p.sign(100, c.clone());
        assert!(roster.verify(&raw, 160).is_some());
        assert!(roster.verify(&raw, 161).is_none());
        assert!(roster.verify(&raw, 89).is_none());
        assert!(roster
            .verify(&raw.replace("\"ts\":100", "\"ts\":99"), 100)
            .is_none());
        assert!(roster
            .verify(&signer(2).sign(100, c.clone()), 100)
            .is_none());
        c.ledger = Some(Default::default());
        let newer = p.sign(101, c);
        let f = roster.collect(
            Path::new("/nonexistent"),
            &[newer.clone(), raw.clone(), newer],
            103,
        );
        assert_eq!(f.nodes.len(), 1);
        assert_eq!(f.totals().ledgers, 1);
        roster.org = signer(3).node();
        assert!(roster.verify(&raw, 100).is_none());
    }
}
