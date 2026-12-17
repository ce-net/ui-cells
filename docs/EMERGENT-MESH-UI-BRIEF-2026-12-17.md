# Emergent Distributed Capability-Defined UI (`ui-cells` Rust Core) — Design & Implementation Brief (2026-12-17)

## Leif's Verbatim Direction (2026-12-17)
> "always keep the dashboard active on my mac and open it automatically.
> we need to have astra pt 6.3 design the distributed ui components over ce-nte - meaning mesh and cpaiblity defined emergent uis. we already have severla implementations of this and i need you to fidn the best one and find these and contineu developing them and use THIS with the core in rust and use that for the dashbaord so its meergent and grows over time and isnt just a static html file. it needs to sue the cpaiblties and grow with the mesh."

## Why `ui-cells` Was Selected as the Canonical Rust Core
After auditing all existing implementations (`ui-cells`, `cells-view`, `ce-mesh-face`, `ce-canvas`, `ce-comp`, `ce-os`, `UI-AS-CELLS-2026-11-21.md`, `APPS-AS-CELLS-DESIGN.md`):
- **`ui-cells`** (`~/dev/ui-cells`) already implements the exact capability-defined Rust foundation:
  - `crates/ui-part`: `views!` macro (`props`, `needs`, `events`, `data`, `streams`, `slots`, `speaks`) + `Parts` field-level capability redaction.
  - `crates/ui-chain`: verified capability chain + `where` row-caveat filtering (`ce-gate`).
  - `crates/ui-manifest`: `Site`, `Place`, `Bundles`, `resolve()` per viewer, `may_fetch()`, slot validation.
  - `crates/site-gateway`: signed person/paths, dynamic `/manifest.json`, capability-checked `/_c/<sha256>.js` bundle serving, `/wire` socket bridge.
  - `crates/ui-gen` + `ts/{ui-host.ts,ui-rt.ts,kit}`: typed view bindings, sha256-verified module loading, dynamic slot mounting & teardown when grants end.

## What You (`GPT-6.3-Astra xhigh`) Own Designing & Building
1. **Design Document (`docs/EMERGENT-DISTRIBUTED-UI-ARCHITECTURE.md`):**
   - Evolve `ui-cells` from a compile-time static `Site` tree into a **Mesh-Emergent Capability-Defined UI Runtime** where:
     - Any `.cell/` on any device in the mesh can advertise UI views/slots via `.cell/dna.json` (`ui` facet) or live mesh capability beacons (`cells.watch`, `cluster-peers.json`, `ce://` capability endpoints, `ui.manifest` dynamic registry).
     - The Rust core (`ui-manifest` + new `crates/ui-emergent` crate) continuously discovers live mesh capabilities, resolves the emergent slot tree for the viewer's capability chain, compiles/hashes/serves view modules + live data streams, and leaves graceful named holes when a cell is offline — growing automatically with ZERO manual HTML edits as new cells join!
     - Full `.cell/`-native compliance: `/health` (`state`, `tier`, `idle_s`, `requests`, `rss_mb`), `/lifecycle/{checkpoint,drain,sleep}`, `.cell/dna.json`, `.cell/CELL.md`.
2. **Rust Implementation (`crates/ui-emergent` binary + library + tests):**
   - Extend `ui-manifest` with dynamic/runtime `DynamicPlace` / `EmergentRegistry` (preserving all existing static `Site` tests 100% intact!).
   - Build `crates/ui-emergent` (Rust binary `ui-emergent`, listening on `127.0.0.1:7795` by default via `UI_EMERGENT_ADDR`) serving:
     - `GET /` — Thin emergent shell host (`ui-host` style) that fetches `GET /api/manifest` + opens `GET /api/stream` (SSE) and dynamically mounts every discovered capability slot!
     - `GET /api/manifest` — Live capability-resolved manifest of every discovered mesh cell & capability slot (automatically scanning local `~/dev/*/.cell/dna.json`, `~/ce-os/`, `~/dev/ecosystem/plan/`, live LAN laptops `192.168.100.10` / `192.168.100.11`, live Qwen4 benchmark JSON, Nairobi compute market, Foreman/work.queue, active AI sessions, Emberwild worktrees, and any newly added `.cell/`!).
     - `GET /api/slot/{id}` — Live structured data + schema + actions for any discovered capability slot (so both humans AND AI agents can inspect/drive every slot!).
     - `GET /api/stream` — Server-Sent Events pushing real-time capability joins/leaves, telemetry updates, benchmark results, and business plan progress so the UI literally grows live in front of Leif!
     - `GET /health` & `POST /lifecycle/{checkpoint,drain,sleep}` — Standard `.cell/` lifecycle contract.
     - Bottom `#for-ai-agents` + JSON-LD spec block (per CE-Net rule).
   - Ensure the UI itself looks extraordinary: crisp custom dark observatory + editorial typography (`Geist` / `JetBrains Mono` / `Michroma` already in `ts/kit/fonts/`!), clear hierarchy, zero clutter, real live data (never mocked!), showing:
     - Daily Business Plan & Progress (Nairobi Compute Cloud, 5% Dedicated Qwen4 Police Pool, Free Spare + Paid Priority, Stripe/M-Pesa, US-to-Nairobi economics)
     - Live Mesh & Laptop Fleet (real hardware, live Qwen4 single vs 2-laptop benchmarks, `ce-os` nodes)
     - Emergent Capability Explorer (every discovered `.cell/` auto-rendered into its declared slot; add a new `.cell/` -> it appears automatically!)
     - Active AI Loops & Work Queue (Emberwild Astra lanes, Nairobi Astra, Foreman, `work.queue`)
3. **Zero-Disruption Cutover on MacBook:**
   - A macOS LaunchAgent (`~/Library/LaunchAgents/com.ce.emergent-dashboard.plist`) launches `~/dev/ui-cells/.cell/run`.
   - As soon as `cargo build --release -p ui-emergent` succeeds (use `CARGO_BUILD_JOBS=2` and serialize heavy builds with `flock /tmp/emberwild-heavy.lock` if available or low parallelism because MacBook has 8 GB RAM!), `~/dev/ui-cells/.cell/run` automatically prefers `target/release/ui-emergent`!
   - Run full `cargo test` across the workspace, verify live HTTP `GET /`, `GET /api/manifest`, `GET /health`, and restart the LaunchAgent (`launchctl kickstart -k gui/$(id -u)/com.ce.emergent-dashboard`) so Leif's live Mac dashboard seamlessly upgrades to the pure Rust `ui-emergent` core!
   - Commit cleanly to `~/dev/ui-cells` and run an independent scrutiny check before finishing.
