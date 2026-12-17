use ce_gate::ce_cap::{Caveats, Resource, SignedCapability};
use ce_gate::ce_identity::Identity;
use reqwest::{Client, Response, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, time::Duration};
use tempfile::tempdir;
use tokio::{net::TcpListener, time::timeout};
use ui_emergent::{
    compose::Manifest,
    contract::{Viewer, API, VIEWS},
    discovery::Discovery,
    serve, Config,
};

fn write(home: &Path, file: &str, value: Value) {
    let path = home.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, value.to_string()).unwrap();
}

#[test]
fn grants_are_checked_and_never_widened_by_a_child() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let root = Identity::from_secret_bytes(&[11; 32]);
    let viewer = Identity::from_secret_bytes(&[12; 32]);
    fs::create_dir(home.join("identity")).unwrap();
    fs::write(home.join("identity/node.key"), [12; 32]).unwrap();
    let grant = SignedCapability::issue(
        &root,
        viewer.node_id(),
        vec![
            VIEWS[0].needs.into(),
            "room:read".into(),
            format!("{API}:where:node=local"),
        ],
        Resource::Any,
        Caveats {
            not_after: ui_chain::now_s() as u64 + 90,
            ..Default::default()
        },
        1,
        None,
    );
    fs::write(
        home.join("grant.hex"),
        ce_gate::ce_cap::encode_chain(&[grant]),
    )
    .unwrap();
    let auth = Viewer::Grant {
        dir: home.to_owned(),
        root: root.node_id(),
        gate: Box::new(ce_gate::Gate::new(root.node_id(), vec![])),
    };
    let mut discovery = Discovery::scan(home);
    let data = json!({"name":"room","ui":{"needs":"room:read","views":[
        {"title":"Allowed","slot":"fleet"},{"title":"Redacted","needs":"secret:read"}]}});
    for node in ["local", "away"] {
        discovery.advertise(&data, node, "room", "test", false);
    }
    let local = Manifest::resolve(&discovery.tree, &Viewer::Local.caller().unwrap(), 1);
    assert_eq!(local.capability_count, 0);
    let m = Manifest::resolve(&discovery.tree, &auth.caller().unwrap(), 2);
    assert_eq!(m.capability_count, 1);
    let s = m.slots.iter().find(|s| s.title == "Allowed").unwrap();
    assert_eq!(s.region, "fleet");
    assert!(!serde_json::to_string(&m).unwrap().contains("Redacted"));
    assert!(local.bundle(&s.module.file).is_none());
    assert!(m.bundle(&s.module.file).is_some());
    fs::write(home.join("grant.hex"), "broken").unwrap();
    assert!(auth.caller().is_err());
}

#[test]
fn real_dialects_duplicate_names_and_offline_beacons() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    for file in [
        "dev/a/.cell/dna.json",
        "dev/b/.cell/manifest.json",
        "ce-os/synced/dotcell/cells/c/.cell/dna.json",
    ] {
        write(
            home,
            file,
            json!({"name":"same","capabilities":["x"],"provides":["y"],"token":"NEVER"}),
        );
    }
    write(
        home,
        "dev/private/.cell/dna.json",
        json!({"name":"secret","ui":{"needs":false}}),
    );
    write(
        home,
        ".ce/cluster-peers.json",
        json!({"peers":[{"node":"worker","online":false,
        "cells":[{"cell_id":"sensor","ui":{"title":"Probe","data":{"sample":4}}}]}]}),
    );
    let m = Manifest::resolve(
        &Discovery::scan(home).tree,
        &Viewer::Local.caller().unwrap(),
        1,
    );
    assert_eq!(m.capability_count, 4);
    assert!(!serde_json::to_string(&m).unwrap().contains("NEVER"));
    let s = m.slots.iter().find(|s| s.title == "Probe").unwrap();
    assert!(s.hole.is_some());
    assert_eq!(s.node, "worker");
    assert_eq!(s.data["value"]["sample"], 4);
    assert_eq!(
        m.slots.iter().find(|s| s.cell == "same").unwrap().data["provides"],
        json!(["x", "y"])
    );
}

async fn event(stream: &mut Response, buf: &mut Vec<u8>, name: &str) -> Value {
    timeout(Duration::from_secs(10), async {
        loop {
            if let Some(i) = buf.windows(2).position(|s| s == b"\n\n") {
                let frame = String::from_utf8(buf.drain(..i + 2).collect()).unwrap();
                assert!(frame.contains(&format!("event: {name}")), "{frame}");
                let data = frame
                    .lines()
                    .find_map(|s| s.strip_prefix("data: "))
                    .unwrap();
                return serde_json::from_str(data).unwrap();
            }
            buf.extend_from_slice(&stream.chunk().await.unwrap().unwrap());
        }
    })
    .await
    .expect("SSE timeout")
}

#[tokio::test]
async fn loopback_sse_join_update_revoke_leave_reconnect_and_lifecycle() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let ckpt = home.join("checkpoint.json");
    let cfg = Config {
        home: home.into(),
        live: false,
        interval: Duration::from_millis(50),
        viewer: Viewer::Local,
        checkpoint: ckpt.clone(),
    };
    let server = tokio::spawn(serve(listener, cfg));
    let client = Client::builder().no_proxy().build().unwrap();
    let get = |path: &str| client.get(format!("{url}{path}"));
    let post = |action: &str| client.post(format!("{url}/lifecycle/{action}"));
    let shell = get("/").send().await.unwrap().text().await.unwrap();
    assert!(shell.contains("for-ai-agents") && shell.contains("application/ld+json"));
    assert_eq!(
        get("/health")
            .header("host", "evil.test")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        post("sleep")
            .header("origin", "https://evil.test")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(post("other").send().await.unwrap().status(), 404);
    let mut stream = get("/api/stream").send().await.unwrap();
    let mut buf = vec![];
    let initial = event(&mut stream, &mut buf, "snapshot").await;
    assert_eq!(initial["capability_count"], 0);
    let path = "dev/telemetry/.cell/dna.json";
    write(
        home,
        path,
        json!({"cell_id":"sensor","ui":{"slot":"scope","data":{"n":42}}}),
    );
    let change = event(&mut stream, &mut buf, "delta").await;
    let id = change["joined"][0].as_str().unwrap();
    let slot_url = format!("/api/slot/{id}");
    let slot: Value =
        serde_json::from_slice(&get(&slot_url).send().await.unwrap().bytes().await.unwrap())
            .unwrap();
    assert_eq!(slot["data"]["value"]["n"], 42);
    assert_eq!(slot["schema"]["properties"]["value"]["type"], "object");
    assert_eq!(slot["actions"][0]["href"], slot_url);
    let bundle = format!("/{}", slot["module"]["file"].as_str().unwrap());
    let bytes = get(&bundle).send().await.unwrap().bytes().await.unwrap();
    assert_eq!(slot["module"]["sha256"], hex::encode(Sha256::digest(bytes)));
    write(
        home,
        path,
        json!({"cell_id":"sensor","ui":{"slot":"scope","data":{"n":43}}}),
    );
    let update = event(&mut stream, &mut buf, "delta").await;
    assert_eq!(update["updated"][0], id);
    assert_eq!(update["put"][0]["data"]["value"]["n"], 43);
    write(
        home,
        path,
        json!({"cell_id":"sensor","ui":{"needs":"sensor:read","data":"SECRET"}}),
    );
    let revoke = event(&mut stream, &mut buf, "delta").await;
    assert_eq!(revoke["left"][0], id);
    assert!(!revoke.to_string().contains("SECRET"));
    assert_eq!(get(&slot_url).send().await.unwrap().status(), 404);
    assert_eq!(get(&bundle).send().await.unwrap().status(), 404);
    write(home, path, json!({"cell_id":"sensor"}));
    assert_eq!(event(&mut stream, &mut buf, "delta").await["joined"][0], id);
    fs::remove_file(home.join(path)).unwrap();
    assert_eq!(event(&mut stream, &mut buf, "delta").await["left"][0], id);
    drop(stream);
    let mut stream = get("/api/stream").send().await.unwrap();
    assert_eq!(
        event(&mut stream, &mut vec![], "snapshot").await["capability_count"],
        0
    );
    assert_eq!(post("checkpoint").send().await.unwrap().status(), 200);
    assert!(ckpt.is_file());
    assert_eq!(post("drain").send().await.unwrap().status(), 200);
    assert!(timeout(Duration::from_secs(2), stream.chunk())
        .await
        .unwrap()
        .unwrap()
        .is_none());
    assert_eq!(
        get("/api/manifest").send().await.unwrap().status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(get("/health").send().await.unwrap().status(), 200);
    assert_eq!(post("sleep").send().await.unwrap().status(), 200);
    timeout(Duration::from_secs(4), server)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(fs::read_to_string(ckpt).unwrap().contains("sleeping"));
}

#[test]
fn watch_merges_only_matching_replicas_and_moves_are_updates() {
    let dir = tempdir().unwrap();
    let resolve = |region: &str| {
        let mut d = Discovery::scan(dir.path());
        d.advertise(
            &json!({"name":"sensor","ui":{"slot":region}}),
            "local",
            "sensor",
            ".cell",
            false,
        );
        d.advertise(
            &json!({"name":"hidden","ui":{"needs":"private:read"}}),
            "local",
            "private",
            ".cell",
            false,
        );
        d.watched(
            "macbook",
            &json!([{"api":"sensor","processes":2},{"api":"hidden","processes":1}]),
        );
        d.watched("debian", &json!([{"api":"sensor","processes":1}]));
        Manifest::resolve(&d.tree, &Viewer::Local.caller().unwrap(), 1)
    };
    let before = resolve("fleet");
    assert_eq!(before.capability_count, 2);
    let sensor = before.slots.iter().find(|s| s.region == "fleet").unwrap();
    assert_eq!(sensor.status, "live");
    assert_eq!(sensor.data["processes"], 2);
    let delta = resolve("instruments").delta(&before);
    assert_eq!(delta["updated"], json!([sensor.id]));
    assert_eq!(delta["put"][0]["region"], "instruments");
}

#[tokio::test]
async fn plan_and_benchmark_changes_are_live_and_missing_data_is_explicit() {
    use ui_emergent::sources::{collect, Remote};
    let temp = tempdir().unwrap();
    let dir = temp.path().join("dev/ecosystem/plan");
    fs::create_dir_all(&dir).unwrap();
    let remote = Remote::default();
    let caller = Viewer::Local.caller().unwrap();
    let before = Manifest::resolve(&collect(temp.path(), &remote, None).await, &caller, 1);
    let bench = "fleet.qwen4.bench";
    assert!(before
        .slots
        .iter()
        .find(|s| s.id == bench)
        .unwrap()
        .hole
        .is_some());
    fs::write(
        dir.join("NAIROBI-COMPUTE-BUSINESS-PLAN-2026-12-17.md"),
        "- [x] First: complete\n- [ ] Next",
    )
    .unwrap();
    fs::write(
        dir.join("qwen4-2laptop-bench-latest.json"),
        r#"{"single_tps":1,"dual_tps":2}"#,
    )
    .unwrap();
    let after = Manifest::resolve(&collect(temp.path(), &remote, None).await, &caller, 2);
    assert_eq!(
        after.delta(&before)["updated"],
        json!(["business.plans", bench])
    );
    let plan = &after
        .slots
        .iter()
        .find(|s| s.id == "business.plans")
        .unwrap()
        .data;
    assert_eq!(plan["tasks"][0]["done"], true);
    assert_eq!(plan["tasks"][1]["done"], false);
    assert_eq!(
        after.slots.iter().find(|s| s.id == bench).unwrap().data["results"]["dual_tps"],
        2
    );
}

#[tokio::test]
async fn earnings_are_scoped_and_only_verified_fresh_peers_count() {
    use ops_earnings::{now, peer::Publisher, Counters, Ledger, Work};
    use ui_emergent::sources::{collect, Remote};
    let temp = tempdir().unwrap();
    let home = temp.path();
    let root = hex::encode(Identity::from_secret_bytes(&[13; 32]).node_id());
    let node = hex::encode(Identity::from_secret_bytes(&[0; 32]).node_id());
    // RFC 8410 PKCS#8 fixture, all-zero seed is strictly for this isolated test.
    let cred = home.join("test.pem");
    fs::write(&cred, "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n-----END PRIVATE KEY-----\n").unwrap();
    fs::write(home.join("sovereign.pub"), &node).unwrap();
    fs::write(home.join("owner-root.pub"), &root).unwrap();
    let publisher = Publisher::load(&cred, home).unwrap();
    write(
        home,
        ".config/ce-os/ops-fleet.json",
        json!({"org":root,"members":{(node.clone()):"laptop"}}),
    );
    let remote = Remote::default();
    let tree = collect(home, &remote, None).await;
    let mut caller = Viewer::Local.caller().unwrap();
    let empty = Manifest::resolve(&tree, &caller, 1);
    let earnings = |m: &Manifest| {
        m.slots
            .iter()
            .find(|s| s.id == "business.earnings")
            .map(|s| s.data.clone())
    };
    let data = earnings(&empty).unwrap();
    assert!(data["projection"].is_null());
    assert_eq!(data["per_laptop"]["owner"]["kes_cents"], 404586);
    let dir = home.join("ce-os/synced/ops-earnings");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{node}.json"));
    let c = Counters {
        ledger: Some(Ledger {
            payable: 1_300_000,
            ..Default::default()
        }),
        work: Some(Work {
            active: 3,
            ..Default::default()
        }),
    };
    fs::write(&file, publisher.sign(now(), c.clone())).unwrap();
    let tree = collect(home, &remote, None).await;
    let live = Manifest::resolve(&tree, &caller, 2);
    assert_eq!(live.delta(&empty)["updated"], json!(["business.earnings"]));
    let data = earnings(&live).unwrap();
    assert_eq!(data["totals"]["payable"]["usd_cents"], 100);
    assert_eq!(data["totals"]["work"]["active"], 3);
    assert_eq!(data["projection"], data["per_laptop"]);
    assert!(!data.to_string().contains(&node));
    fs::write(&file, publisher.sign(now() - 90, c)).unwrap();
    assert!(earnings(&Manifest::resolve(
        &collect(home, &remote, None).await,
        &caller,
        3
    ))
    .unwrap()["projection"]
        .is_null());
    caller.rights.retain(|r| r == VIEWS[0].needs);
    assert!(earnings(&Manifest::resolve(&tree, &caller, 4)).is_none());
}
