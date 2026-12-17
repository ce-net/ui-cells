use ops_earnings::{now, peer::Roster, Counters, Fleet};
use serde_json::Value;
use std::{fs, io::Read, path::Path};

pub fn read(path: &Path, limit: u64) -> Option<Value> {
    let f = fs::File::open(path).ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    f.take(limit + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > limit {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}
#[derive(Default, Clone, Debug)]
pub struct Thermal {
    pub cpu: Option<f64>,
    pub fan: Option<f64>,
    pub battery: Option<f64>,
    pub usage: Option<f64>,
    pub ram: Option<f64>,
    pub power: Option<bool>,
}
#[derive(Default)]
pub struct LoadSampler {
    previous: Option<(u64, u64)>,
}
impl LoadSampler {
    fn cpu(&mut self, stat: &str) -> Option<f64> {
        // Linux's last two guest fields are already included in user and nice.
        let fields = stat
            .lines()
            .next()?
            .strip_prefix("cpu ")?
            .split_whitespace()
            .take(8)
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        let idle = fields.get(3)?.checked_add(*fields.get(4)?)?;
        let total = fields.iter().try_fold(0u64, |sum, x| sum.checked_add(*x))?;
        let (last_total, last_idle) = self.previous.replace((total, idle))?;
        let delta = total.checked_sub(last_total)?;
        let busy = delta.checked_sub(idle.checked_sub(last_idle)?)?;
        (delta > 0).then(|| 100. * busy as f64 / delta as f64)
    }
    fn ram(info: &str) -> Option<f64> {
        let field = |k: &str| {
            info.lines()
                .find_map(|l| l.strip_prefix(k))?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        };
        let total = field("MemTotal:")?;
        let used = total.checked_sub(field("MemAvailable:")?)?;
        (total > 0).then(|| 100. * used as f64 / total as f64)
    }
    pub fn fill(&mut self, sensors: &mut Thermal) {
        if !cfg!(target_os = "linux") {
            return;
        }
        if let Ok(stat) = fs::read_to_string("/proc/stat") {
            sensors.usage = sensors.usage.or(self.cpu(&stat));
        }
        if let Ok(info) = fs::read_to_string("/proc/meminfo") {
            sensors.ram = sensors.ram.or_else(|| Self::ram(&info));
        }
        if sensors.battery.is_none() {
            sensors.battery = ["BAT0", "BAT1"].iter().find_map(|name| {
                let temp =
                    fs::read_to_string(format!("/sys/class/power_supply/{name}/temp")).ok()?;
                let c = temp.trim().parse::<f64>().ok()? / 10.;
                (-40.0..100.0).contains(&c).then_some(c)
            });
        }
    }
}
impl Thermal {
    pub fn parse(v: &Value, at: u64) -> Self {
        if v["ok"] == false
            || v["updated_unix"]
                .as_u64()
                .or_else(|| v["ts"].as_u64())
                .is_some_and(|t| t.abs_diff(at) > 60)
        {
            return Self::default();
        }
        let sensor = |patterns: &[&str]| {
            v["sensors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| {
                    let name = s["name"].as_str()?.to_lowercase();
                    if patterns.iter().any(|p| name.contains(p)) {
                        s["temp_c"].as_f64()
                    } else {
                        None
                    }
                })
                .reduce(f64::max)
        };
        let get = |names: &[&str]| names.iter().find_map(|name| v[name].as_f64());
        Self {
            cpu: get(&["max_cpu_c", "cpu_temp_c", "cpu_package_c", "cpu_c"])
                .or_else(|| sensor(&["cpu", "package", "coretemp", "tctl"])),
            battery: get(&["battery_temp_c", "battery_c", "bat_temp_c", "bat_c"])
                .or_else(|| sensor(&["bat", "battery"])),
            fan: get(&["fan_rpm", "fan0_rpm"]),
            usage: get(&["cpu_pct", "cpu_usage_pct"]),
            ram: get(&["ram_pct", "memory_pct"]),
            power: v["on_battery"]
                .as_bool()
                .or_else(|| match v["bat_status"].as_str()? {
                    "Discharging" => Some(true),
                    "Charging" | "Full" | "AC" => Some(false),
                    _ => None,
                }),
        }
    }
    fn current(home: &Path) -> Self {
        for p in [
            "/var/lib/ce-os/thermal-live.json".into(),
            "/run/ce-os/thermal-state.json".into(),
            "/var/lib/ce-os/thermal-state.json".into(),
            home.join(".local/state/ce-os/thermal-live.json"),
            home.join(".local/state/ce-net/thermal-state.json"),
        ] {
            if let Some(v) = read(&p, 128 * 1024) {
                if fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|d| d.as_secs() < 60)
                {
                    let sample = Self::parse(&v, now());
                    if sample.cpu.is_some()
                        || sample.fan.is_some()
                        || sample.battery.is_some()
                        || sample.usage.is_some()
                    {
                        return sample;
                    }
                }
            }
        }
        #[cfg(target_os = "macos")]
        if let Ok(out) = std::process::Command::new("/usr/sbin/ioreg")
            .args(["-rn", "AppleSmartBattery", "-d", "1"])
            .output()
        {
            let raw = String::from_utf8_lossy(&out.stdout);
            return Self::apple_battery(&raw);
        }
        Self::default()
    }
    #[cfg(any(test, target_os = "macos"))]
    fn apple_battery(raw: &str) -> Self {
        let field = |name: &str| {
            raw.lines()
                .filter_map(|l| l.trim().split_once(" = "))
                .find(|(k, _)| k.trim_matches('"') == name)
                .map(|(_, v)| v)
        };
        Self {
            battery: field("Temperature")
                .and_then(|v| v.parse::<f64>().ok())
                .map(|v| v / 100.)
                .filter(|v| (-40.0..100.0).contains(v)),
            power: field("ExternalConnected").map(|s| s == "No"),
            ..Default::default()
        }
    }
}

#[derive(Clone, Default, Debug)]
pub struct Slot {
    pub title: String,
    pub node: String,
    pub status: String,
    pub cap: String,
    pub source: String,
    pub site: String,
    pub project: String,
    pub data: String,
    pub open: bool,
}

pub fn site(name: &str) -> String {
    let slug = name
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = slug.trim_matches('.');
    if slug.is_empty() || !slug.chars().any(|c| c.is_ascii_alphabetic()) {
        return String::new();
    }
    format!("ce://site/{}", slug.chars().take(96).collect::<String>())
}
pub fn clean(s: &str) -> String {
    let mut out = String::new();
    let mut tail = s;
    while let Some((prefix, rest)) = tail.split_once("ce://web/") {
        out.push_str(prefix);
        out.push_str("[unnamed site]");
        tail = &rest[rest.find(char::is_whitespace).unwrap_or(rest.len())..];
    }
    out.push_str(tail);
    out.chars().take(8192).collect()
}
fn named_site(d: &Value) -> String {
    ["uri", "ce_uri"]
        .iter()
        .find_map(|k| d[k].as_str().and_then(|s| s.strip_prefix("ce://site/")))
        .filter(|s| {
            s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-._".contains(&c))
        })
        .map(site)
        .unwrap_or_default()
}
fn licensed(dir: &Path) -> bool {
    [
        "LICENSE",
        "LICENSE.md",
        "LICENSE.txt",
        "LICENSE-MIT",
        "LICENSE-APACHE",
    ]
    .iter()
    .any(|file| {
        let p = dir.join(file);
        if !p.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return false;
        }
        let mut buf = Vec::new();
        let Ok(input) = fs::File::open(p) else {
            return false;
        };
        if input.take(4096).read_to_end(&mut buf).is_err() {
            return false;
        }
        let text = String::from_utf8_lossy(&buf).to_lowercase();
        [
            "mit license",
            "permission is hereby granted, free of charge",
            "apache license",
            "gnu general public license",
            "bsd 3-clause",
            "mozilla public license",
            "gnu affero general public license",
        ]
        .iter()
        .any(|m| text.contains(m))
    })
}
impl Slot {
    fn parse(s: &Value, home: &Path) -> Option<Self> {
        let id = s["id"].as_str()?;
        if matches!(id, "root" | "mesh.capabilities") {
            return None;
        }
        let d = &s["data"];
        let repo = d["repo"].as_str().unwrap_or_default();
        let title = clean(s["title"].as_str()?);
        let local = !repo.is_empty()
            && repo
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            && repo != "..";
        let licensed = local && licensed(&home.join("dev").join(repo));
        let payload = d;
        Some(Self {
            node: clean(s["node"].as_str().unwrap_or("local")),
            status: clean(s["status"].as_str().unwrap_or("declared")),
            cap: clean(s["capability"].as_str().unwrap_or(id)),
            source: repo.to_owned(),
            project: if id.starts_with("cell.") {
                clean(s["cell"].as_str().unwrap_or(repo))
            } else {
                String::new()
            },
            site: named_site(d),
            open: licensed,
            data: if payload.is_null() {
                String::new()
            } else {
                clean(&serde_json::to_string_pretty(payload).unwrap_or_default())
            },
            title,
        })
    }
}

#[derive(Clone, Default)]
pub struct Machine {
    pub name: String,
    pub online: bool,
    pub detail: String,
}
#[derive(Default)]
pub struct Mesh {
    pub connected: bool,
    pub capacity: Option<u32>,
    pub models: Vec<(String, std::net::Ipv4Addr)>,
    pub machines: Vec<Machine>,
    pub thermal: Thermal,
    pub slots: Vec<Slot>,
    pub fleet: Fleet,
    pub work: String,
    pub revision: u64,
    pub local: Counters,
}
impl Mesh {
    fn merge_reporters(&mut self, own_name: Option<&str>, is_mac: bool) {
        for name in self.fleet.nodes.keys() {
            self.machines.push(Machine {
                name: name.clone(),
                online: true,
                detail: "Signed report".into(),
            });
        }
        let mut seen = std::collections::BTreeSet::new();
        self.machines.sort_by_key(|n| !n.online);
        // The graph already paints this device. Remove local mount aliases
        // only after merging the signed roster, without changing accounting.
        self.machines.retain(|n| {
            let name = n.name.trim().to_ascii_lowercase();
            !name.is_empty()
                && name != "local"
                && !(is_mac && name == "macbook")
                && !own_name.is_some_and(|own| name.eq_ignore_ascii_case(own))
                && seen.insert(name)
        });
        if self.work.is_empty() {
            if let Some(w) = &self.local.work {
                self.work = format!(
                    "This laptop    {} active    /    {} queued    /    {} done",
                    w.active, w.queued, w.done
                );
            }
        }
    }
    pub fn load(home: &Path, snapshot: Option<&crate::stream::Snapshot>) -> Self {
        let mut mesh = Self::default();
        if let Some(data) = snapshot {
            mesh.connected = true;
            mesh.revision = data.revision;
            for s in data.slots.values() {
                if let Some(slot) = Slot::parse(s, home) {
                    mesh.slots.push(slot)
                }
                let d = &s["data"];
                match s["id"].as_str().unwrap_or_default() {
                    "fleet.workers" => {
                        for m in d["laptops"].as_array().into_iter().flatten() {
                            mesh.machines.push(Machine {
                                name: m["name"].as_str().unwrap_or("CE worker").to_owned(),
                                online: m["online"] == true,
                                detail: m["cpu_inventory"]
                                    .as_str()
                                    .unwrap_or("CE worker")
                                    .to_owned(),
                            })
                        }
                        for m in d["machines"].as_array().into_iter().flatten() {
                            if let Some(node) = m["node"].as_str() {
                                mesh.machines.push(Machine {
                                    name: clean(node),
                                    online: m["online"] == true,
                                    detail: m["os"].as_str().unwrap_or("CE-Net").into(),
                                })
                            }
                        }
                    }
                    "business.earnings" => {
                        mesh.fleet.members =
                            d["fleet"]["members"].as_u64().unwrap_or_default() as usize;
                        mesh.fleet.nodes =
                            serde_json::from_value(d["fleet"]["nodes"].clone()).unwrap_or_default();
                    }
                    "work.queue" => {
                        let local = |name: &str| {
                            d["local"]
                                .as_array()?
                                .iter()
                                .find(|r| r["status"] == name)?["count"]
                                .as_u64()
                        };
                        let n = |s: &str| {
                            d[s].as_u64()
                                .or_else(|| local(s))
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| "—".into())
                        };
                        mesh.work = format!(
                            "{} active    /    {} queued    /    {} done",
                            n("taken"),
                            n("queued"),
                            n("done")
                        );
                    }
                    _ => {}
                }
            }
        }
        mesh.thermal = Thermal::current(home);
        mesh.capacity = crate::control::capacity();
        if cfg!(target_os = "linux") {
            mesh.local = Counters::read(Path::new("/var/lib/ce-os"), now());
        }
        let mut own_name = None;
        if let Some(roster) = Roster::for_home(home) {
            let own =
                fs::read_to_string("/etc/ce-os/ops-identity/sovereign.pub").unwrap_or_default();
            let org =
                fs::read_to_string("/etc/ce-os/ops-identity/owner-root.pub").unwrap_or_default();
            let eligible = !cfg!(target_os = "linux")
                || (org.trim() == roster.org && roster.members.contains_key(own.trim()));
            if eligible {
                // When the server is reachable its signed-viewer policy is authoritative.
                if !mesh.connected {
                    mesh.fleet =
                        roster.collect(&home.join("ce-os/synced/ops-earnings"), &[], now());
                    for name in roster.members.values() {
                        mesh.machines.push(Machine {
                            name: name.clone(),
                            ..Default::default()
                        });
                    }
                }
                for (pk, addr) in &roster.pull {
                    let host = &roster.members[pk];
                    if pk != own.trim() && mesh.fleet.nodes.contains_key(host) {
                        mesh.models.push((host.clone(), *addr.ip()))
                    }
                }
                own_name = roster.members.get(own.trim()).cloned();
            }
        }
        if !mesh.connected {
            for root in [
                "/run/ce-os/cell-registry".into(),
                "/opt/ce-os/cells".into(),
                home.join("dev"),
            ] {
                for f in fs::read_dir(root)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .take(4000)
                {
                    let p = f.path();
                    let doc = if p.is_dir() {
                        p.join(".cell/dna.json")
                    } else if p.extension().is_some_and(|e| e == "json") {
                        p.clone()
                    } else {
                        continue;
                    };
                    let Some(d) = read(&doc, 128 * 1024) else {
                        continue;
                    };
                    let Some(name) = ["cell_id", "name", "cap", "id"]
                        .iter()
                        .find_map(|k| d[k].as_str())
                    else {
                        continue;
                    };
                    let name = clean(name);
                    let repo = f.file_name().to_string_lossy().to_string();
                    mesh.slots.push(Slot {
                        cap: name.clone(),
                        project: name.clone(),
                        site: named_site(&d),
                        title: name,
                        node: "local".into(),
                        source: repo,
                        open: licensed(&p),
                        status: "declared".into(),
                        ..Default::default()
                    });
                }
            }
        }
        mesh.merge_reporters(own_name.as_deref(), cfg!(target_os = "macos"));
        if mesh.work.contains("— active") {
            let count = mesh.slots.iter().filter(|s| s.status == "live").count();
            mesh.work = format!("{count} live views   ·   Queue unavailable   ");
        }
        mesh.slots.sort_by_key(|s| (!s.open, s.title.clone()));
        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn load_uses_intervals_and_available_memory() {
        let mut sampler = LoadSampler::default();
        assert_eq!(sampler.cpu("cpu 10 0 10 40 20 0 0 0"), None);
        assert_eq!(sampler.cpu("cpu 20 0 20 50 30 0 0 0 10 0"), Some(50.));
        assert_eq!(sampler.cpu("cpu 0 0 0 0 0"), None);
        assert_eq!(
            LoadSampler::ram("MemTotal: 1000 kB\nMemAvailable: 250 kB"),
            Some(75.)
        );
    }
    #[test]
    fn own_report_counts_in_fleet_but_does_not_add_a_second_local_node() {
        let mut m = Mesh::default();
        for name in ["defab-host", "peer"] {
            m.machines.push(Machine {
                name: name.into(),
                ..Default::default()
            });
            m.fleet.nodes.insert(name.into(), Counters::default());
        }
        m.local.work = Some(ops_earnings::Work {
            active: 3,
            ..Default::default()
        });
        m.merge_reporters(Some("defab-host"), false);
        assert_eq!(m.fleet.nodes.len(), 2);
        assert_eq!(m.machines.len(), 1);
        assert_eq!(m.machines[0].name, "peer");
        assert!(m.machines[0].online);
        assert!(m.work.contains("3 active"));
    }
    #[test]
    fn mac_mount_is_local_only_on_mac() {
        for is_mac in [true, false] {
            let mut m = Mesh::default();
            for name in ["local", "macbook", "Peer", "peer"] {
                m.machines.push(Machine {
                    name: name.into(),
                    ..Default::default()
                });
            }
            m.merge_reporters(None, is_mac);
            assert_eq!(m.machines.len(), if is_mac { 1 } else { 2 });
            assert_eq!(m.machines.iter().any(|n| n.name == "macbook"), !is_mac);
        }
    }
    #[test]
    fn live_sensors_expire() {
        let v = json!({"updated_unix":100,"fan_rpm":2400,"sensors":[{"name":"BAT0","temp_c":31.0},{"name":"coretemp package","temp_c":67.0}]});
        let t = Thermal::parse(&v, 105);
        assert_eq!(
            (t.cpu, t.fan, t.battery),
            (Some(67.), Some(2400.), Some(31.))
        );
        assert_eq!(Thermal::parse(&v, 165).fan, None);
        let live = json!({"max_cpu_c":73.5,"bat_status":"Discharging","fan_rpm":3500,"bat_c":33});
        let t = Thermal::parse(&live, 100);
        assert_eq!(
            (t.cpu, t.battery, t.power),
            (Some(73.5), Some(33.), Some(true))
        );
        assert_eq!(Thermal::parse(&json!({"max_temp_c":91}), 100).cpu, None);
    }
    #[test]
    fn ioreg_temperature_uses_hundredths() {
        let t = Thermal::apple_battery("\"Temperature\" = 3105\n\"ExternalConnected\" = No");
        assert_eq!(t.battery, Some(31.05));
        assert_eq!(t.power, Some(true));
    }
    #[test]
    fn sites_are_named() {
        assert_eq!(
            named_site(&json!({"ce_uri":"ce://site/build-hub"})),
            "ce://site/build-hub"
        );
        assert!(named_site(&json!({"title":"Local queue"})).is_empty());
        assert_eq!(
            clean("See ce://web/host and more"),
            "See [unnamed site] and more"
        );
        assert_eq!(site("Maker Studio"), "ce://site/maker-studio");
        assert_eq!(site("127.0.0.1:1234"), "");
    }
}
