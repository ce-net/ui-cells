//! Restricted service. The desktop never needs access to the device key.
use ops_earnings::{now, peer::Publisher, Counters};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

fn sharing() -> bool {
    match fs::read("/etc/ce-os/compute-policy.json") {
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        Ok(data) => serde_json::from_slice::<serde_json::Value>(&data).is_ok_and(|p| {
            p["sharing_enabled"] == true
                && (p["blocked_peers"].is_null()
                    || p["blocked_peers"].as_array().is_some_and(Vec::is_empty))
        }),
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let credential =
        PathBuf::from(env::var_os("CREDENTIALS_DIRECTORY").ok_or("missing systemd credentials")?)
            .join("sovereign");
    let signer = Publisher::load(&credential, Path::new("/etc/ce-os/ops-identity"))
        .ok_or("CE identity or organization key mismatch")?;
    let dir = env::var_os("CE_OPS_DRIVE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/home/defab/ce-os/synced/ops-earnings"));
    let dest = dir.join(format!("{}.json", signer.node()));
    loop {
        let ts = now();
        let temp = dir.join(format!(".{}-{ts}.tmp", std::process::id()));
        let result = (|| -> std::io::Result<()> {
            if sharing() {
                fs::create_dir_all(&dir)?;
                let raw = signer.sign(ts, Counters::read(Path::new("/var/lib/ce-os"), ts));
                let mut file = fs::File::create_new(&temp)?;
                writeln!(file, "{raw}")?;
                fs::rename(&temp, &dest)?;
            } else if dest.exists() {
                fs::remove_file(&dest)?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(&temp);
            eprintln!("CE publication deferred: {e}");
        }
        thread::sleep(Duration::from_secs(10));
    }
}
