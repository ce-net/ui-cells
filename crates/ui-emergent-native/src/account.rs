//! Device-scoped community records. Only votes and requested features go
//! to the CE drive. Chat history and model context remain in the user profile.
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
const DOMAIN: &[u8] = b"ce-net/twin/community/v1\0";

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub account: String,
    pub at: u64,
    pub kind: String,
    pub target: String,
    pub text: String,
}
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Signed {
    pub record: Record,
    signature: String,
}
fn bytes(r: &Record) -> Vec<u8> {
    let mut b = DOMAIN.to_vec();
    serde_json::to_writer(&mut b, r).unwrap();
    b
}
impl Signed {
    pub fn valid(&self) -> bool {
        let Ok(pk) = hex::decode(&self.record.account) else {
            return false;
        };
        let Ok(pk) = <[u8; 32]>::try_from(pk) else {
            return false;
        };
        let Ok(key) = VerifyingKey::from_bytes(&pk) else {
            return false;
        };
        let Ok(raw) = hex::decode(&self.signature) else {
            return false;
        };
        let Ok(sig) = Signature::from_slice(&raw) else {
            return false;
        };
        !key.is_weak()
            && hex::encode(pk) == self.record.account
            && self.record.text.len() <= 8192
            && key.verify_strict(&bytes(&self.record), &sig).is_ok()
    }
}

pub struct Device {
    pub public: String,
    signer: SigningKey,
    dir: PathBuf,
    drive: PathBuf,
}
impl Device {
    pub fn load(home: &Path) -> io::Result<Self> {
        let dir = home.join(".local/share/ce-chat/twin");
        fs::create_dir_all(&dir)?;
        let drive = home.join("ce-os/synced/community");
        // CE's normal user node key, never the owner-root or system signing key.
        let primary = home.join("Library/Application Support/ce/identity/node.key");
        let linux = home.join(".local/share/ce/identity/node.key");
        let path = if cfg!(target_os = "macos") && (primary.is_file() || !linux.is_file()) {
            primary
        } else {
            linux
        };
        if !path.exists() {
            fs::create_dir_all(path.parent().unwrap())?;
            let mut seed = [0; 32];
            fs::File::open("/dev/urandom")?.read_exact(&mut seed)?;
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&path)?
                .write_all(&seed)?;
        }
        let seed: [u8; 32] = fs::read(path)?
            .try_into()
            .map_err(|_| io::Error::other("CE node key must be 32 bytes"))?;
        let signer = SigningKey::from_bytes(&seed);
        Ok(Self {
            public: hex::encode(signer.verifying_key().to_bytes()),
            signer,
            dir,
            drive,
        })
    }
    pub fn set_owner(&self, name: &str) -> io::Result<()> {
        if !name.chars().all(|c| c.is_alphabetic() || " -".contains(c)) || name.len() > 60 {
            return Err(io::Error::other("Invalid display name"));
        }
        fs::write(self.dir.join(format!("{}.name", self.public)), name)
    }
    pub fn owner(&self) -> String {
        fs::read_to_string(self.dir.join(format!("{}.name", self.public)))
            .ok()
            .map(|s| s.trim().chars().take(60).collect::<String>())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Device owner".into())
    }
    pub fn write(&self, kind: &str, target: &str, text: &str) -> io::Result<Signed> {
        let text = text.trim();
        if text.is_empty() || text.len() > 8192 || target.len() > 256 {
            return Err(io::Error::other("Enter a shorter message"));
        }
        let shared = matches!(kind, "vote" | "feature");
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let record = Record {
            account: self.public.clone(),
            at,
            kind: kind.into(),
            target: target.into(),
            text: text.into(),
        };
        let signature = hex::encode(self.signer.sign(&bytes(&record)).to_bytes());
        let signed = Signed { record, signature };
        let folder = if shared { &self.drive } else { &self.dir };
        fs::create_dir_all(folder)?;
        let file = folder.join(format!("{}-{}.json", at, &signed.signature[..24]));
        let temp = file.with_extension("tmp");
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&temp)?;
        serde_json::to_writer(&mut f, &signed)?;
        fs::rename(temp, file)?;
        Ok(signed)
    }
    pub fn history(&self) -> Vec<Record> {
        let mut rows: Vec<_> = records(&self.dir)
            .filter(|r| {
                r.account == self.public
                    && matches!(r.kind.as_str(), "message" | "reply" | "notice")
            })
            .collect();
        rows.sort_by_key(|r| (r.at, r.kind != "message"));
        rows
    }
}

fn records(dir: &Path) -> impl Iterator<Item = Record> {
    let mut files: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| {
            f.file_type().is_ok_and(|t| t.is_file())
                && f.path().extension().is_some_and(|e| e == "json")
        })
        .map(|f| f.path())
        .collect();
    files.sort();
    files.into_iter().filter_map(|file| {
        let record: Signed = serde_json::from_value(crate::mesh::read(&file, 32768)?).ok()?;
        let canonical = format!(
            "{}-{}.json",
            record.record.at,
            record.signature.chars().take(24).collect::<String>()
        );
        (file.file_name()?.to_str()? == canonical && record.valid()).then_some(record.record)
    })
}
#[derive(Default)]
pub struct Community {
    pub votes: BTreeMap<(String, String), bool>,
    pub requests: Vec<Record>,
}
impl Community {
    pub fn read(home: &Path) -> Self {
        let mut c = Self::default();
        let mut rows: Vec<_> = records(&home.join("ce-os/synced/community")).collect();
        rows.sort_by_key(|r| r.at);
        for r in rows {
            if r.at / 1000 > ops_earnings::now() + 60 {
                continue;
            }
            match r.kind.as_str() {
                "vote" if !r.target.is_empty() && matches!(r.text.as_str(), "up" | "undo") => {
                    c.votes.insert((r.target, r.account), r.text == "up");
                }
                "feature" => c.requests.push(r),
                _ => {}
            }
        }
        c
    }
    pub fn count(&self, target: &str) -> usize {
        self.votes
            .iter()
            .filter(|((app, _), on)| app == target && **on)
            .count()
    }
}

pub fn ask(
    home: &Path,
    prompt: &Signed,
    history: &[Record],
    owner: &str,
    endpoint: std::net::Ipv4Addr,
) -> Result<String, String> {
    let mut messages = vec![
        json!({"role":"system","content":format!("You are Kindly, the CE-Net AI and Foreman assistant. {owner} is the human owner. Help people build things and find open-source builders. Use ce://site/<name> for sites. Never claim to have executed actions.")}),
    ];
    for msg in history
        .iter()
        .skip(history.len().saturating_sub(12))
        .filter(|r| r.kind != "notice" && r.target == prompt.record.target)
    {
        messages.push(
            json!({"role":if msg.kind=="message"{"user"}else{"assistant"},"content":msg.text}),
        );
    }
    let response = ureq::AgentBuilder::new()
        .redirects(0)
        .build()
        .post(&format!("http://{endpoint}:19653/v1/chat/completions"))
        .timeout(Duration::from_secs(60))
        .send_json(json!({"model":"qwen4","messages":messages,"max_tokens":800}))
        .ok()
        .and_then(|r| serde_json::from_reader::<_, Value>(r.into_reader().take(512 * 1024)).ok());
    if let Some(answer) = response
        .as_ref()
        .and_then(|r| r["choices"][0]["message"]["content"].as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return Ok(crate::mesh::clean(answer));
    }
    let id = format!("twin-{}", &prompt.signature[..16]);
    let item = json!({"ref_id":id,"kind":"kindly","ts":prompt.record.at/1000,"node_id":prompt.record.account,
        "request":prompt.record.text,"signed":prompt,"app_slug":"digital-twin"});
    let queue = home.join(".local/share/ce-chat/foreman-escalations.jsonl");
    Err(
        match fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(queue)
            .and_then(|mut f| writeln!(f, "{item}"))
        {
            Ok(()) => format!("Qwen is offline. Saved to the Foreman queue · {id}"),
            Err(_) => {
                "Qwen and the Foreman queue are unavailable. Your message is saved here.".into()
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn votes_belong_to_device_and_private_chat_stays_local() {
        let dir = tempfile::tempdir().unwrap();
        let a = Device::load(dir.path()).unwrap();
        assert_eq!(a.owner(), "Device owner");
        a.set_owner("Leif").unwrap();
        let mut s = a.write("vote", "builder", "up").unwrap();
        assert!(s.valid());
        s.record.text = "undo".into();
        assert!(!s.valid());
        a.write("message", "kindly", "hello").unwrap();
        a.write("feature", "builder", "Add offline mode").unwrap();
        let b = Device::load(dir.path()).unwrap();
        assert_eq!(b.owner(), "Leif");
        assert_eq!(a.public, b.public);
        assert_eq!(b.history().len(), 1);
        let c = Community::read(dir.path());
        assert_eq!(c.count("builder"), 1);
        assert_eq!(c.requests.len(), 1);
        b.write("vote", "builder", "undo").unwrap();
        assert_eq!(Community::read(dir.path()).count("builder"), 0)
    }
}
