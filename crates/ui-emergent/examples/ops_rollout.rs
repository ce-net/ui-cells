//! Package with no arguments. --deploy is the explicit two-Lenovo owner operation.
//! Run from ui-cells. No SSH passwords, private keys or tokens are passed here.
use ops_earnings::peer::Roster;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TARGETS: [&str; 2] = ["defab-55448d6258f3", "defab-a07ec1ea9216"];

fn output(cmd: &mut Command) -> Result<String> {
    let out = cmd.output()?;
    if !out.status.success() {
        return Err(format!("{:?} failed with {}", cmd.get_program(), out.status).into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}
fn package(home: &Path) -> Result<(PathBuf, String)> {
    let dir = home.join("ce-os/synced/ops-source");
    fs::create_dir_all(&dir)?;
    let temp = tempfile::NamedTempFile::new_in(&dir)?;
    let status = Command::new("tar")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("COPYFILE_DISABLE", "1")
        .args(["-czf"])
        .arg(temp.path())
        .args([
            "-C",
            "../..",
            "--exclude=target",
            "native/ce-ops/Cargo.toml",
            "native/ce-ops/Cargo.lock",
            "native/ce-ops/Makefile",
            "native/ce-ops/src",
            "native/ce-ops/earnings/Cargo.toml",
            "native/ce-ops/earnings/src",
            "native/ce-ops/deploy",
            "native/ce-ops/.cell/dna.json",
            "crates/ui-emergent-native/Cargo.toml",
            "crates/ui-emergent-native/Cargo.lock",
            "crates/ui-emergent-native/Makefile",
            "crates/ui-emergent-native/src",
            "crates/ui-emergent-native/examples",
            "crates/ui-emergent-native/packaging",
            "crates/ui-emergent-native/.cell/dna.json",
            "docs/CE-OS-COSMIC-ICED-NATIVE-DESIGN.md",
        ])
        .status()?;
    if !status.success() {
        return Err("could not archive native sources".into());
    }
    let bytes = fs::read(temp.path())?;
    if bytes.len() > 512 * 1024 {
        return Err("source exceeds CE drive limit".into());
    }
    let hash = hex::encode(Sha256::digest(bytes));
    let dest = dir.join(format!("ce-twin-{hash}.tgz"));
    temp.persist(&dest)?;
    println!("CE source bundle {}", dest.display());
    Ok((dest, hash))
}

fn inventory() -> Result<Value> {
    let mut get = Command::new("ce-key")
        .args(["get", "CE_OS_FLEET_ROSTER_B64"])
        .stdout(Stdio::piped())
        .spawn()?;
    let raw = output(
        Command::new("base64")
            .arg("-D")
            .stdin(get.stdout.take().unwrap()),
    )?;
    if !get.wait()?.success() {
        return Err("owner inventory unavailable".into());
    }
    Ok(serde_json::from_str(&raw)?)
}
fn endpoint(host: &str, inventory: &Value, live: &Value) -> Result<(String, String)> {
    let saved = inventory["laptops"]
        .as_array()
        .ok_or("missing laptops")?
        .iter()
        .find(|p| p["hostname"] == host)
        .ok_or("unknown host")?;
    let id = saved["node_id"]
        .as_str()
        .and_then(|s| s.strip_prefix("nodekey:"))
        .filter(|s| s.len() == 24 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("bad identity")?;
    let addr = saved["last_ip"]
        .as_str()
        .ok_or("missing address")?
        .parse::<Ipv4Addr>()?;
    let port = saved["exec_port"]
        .as_u64()
        .filter(|p| (1..=65535).contains(p))
        .ok_or("missing port")?;
    if !addr.is_private()
        || !live
            .as_array()
            .ok_or("invalid discovery response")?
            .iter()
            .any(|p| {
                p["node_id"] == saved["node_id"]
                    && p["ip"] == saved["last_ip"]
                    && p["exec_port"] == port
                    && p["ok"] == true
            })
    {
        return Err(format!("{host} unavailable at owner-enrolled endpoint").into());
    }
    Ok((format!("{addr}:{port}"), id.to_string()))
}
fn run(target: &str, cmd: &str, seconds: &str) -> Result<String> {
    let out = output(Command::new("ce-laptop").args([
        "run",
        "--timeout",
        seconds,
        target,
        &format!("set -euo pipefail; {cmd}; echo OPS_COMPLETE"),
    ]))?;
    // ce-laptop also returns process success on a remote error.
    let out = out
        .strip_suffix("OPS_COMPLETE")
        .ok_or("CE task incomplete")?;
    Ok(out.lines().skip(1).collect::<Vec<_>>().join("\n"))
}
fn sync(target: &str, local: &Path, path: &str) -> Result<()> {
    let receipt = output(
        Command::new("ce-laptop")
            .args(["sync", "--mode", "0644", target])
            .arg(local)
            .arg(path),
    )?;
    if !receipt.contains("ok=True") {
        return Err("CE file sync failed".into());
    }
    Ok(())
}
fn deploy(home: &Path, archive: &Path, hash: &str) -> Result<()> {
    let inventory = inventory()?;
    let live: Value = serde_json::from_str(&output(
        Command::new("ce-laptop").args(["discover", "--json"]),
    )?)?;
    let org = output(Command::new("ce-key").args(["get", "CE_OS_OWNER_ROOT_PUB"]))?;
    let mut roster = Roster {
        org,
        members: BTreeMap::new(),
        pull: BTreeMap::new(),
    };
    let mut endpoints = Vec::new();
    for host in TARGETS {
        let (target, id) = endpoint(host, &inventory, &live)?;
        let result = run(
            &target,
            r#"test "$(id -u)" = 0; printf '%s %s %s\n' "$(hostname)" "$(cat /etc/ce-os/identity/owner-root.pub)" "$(cat /etc/ce-os/identity/sovereign.pub)"; runuser -u defab -- env PATH="/home/defab/.cargo/bin:$PATH" sh -c 'command -v cargo && command -v rustc && command -v make' >/dev/null"#,
            "15",
        )?;
        let fields: Vec<_> = result.split_whitespace().collect();
        if fields.len() != 3
            || fields[0] != host
            || fields[1] != roster.org
            || !fields[2].starts_with(&id)
        {
            return Err("owner or node mismatch".into());
        }
        roster.members.insert(fields[2].to_owned(), host.into());
        roster.pull.insert(fields[2].to_owned(), target.parse()?);
        endpoints.push((host, target));
    }
    let dir = home.join(".config/ce-os");
    fs::create_dir_all(&dir)?;
    let temp = tempfile::NamedTempFile::new_in(&dir)?;
    serde_json::to_writer(&temp, &roster)?;
    if Roster::read(temp.path()).is_none() || roster.members.len() != 2 {
        return Err("invalid membership".into());
    }
    let path = dir.join("ops-fleet.json");
    if path.exists()
        && !Roster::read(&path).is_some_and(|r| r.org == roster.org && r.members == roster.members)
    {
        return Err("existing ops-fleet.json has different membership".into());
    }
    let pins = hex::encode(Sha256::digest(fs::read(temp.path())?));
    let source = format!("/home/defab/ce-os/synced/ops-source/ce-twin-{hash}.tgz");
    for (i, (host, target)) in endpoints.iter().enumerate() {
        // Give ce-cluster time to replicate the first laptop's copy.
        let received=i>0 && run(target,&format!("for i in 1 2 3; do test -f {source} && break; sleep 5; done; echo '{hash}  {source}' | sha256sum --check --status"),"25").is_ok();
        if !received {
            sync(target, archive, &source)?
        }
        println!(
            "{host} source via {}",
            if received { "peer drive" } else { "owner sync" }
        );
        let config = format!("/var/lib/ce-os/ops-{pins}.json");
        sync(target, temp.path(), &config)?;
        let install = format!(
            r#"stage=$(mktemp -d /opt/ce-ops.XXXXXXXX)
chmod 755 "$stage"
cd "$stage"
cp {source} source.tgz
echo '{hash}  source.tgz' | sha256sum --check --status
echo '{pins}  {config}' | sha256sum --check --status
tar -xzf source.tgz --no-same-owner
install -d -o defab -g defab target native/ce-ops/target
runuser -u defab -- env HOME=/home/defab PATH="/home/defab/.cargo/bin:$PATH" CARGO_BUILD_JOBS=2 make -C native/ce-ops build
runuser -u defab -- env HOME=/home/defab PATH="/home/defab/.cargo/bin:$PATH" CARGO_BUILD_JOBS=2 make -C crates/ui-emergent-native test build
if test -f /etc/ce-os/ops-fleet.json; then cmp {config} /etc/ce-os/ops-fleet.json; fi
install -m644 {config} /etc/ce-os/ops-fleet.json
make -C native/ce-ops install
make -C crates/ui-emergent-native linux
sleep 3
make -C native/ce-ops check
test "$(readlink /usr/local/bin/ce-ops)" = ui-emergent-native"#
        );
        let receipt = run(target, &install, "3600")?;
        println!(
            "{host} {}",
            receipt
                .lines()
                .filter(|s| s.starts_with("rustc ") || s.starts_with("cargo ") || *s == "active")
                .collect::<Vec<_>>()
                .join(" / ")
        );
        let window = run(
            target,
            r#"uid=$(id -u defab)
if ! pgrep -u defab -f '^/usr/local/bin/ui-emergent-native( |$)' >/dev/null && test -S "/run/user/$uid/bus"; then
    runuser -u defab -- env XDG_RUNTIME_DIR="/run/user/$uid" systemd-run --user --collect --unit=ce-ops-window /usr/local/bin/ui-emergent-native ops
    sleep 3
fi
pgrep -u defab -f '^/usr/local/bin/ui-emergent-native( |$)'"#,
            "18",
        );
        println!(
            "{host} {}",
            if window.is_ok() {
                "OPS window process detected"
            } else {
                "autostart installed, desktop launch unconfirmed"
            }
        );
    }
    temp.persist(path)?;
    Ok(())
}
fn main() -> Result<()> {
    let home = PathBuf::from(env::var_os("HOME").ok_or("no HOME")?);
    let (file, hash) = package(&home)?;
    match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => Ok(()),
        [flag] if flag == "--deploy" => deploy(&home, &file, &hash),
        _ => Err("expected no arguments or --deploy".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn staged_bundle_is_relocatable_and_contains_no_build_outputs() {
        let tmp = tempfile::tempdir().unwrap();
        let (archive, digest) = package(tmp.path()).unwrap();
        assert_eq!(
            hex::encode(Sha256::digest(fs::read(&archive).unwrap())),
            digest
        );
        let paths = output(Command::new("tar").arg("-tzf").arg(&archive)).unwrap();
        for member in [
            "native/ce-ops/earnings/src/lib.rs",
            "native/ce-ops/Cargo.lock",
            "crates/ui-emergent-native/Cargo.lock",
            "crates/ui-emergent-native/src/main.rs",
            "crates/ui-emergent-native/packaging/ce-ops.desktop",
        ] {
            assert!(paths.lines().any(|s| s == member), "missing {member}");
        }
        assert!(paths.lines().all(|s| !s.contains("/target/")
            && !s.contains("..")
            && !s.starts_with('/')
            && !s.ends_with(".key")));
    }
    #[test]
    fn requires_exact_owner_inventory_match() {
        let p = json!({"node_id":"nodekey:1234567890abcdeffedcba09","hostname":"one","last_ip":"192.168.1.8","exec_port":4321});
        let inventory = json!({"laptops":[p]});
        let mut live =
            json!([{"ok":true,"node_id":p["node_id"],"ip":p["last_ip"],"exec_port":4321}]);
        assert!(endpoint("one", &inventory, &live).is_ok());
        live[0]["ip"] = json!("192.168.1.9");
        assert!(endpoint("one", &inventory, &live).is_err());
        assert!(endpoint("two", &inventory, &live).is_err());
    }
}
