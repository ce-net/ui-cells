//! The slow mesh calls refresh independently of disk, tmux and the LAN.
use crate::compose::{place, Slot, Tree};
use crate::discovery::{entries, json_file, read, text, Discovery};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::Path,
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    process::Command,
    time::{sleep, timeout},
};

fn plan(home: &Path) -> Slot {
    let dir = home.join("dev/ecosystem/plan");
    let mut slot = Slot::new(
        "business.plans",
        "Nairobi Compute Cloud",
        "plan.business.nairobi@1",
        json!({}),
    );
    let latest = entries(&dir).into_iter().rev().find(|p| {
        p.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with("NAIROBI-COMPUTE-BUSINESS-PLAN") && s.ends_with(".md"))
    });
    let Some(path) = latest else {
        slot.missing("No Nairobi business plan in ecosystem/plan");
        return slot;
    };
    let Some(doc) = read(&path) else {
        slot.missing("Plan cannot be read");
        return slot;
    };
    let clean = |s: &str| s.replace(['*', '`'], "").trim().to_string();
    let mut tasks = vec![];
    for line in doc.lines().map(str::trim) {
        if let Some((mark, body)) = line.strip_prefix("- [").and_then(|s| s.split_once("] ")) {
            if !matches!(mark, "x" | "X" | " ") {
                continue;
            }
            let body = clean(body);
            let (label, description) = body.split_once(": ").unwrap_or((&body, ""));
            tasks.push(json!({"title":label,"description":description,"done":mark!=" "}));
        }
    }
    let line = |term: &str| doc.lines().find(|s| s.contains(term)).map(clean);
    let economics: Vec<_> = doc
        .lines()
        .filter(|s| s.starts_with("| **"))
        .map(|s| {
            s.trim_matches('|')
                .split('|')
                .map(clean)
                .collect::<Vec<_>>()
        })
        .collect();
    slot.data = json!({"source":path.file_name().and_then(|s|s.to_str()),
        "updated":line("Updated:").and_then(|s|s.split_once(": ").map(|(_,date)|date.to_string())),
        "tasks":tasks,"vision":line("Canonical Vision:"),"free":line("Free Tier"),
        "paid":line("Paid Priority Tier"),"police":line("Allocate"),"payments":line("Phase 1"),
        "projections":economics});
    slot
}

fn benchmark(home: &Path) -> Slot {
    let mut s = Slot::new(
        "fleet.qwen4.bench",
        "Qwen4 inference",
        "ai.llm.qwen4.bench@1",
        json!({}),
    );
    let path = home.join("dev/ecosystem/plan/qwen4-2laptop-bench-latest.json");
    if let Some(results) = json_file(&path).filter(|v| v.is_object() || v.is_array()) {
        s.data = json!({"results":results});
    } else {
        s.missing("Waiting for qwen4-2laptop-bench-latest.json");
    }
    s
}

/// Bounded stdout and wall clock, including waiting for the command to exit.
/// Never interpolate shell code or choose a command from an advertisement.
async fn command(program: &str, args: &[&str], seconds: u64) -> Option<String> {
    timeout(Duration::from_secs(seconds), async {
        let mut child = Command::new(program)
            .args(args)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let mut out = String::new();
        child
            .stdout
            .take()?
            .take(1024 * 1024)
            .read_to_string(&mut out)
            .await
            .ok()?;
        if out.len() >= 1024 * 1024 {
            return None;
        }
        child.wait().await.ok()?.success().then_some(out)
    })
    .await
    .ok()
    .flatten()
}

async fn ce(api: &str, op: &str, body: &str, node: &str) -> Option<Value> {
    let mut args = vec!["cell", "call", api, op, body];
    if !node.is_empty() {
        args.extend(["--on", node]);
    }
    let out = command("ce", &args, 8).await?;
    let v: Value = serde_json::from_str(&out).ok()?;
    Some(v.get("Ok").cloned().unwrap_or(v))
}

/// One poller per currently mounted node. Serialize bursts from a large mesh
/// through two permits, independent of the fast LAN and disk refresh.
pub struct Remote {
    cache: Arc<Mutex<BTreeMap<String, Option<Value>>>>,
    jobs: Mutex<BTreeMap<String, tokio::task::JoinHandle<()>>>,
    permits: Arc<tokio::sync::Semaphore>,
}

impl Default for Remote {
    fn default() -> Self {
        Self {
            cache: Default::default(),
            jobs: Default::default(),
            permits: Arc::new(tokio::sync::Semaphore::new(2)),
        }
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        for job in self.jobs.get_mut().unwrap().values() {
            job.abort();
        }
    }
}

impl Remote {
    fn sync_targets(&self, mounts: &std::collections::BTreeSet<String>) {
        let mut wanted = vec!["foreman", "queue", "market"];
        for node in mounts {
            if node.len() <= 64
                && !node.starts_with('-')
                && node.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            {
                wanted.push(if node == "ops-1" {
                    "foreman-ops-1"
                } else {
                    node.as_str()
                });
            }
        }
        let mut jobs = self.jobs.lock().unwrap();
        jobs.retain(|key, job| {
            if wanted.contains(&key.as_str()) {
                return true;
            }
            job.abort();
            self.cache.lock().unwrap().remove(key);
            false
        });
        for name in wanted {
            if jobs.contains_key(name) {
                continue;
            }
            let node = name.to_string();
            let cache = self.cache.clone();
            let permits = self.permits.clone();
            let job = tokio::spawn(async move {
                let mut last_watch: Option<(std::time::Instant, Value)> = None;
                loop {
                    let permit = permits.acquire().await.unwrap();
                    let mut response = match node.as_str() {
                        "market" => ce("ce.compute-market", "PublicInventory", "null", "").await,
                        "queue" => {
                            ce(
                                "work.queue",
                                "List",
                                r#"{"tenant":"foreman","state":"queued"}"#,
                                "foreman-ops-1",
                            )
                            .await
                        }
                        "foreman" => command("foreman", &["who", "--json", "--no-sessions"], 7)
                            .await
                            .and_then(|s| serde_json::from_str(&s).ok()),
                        _ => ce("cells.watch", "State", "null", &node)
                            .await
                            .filter(|v| v["cells"].is_array()),
                    };
                    drop(permit);
                    // A silent watcher is not evidence every service left.
                    // Keep named, offline slots briefly, with no process count.
                    if let Some(v) = response.as_ref().filter(|v| v["cells"].is_array()) {
                        last_watch = Some((std::time::Instant::now(), v.clone()));
                    } else if let Some((at, v)) = &last_watch {
                        if at.elapsed() < Duration::from_secs(120) {
                            let mut stale = v.clone();
                            stale["stale"] = json!(true);
                            for cell in stale["cells"]
                                .as_array_mut()
                                .unwrap()
                                .iter_mut()
                                .filter(|c| c.is_object())
                            {
                                cell["processes"] = Value::Null;
                                cell["online"] = json!(false);
                            }
                            response = Some(stale);
                        }
                    }
                    cache.lock().unwrap().insert(node.clone(), response);
                    sleep(Duration::from_secs(
                        if matches!(node.as_str(), "market" | "queue") {
                            60
                        } else {
                            20
                        },
                    ))
                    .await;
                }
            });
            jobs.insert(name.into(), job);
        }
    }
}

async fn get_json(client: &reqwest::Client, url: String) -> Option<Value> {
    let mut response = client.get(url).send().await.ok()?.error_for_status().ok()?;
    let mut bytes = vec![];
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 32 * 1024 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).ok()
}

async fn worker(client: &reqwest::Client, ip: &str, cpu: &str, memory: u32) -> Value {
    let (health, qwen) = tokio::join!(
        get_json(client, format!("http://{ip}:18635/health")),
        get_json(client, format!("http://{ip}:19653/health"))
    );
    let health = health.unwrap_or_default();
    json!({"ip":ip,"cpu_inventory":cpu,"memory_gb_inventory":memory,
        "online":health["state"]=="online","cores":health["cores"].as_u64(),
        "caps":health["caps"].as_array().into_iter().flatten().filter_map(Value::as_str).take(40).collect::<Vec<_>>(),
        "qwen":qwen.is_some_and(|q| q["status"]=="ok")})
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(950))
        .build()
        .expect("HTTP client")
}

async fn local_queue(home: &Path) -> Option<Value> {
    let db = home.join(".local/state/ce-dotcell/foreman-queue.sqlite3");
    if !db.is_file() {
        return None;
    }
    let sql = "SELECT status, count(*) AS count FROM work_items GROUP BY status ORDER BY status";
    let file = db.to_str()?;
    let out = match command("sqlite3", &["-readonly", "-json", file, sql], 2).await {
        Some(out) => out,
        // A checkpointed WAL database without -shm cannot always be
        // opened read-only. Never ignore a live WAL to work around that.
        None if !Path::new(&format!("{file}-wal")).exists() => {
            command(
                "sqlite3",
                &[
                    "-readonly",
                    "-json",
                    &format!("file:{file}?immutable=1"),
                    sql,
                ],
                2,
            )
            .await?
        }
        None => return None,
    };
    if out.trim().is_empty() {
        Some(json!([]))
    } else {
        serde_json::from_str(&out).ok()
    }
}

pub async fn collect(home: &Path, remote: &Remote, client: Option<&reqwest::Client>) -> Tree {
    let path = home.to_path_buf();
    let disk = tokio::task::spawn_blocking(move || {
        (Discovery::scan(&path), plan(&path), benchmark(&path))
    });
    let local = async {
        if let Some(client) = client {
            let (a, b, sessions, queue) = tokio::join!(
                worker(client, "192.168.100.10", "i9-10885H", 31),
                worker(client, "192.168.100.11", "i7-10750H", 15),
                command(
                    "tmux",
                    &["list-sessions", "-F", "#{session_name}|#{session_activity}"],
                    2
                ),
                local_queue(home)
            );
            (vec![a, b], sessions, queue)
        } else {
            (vec![], None, None)
        }
    };
    let (laptops, sessions, local_queue) = local.await;
    let (mut d, plan, bench) = disk.await.expect("local discovery");
    place(&mut d.tree, plan, vec![]);
    place(&mut d.tree, bench, vec![]);
    if client.is_some() {
        remote.sync_targets(&d.nodes);
    }
    let cache = remote.cache.lock().unwrap();
    let get = |key: &str| {
        cache
            .get(key)
            .and_then(Option::as_ref)
            .unwrap_or(&Value::Null)
    };
    let mut machines = vec![];
    for (target, result) in cache.iter() {
        if matches!(target.as_str(), "queue" | "market" | "foreman") {
            continue;
        }
        let machine = result.as_ref().unwrap_or(&Value::Null);
        let ok = machine["cells"].is_array() && machine["stale"] != true;
        let node = text(machine, &["name"]).unwrap_or(target);
        if machine["cells"].is_array() {
            d.watched(node, &machine["cells"]);
        }
        machines.push(json!({"node":node,"online":ok,"os":text(machine,&["os"])}));
    }

    for laptop in &laptops {
        if let Some(ip) = laptop["ip"].as_str() {
            for cap in laptop["caps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                d.advertise(
                    &json!({"name":cap,"provides":[cap]}),
                    ip,
                    "",
                    "worker",
                    laptop["online"] != true,
                );
            }
        }
    }
    let mut fleet = Slot::new(
        "fleet.workers",
        "Worker fleet",
        "machine.stats@1",
        json!({"laptops":laptops,"mounts":d.nodes,"machines":machines}),
    );
    if !laptops.iter().any(|l| l["online"] == true) {
        fleet.missing("No CE OS workers answered");
    }
    place(&mut d.tree, fleet, vec![]);

    let agents:Vec<_> = get("foreman").as_array().into_iter().flatten().filter_map(|r| {
        Some(json!({"name":text(r,&["name"])?,"model":text(r,&["model"]),"state":text(r,&["state"])}))
    }).collect();
    let lanes: Vec<_> = sessions
        .as_deref()
        .unwrap_or("")
        .lines()
        .filter_map(|l| {
            let (name, at) = l.split_once('|')?;
            Some(json!({"name":name,"activity":at.parse::<u64>().ok()?}))
        })
        .collect();
    let mut loops = Slot::new(
        "agents.loops",
        "AI sessions",
        "ai.agents.loops@1",
        json!({"sessions":lanes,"foreman":agents,"worktrees":d.worktrees}),
    );
    if sessions.is_none() && agents.is_empty() {
        loops.missing("No session source answered");
    }
    place(&mut d.tree, loops, vec![]);

    let q = get("queue");
    let mut queue = Slot::new(
        "work.queue",
        "Work queue",
        "work.queue@1",
        json!({"local":local_queue,"queued":q["queued"].as_u64(),"taken":q["taken"].as_u64(),"done":q["done"].as_u64()}),
    );
    if !q["queued"].is_number() {
        queue.missing("work.queue on foreman-ops-1 did not answer");
    }
    place(&mut d.tree, queue, vec![]);

    let m = get("market");
    let mut market = Slot::new(
        "market.compute",
        "Compute market",
        "ce.compute-market@1",
        json!({"providers":m["online_providers"].as_u64(),"units":m["total_bookable_units"].as_u64(),
            "observed_at":m["observed_at_s"].as_u64()}),
    );
    if !m["online_providers"].is_number() {
        market.missing("No public inventory from ce.compute-market");
    }
    place(&mut d.tree, market, vec![]);
    d.tree
}

pub async fn rss_kb() -> Option<u64> {
    command(
        "ps",
        &["-o", "rss=", "-p", &std::process::id().to_string()],
        1,
    )
    .await?
    .trim()
    .parse()
    .ok()
}
