# CE OS native desktop and the personal mesh

Leif owns the device account. Kindly is the AI and Foreman communications assistant. A human sends messages, decides what to share and controls the machine. Kindly helps turn requests into useful tools and connects people with open-source projects.

## Native window and service boundary

The primary surface is the Rust binary in `crates/ui-emergent-native`. It opens a top-level eframe window. egui renders native widgets via wgpu, including Metal on the Mac. The Linux build supports Wayland and X11. The light palette uses an architectural grid, navy text and blue selection. A local preference remembers a switch to dark. Both palettes use text for offline states.

The existing `ui-emergent` Rust service remains a loopback data plane. It discovers cells, resolves each viewer's slots through ui-manifest and ui-chain and serves a snapshot and SSE deltas. A native worker subscribes to `/api/stream`. It keeps a map keyed by slot ID, applies changed and removed slots to the last snapshot, and reconnects for a fresh snapshot after an error. It caps each event at 12 MiB and never runs publisher scripts. The desktop refreshes local sensors and signed community records every four seconds even if no event arrives. When the service is unavailable the window enumerates local DNA and Linux registry records, marks them declared and continues to work offline. The desktop opens directly at login. It does not launch Chrome, WebKitGTK or an HTML wrapper.

```text
.cell/dna.json + live mesh + signed counters
                  |
          ui-emergent / 7795
                  |
           SSE worker            local CE OS sensors
                  |                  |
            native application state <----- input events
                  |
    topology   OPS   Kindly   community   marketplace
```

Workers notify the UI on changes. Wgpu presents on interaction, data refresh and an idle timer. The graph uses a hub for CE-Net, with availability lines for participating devices. Lines show membership. They convey no information about physical network hops. Sensor values have a sixty-second freshness limit. Source paths include `/var/lib/ce-os/thermal-live.json` and the CE thermal governor snapshot. Linux loads CPU utilization from successive /proc/stat samples and memory use from /proc/meminfo when needed. It can also read battery temperature from the local power supply. Missing CPU or fan data stays unavailable. On macOS the battery reading comes from AppleSmartBattery in the IORegistry. The adapter never substitutes a simulated laptop temperature.

## COSMIC and iced

Keep the data and command contracts independent of the toolkit. A COSMIC edition can wrap the same model in a libcosmic application, with iced messages for snapshot changes, search completions, theme selection and worker policy results. The current implementation uses eframe and wgpu. A COSMIC session can launch it today via the native desktop entry.

For a future COSMIC panel applet, split the compact OPS pill into an iced layer-shell surface anchored bottom right. Use a native popup for details, return focus on Escape and expose the same actions in the main window. Subscribe to policy results on a worker and debounce continuous pointer motion. Use the COSMIC theme subscription only after the user selects a system appearance. Keep light as the first-run choice. Mapping a shell-wide Super+Space binding belongs in the session keymap. The shipped app offers in-window search through Ctrl+K or Command+K.

The existing `ui.corner.island@1` DNA defines earnings, live heavy-load alerts, capacity presets, Stop and quick search. The app implements an anchored in-window island. Linux controls target only `ce-ai.slice` and `ce-untrusted.slice`. A nonzero setting divides a single CPU budget equally between the slices, caps the combined MemoryHigh at 80% of RAM and thaws any frozen worker slices. Pause freezes both slices. Stop stops those two slices. These operations require cgroups v2 and an authorized systemd policy. They use noninteractive systemctl. No password field or automatic policy installation is involved. A failure is surfaced in the window. Mac viewing never changes Linux limits.

## OPS and device trust

The shared `native/ce-ops/earnings` library computes projections from integer microdollars. One illustrative laptop has 720 hours per month, 5% reserved capacity and 70% paid use at USD 0.10 per hour. Owners share 65% of gross before costs. The planning conversion is KES 130 per USD. The estimate is USD 47.88 gross and USD 31.12 owner share for one laptop. Each currency rounds only after aggregation. The earnings slider spans 0, 50, 500 and 5,000. These assumptions come from the Nairobi plan and the yield calculator and are visible in the UI.

Actual payable and paid-out totals come only from the v2-real ledger. Free jobs, internal jobs and avoided cloud costs do not credit that ledger. Work counts use the recent job log and expire running events after five minutes. A missing ledger remains unavailable. Node signatures authenticate the source. Settlement still requires independent confirmation.

The publisher loads its node signing credential through systemd, signs a domain-separated report every ten seconds and uses the CE shared drive. The Mac verifies the organization key, full node key, timestamp and signature before counting one report per enrolled member. Reports expire after 60 seconds. Machine-readable earnings require `business.earnings:read` in addition to the dashboard grant. The enrollment file is separate from replicated data. Keep private keys out of source bundles and the sync drive.

Kindly looks up the local CE account automatically. The device-specific profile comes from `ui-emergent-native --set-display-name Leif` on Leif’s Mac. Unconfigured users see a generic owner label. It stores personal history in the local profile. Messages go to local Qwen by default. The user can explicitly select an enrolled reporting peer for a LAN conversation over local HTTP. Sessions stay separate. If it is unavailable the app records a signed request in the existing Foreman escalation log. The status describes a queued request, never an answer from a model. Community votes and feature requests go to `~/ce-os/synced/community` as separate Ed25519-signed records. Vote totals count at most one current vote per device and site. Drives can be disconnected, so submission confirms local storage and peer delivery depends on CE sync. Use named site addresses such as `ce://site/digital-twin`. Technical transport endpoints stay inside adapters.

## Operations

From the repository root on the Mac, build the service and the standalone desktop with two Cargo jobs. The desktop has a separate lockfile so the GPU dependency graph is independent of gateway builds.

```sh
export CARGO_BUILD_JOBS=2
cargo test --locked --workspace
cargo build --locked --release -p ui-emergent
cargo test --locked --workspace --manifest-path native/ce-ops/Cargo.toml
make -C crates/ui-emergent-native test
make -C crates/ui-emergent-native macos
```

The app is installed in `~/Applications/CE-Net-Digital-Twin.app`. The login job `com.ce.emergent-dashboard-open` executes its binary. The independent `com.ce.emergent-dashboard` service keeps the loopback data plane warm. Check its health with `curl --noproxy '*' http://127.0.0.1:7795/health`. To capture a rendering for a controlled test, set `CE_TWIN_CAPTURE` to a private PNG path on the test process only. Treat the image as account data.

On a Lenovo, keep the directory layout when copying sources. The native crate depends on the shared earnings library by relative path. Build with the laptop's own toolchain, then install the Linux desktop entry and binary. Use a staging root when preparing an image. The GPU renderer requires a working wgpu adapter. Keep both Cargo lockfiles in the source bundle.

```sh
export CARGO_BUILD_JOBS=2
make -C crates/ui-emergent-native test build
make -C crates/ui-emergent-native linux DESTDIR="$PWD/linux-image"
```

The CE desktop OPS launcher looks for `/usr/local/bin/ce-ops`. The Linux package maps that entry to the twin and preserves the dedicated diagnostics binary under its own name. Install the reporter unit from `native/ce-ops/deploy` on provisioned machines. Validate membership, the host clock and the public-key copies before enabling it. Test the package on a real session before calling hardware deployment complete.

## Verification and peer distribution

With the loopback service running, exercise the native subscriber against a real snapshot and subsequent change.

```sh
export CARGO_BUILD_JOBS=2
cargo test --locked --manifest-path crates/ui-emergent-native/Cargo.toml live_native_stream -- --ignored --nocapture
cargo test --locked -p ui-emergent --example ops_rollout
cargo run --locked --release -p ui-emergent --example ops_rollout
```

The last command only stages a SHA-256 named source archive in the CE drive under `ops-source`. It includes both Rust workspaces, the reporter and the Linux desktop packaging. A separate explicit `--deploy` mode exists for owner-operated rollout when both enrolled laptops are awake. It checks the inventory, both node identities and the organization before installing. It verifies the archive on each peer before invoking the laptop's own Cargo and rustc. A failed identity or endpoint match stops the deployment.

For an offline installation in a staging directory, validate the extracted image's desktop entry, the `ce-ops` symlink and the ELF architecture. The local CE thermal and cgroup adapters need testing in an actual CE OS session. A successful cross-build alone cannot validate hardware support.
