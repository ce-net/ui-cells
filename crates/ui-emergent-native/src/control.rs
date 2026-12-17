//! CE OS worker slices only. No shell, no interactive authorization.
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};
#[derive(Copy, Clone, Debug)]
pub enum Action {
    Limit(u32),
    Stop,
}
const SLICES: [&str; 2] = ["ce-ai.slice", "ce-untrusted.slice"];
pub fn enabled() -> bool {
    cfg!(target_os = "linux") && Path::new("/sys/fs/cgroup/cgroup.controllers").exists()
}
fn path(slice: &str, file: &str) -> String {
    format!("/sys/fs/cgroup/ce.slice/{slice}/{file}")
}
fn active(slice: &str) -> bool {
    Path::new(&path(slice, "cgroup.procs")).exists()
}
fn frozen(slice: &str) -> bool {
    fs::read_to_string(path(slice, "cgroup.freeze")).is_ok_and(|s| s.trim() == "1")
}
fn cores() -> u32 {
    std::thread::available_parallelism().map_or(1, |v| v.get() as u32)
}
pub fn capacity() -> Option<u32> {
    if !enabled() {
        return None;
    }
    let mut total = 0.;
    let mut active_slices = 0;
    for unit in SLICES {
        if active(unit) {
            active_slices += 1;
            if frozen(unit) {
                continue;
            }
            let raw = fs::read_to_string(path(unit, "cpu.max")).ok()?;
            let mut fields = raw.split_whitespace();
            let quota = fields.next()?;
            let period = fields.next()?.parse::<f64>().ok()?;
            total += if quota == "max" {
                cores() as f64
            } else {
                quota.parse::<f64>().ok()? / period
            };
        }
    }
    budget_percent(total, active_slices, cores())
}
fn budget_percent(total: f64, active_slices: u32, cores: u32) -> Option<u32> {
    // The slider sets a two-slice budget. The inactive slice has no cpu.max
    // file, so infer its equal reservation from the running slice.
    if active_slices == 0 || cores == 0 || !total.is_finite() {
        return None;
    }
    let budget = total * SLICES.len() as f64 / active_slices as f64;
    Some((100. * budget / cores as f64).round().clamp(0., 100.) as u32)
}
fn plan(action: Action, cores: u32, ram_mb: u64, state: [(bool, bool); 2]) -> Vec<Vec<String>> {
    let mut ops = vec![];
    for (unit, (running, paused)) in SLICES.into_iter().zip(state) {
        match action {
            Action::Stop if running => {
                if paused {
                    ops.push(vec!["thaw".into(), unit.into()]);
                }
                ops.push(vec!["stop".into(), unit.into()]);
            }
            Action::Limit(0) if running && !paused => ops.push(vec!["freeze".into(), unit.into()]),
            Action::Limit(1..=100) => {
                let Action::Limit(n) = action else {
                    unreachable!()
                };
                // Split the combined budget equally. Reserve 20% of memory for interactive work.
                let mut args = vec![
                    "set-property".into(),
                    "--runtime".into(),
                    unit.into(),
                    format!("CPUQuota={:.1}%", n as f64 * cores.max(1) as f64 / 2.),
                ];
                if ram_mb > 0 {
                    args.push(format!("MemoryHigh={}M", (ram_mb * n as u64 / 250).max(1)))
                }
                ops.push(args);
                if running && paused {
                    ops.push(vec!["thaw".into(), unit.into()])
                }
            }
            _ => {}
        }
    }
    ops
}
pub fn execute(action: Action) -> Result<String, String> {
    if !enabled() {
        return Err("Available on CE OS with cgroups v2".into());
    }
    let ram = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("MemTotal:"))
                .and_then(|l| l.split_whitespace().nth(1))?
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(0)
        / 1024;
    let state = SLICES.map(|u| (active(u), frozen(u)));
    if !state.iter().any(|(on, _)| *on) {
        return Err("No active CE worker slices".into());
    }
    for args in plan(action, cores(), ram, state) {
        let status = Command::new("systemctl")
            .arg("--no-ask-password")
            .args(&args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if !status.status.success() {
            return Err(format!(
                "{} failed · {}",
                args[0],
                String::from_utf8_lossy(&status.stderr)
                    .chars()
                    .take(160)
                    .collect::<String>()
            ));
        }
    }
    Ok(match action {
        Action::Stop => "CE worker slices stopped".into(),
        Action::Limit(0) => "CE workers paused".into(),
        Action::Limit(n) => format!("Combined CE CPU budget set to {n}%"),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readback_is_consistent_when_one_slice_is_idle() {
        assert_eq!(budget_percent(0., 0, 8), None);
        assert_eq!(budget_percent(1., 1, 8), Some(25));
        assert_eq!(budget_percent(2., 2, 8), Some(25));
        assert_eq!(budget_percent(0., 1, 8), Some(0));
        assert_eq!(
            plan(Action::Stop, 8, 0, [(true, true), (false, false)]),
            [["thaw", "ce-ai.slice"], ["stop", "ce-ai.slice"]]
        );
    }
    #[test]
    fn slider_only_addresses_ce_workers() {
        let state = [(true, false), (false, false)];
        let ops = plan(Action::Limit(25), 8, 16000, state);
        assert_eq!(
            ops[0],
            [
                "set-property",
                "--runtime",
                "ce-ai.slice",
                "CPUQuota=100.0%",
                "MemoryHigh=1600M"
            ]
        );
        assert_eq!(ops[1][2], "ce-untrusted.slice");
        assert_eq!(ops.len(), 2);
        assert_eq!(
            plan(Action::Limit(0), 8, 0, state),
            [["freeze", "ce-ai.slice"]]
        );
        assert_eq!(plan(Action::Stop, 8, 0, state), [["stop", "ce-ai.slice"]]);
        assert_eq!(
            plan(Action::Limit(75), 8, 0, [(true, true), (true, false)])[1][0],
            "thaw"
        );
    }
}
