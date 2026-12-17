//! Shared by the native OPS window and the loopback observatory.
//! Projected revenue never enters the CE balance or voucher paths.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub mod peer;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub const STOPS: [u32; 4] = [0, 50, 500, 5000];
pub const KES_PER_USD: u64 = 130;
pub const ASSUMPTIONS: &str =
    "30 days · USD 0.10/h · 5% reserved · 70% paid use · 65% to owners before costs · KES 130/USD";
pub const GROSS_MICRO_USD: u64 = 30 * 24 * 100_000 * 95 / 100 * 70 / 100;
pub const OWNER_MICRO_USD: u64 = GROSS_MICRO_USD * 65 / 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Money {
    pub kes_cents: u64,
    pub usd_cents: u64,
}
impl Money {
    fn projected(micros: u64) -> Self {
        Self {
            kes_cents: (micros * KES_PER_USD + 5000) / 10_000,
            usd_cents: (micros + 5000) / 10_000,
        }
    }
    pub fn recorded(kes_units: u64) -> Self {
        // Ledger v2 keeps four KES decimal places. Sum before rounding.
        Self {
            kes_cents: (kes_units + 50) / 100,
            usd_cents: (kes_units + 50 * KES_PER_USD) / (100 * KES_PER_USD),
        }
    }
    pub fn display(self) -> String {
        fn formatted(cents: u64) -> String {
            let mut s = String::new();
            let digits = (cents / 100).to_string();
            for (i, c) in digits.chars().enumerate() {
                if i > 0 && (digits.len() - i) % 3 == 0 {
                    s.push(',');
                }
                s.push(c);
            }
            format!("{s}.{:02}", cents % 100)
        }
        format!(
            "KES {}  /  USD {}",
            formatted(self.kes_cents),
            formatted(self.usd_cents)
        )
    }
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Estimate {
    pub gross: Money,
    pub owner: Money,
}
pub fn at_capacity(percent: u32) -> Money {
    Money::projected(OWNER_MICRO_USD * u64::from(percent.min(100)) / 100)
}
pub fn estimate(laptops: u32) -> Estimate {
    let n = u64::from(laptops.min(5000));
    Estimate {
        gross: Money::projected(GROSS_MICRO_USD * n),
        owner: Money::projected(OWNER_MICRO_USD * n),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ledger {
    pub payable: u64,
    pub paid: u64,
    pub paid_jobs: u64,
    pub internal_jobs: u64,
    pub vouchers: u64,
    pub updated_at: u64,
}

impl Ledger {
    fn parse(raw: &str) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(raw).ok()?;
        if v["schema"] != "ce-economy-ledger/v2-real" {
            return None;
        }
        let amount = |k: &str| {
            let n = v[k].as_f64()?;
            (0.0..=100_000_000.0)
                .contains(&n)
                .then(|| (n * 10_000.).round() as u64)
        };
        Some(Self {
            payable: amount("payable_kes")?,
            paid: amount("paid_out_kes")?,
            paid_jobs: v["paid_jobs_served"].as_u64()?,
            internal_jobs: v["org_internal_jobs_served"].as_u64()?,
            vouchers: v["verified_vouchers"].as_u64()?,
            updated_at: v["updated_at"].as_u64()?,
        })
    }
    pub fn read(root: &Path) -> Option<Self> {
        Self::parse(&bounded(&root.join("economy/ledger.json"), 64 * 1024)?)
    }
    pub fn valid(&self, at: u64) -> bool {
        self.updated_at <= at.saturating_add(10)
            && self.payable <= 1_000_000_000_000
            && self.paid <= 1_000_000_000_000
            && [self.paid_jobs, self.internal_jobs, self.vouchers]
                .iter()
                .all(|v| *v <= 1_000_000_000_000)
    }
}

pub(crate) fn bounded(path: &Path, max: u64) -> Option<String> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut s = String::new();
    fs::File::open(path)
        .ok()?
        .take(max + 1)
        .read_to_string(&mut s)
        .ok()?;
    (s.len() as u64 <= max).then_some(s)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Work {
    pub active: u32,
    pub queued: u32,
    pub done: u32,
}

// Newest event wins per job. Never export prompt text, job titles or wallet details.
fn work(path: &Path, now: u64) -> Option<Work> {
    let mut f = fs::File::open(path).ok()?;
    let start = f.metadata().ok()?.len().saturating_sub(128 * 1024);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    f.take(128 * 1024).read_to_end(&mut bytes).ok()?;
    let mut jobs = BTreeMap::new();
    let mut w = Work::default();
    for line in String::from_utf8_lossy(&bytes).lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let (Some(ts), Some(state)) = (v["ts"].as_u64(), v["status"].as_str()) else {
            continue;
        };
        if ts > now + 10 || now.saturating_sub(ts) > 86400 {
            continue;
        }
        let explicit = v
            .get("job_id")
            .or_else(|| v.get("id"))
            .filter(|id| id.is_string() || id.is_number());
        let id = explicit
            .map(|v| format!("job/{v}"))
            .unwrap_or_else(|| format!("event/{}/{}", v["kind"], v["title"]));
        // CE desktop log_job has no id. Each completion is an event, and
        // supersedes a previous running state for the same kind and title.
        let state = if explicit.is_none() && matches!(state, "done" | "completed") {
            w.done += 1;
            "finished"
        } else {
            state
        };
        let entry = jobs.entry(id).or_insert((0, String::new()));
        if ts >= entry.0 {
            *entry = (ts, state.to_owned())
        }
    }
    for (ts, state) in jobs.values() {
        match state.as_str() {
            "running" | "active" | "started" if now.saturating_sub(*ts) <= 300 => w.active += 1,
            "queued" | "pending" if now.saturating_sub(*ts) <= 300 => w.queued += 1,
            "done" | "completed" => w.done += 1,
            _ => (),
        }
    }
    Some(w)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counters {
    pub ledger: Option<Ledger>,
    pub work: Option<Work>,
}
impl Counters {
    pub fn read(root: &Path, at: u64) -> Self {
        Self {
            ledger: Ledger::read(root).filter(|l| l.valid(at)),
            work: work(&root.join("jobs/jobs.jsonl"), at),
        }
    }
}

#[derive(Default, Clone, Debug, Serialize)]
pub struct Fleet {
    pub members: usize,
    pub nodes: BTreeMap<String, Counters>,
}
#[derive(Default, Clone, Debug, Serialize)]
pub struct Totals {
    pub vouchers: u64,
    pub ledgers: usize,
    pub jobs: usize,
    pub payable: Money,
    pub paid: Money,
    pub paid_jobs: u64,
    pub internal_jobs: u64,
    pub work: Work,
}
impl Fleet {
    pub fn totals(&self) -> Totals {
        let mut t = Totals::default();
        let (mut payable, mut paid) = (0, 0);
        for row in self.nodes.values() {
            if let Some(l) = &row.ledger {
                t.ledgers += 1;
                payable += l.payable;
                paid += l.paid;
                t.paid_jobs += l.paid_jobs;
                t.vouchers += l.vouchers;
                t.internal_jobs += l.internal_jobs;
            }
            if let Some(w) = &row.work {
                t.jobs += 1;
                t.work.active += w.active;
                t.work.queued += w.queued;
                t.work.done += w.done;
            }
        }
        t.payable = Money::recorded(payable);
        t.paid = Money::recorded(paid);
        t
    }
    pub fn goal(&self) -> u32 {
        STOPS
            .into_iter()
            .find(|&n| n as usize > self.nodes.len())
            .unwrap_or(5000)
    }
}

#[cfg(test)]
mod tests;
