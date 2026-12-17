# ui.emergent.dashboard

The [native Digital Twin](../docs/CE-OS-COSMIC-ICED-NATIVE-DESIGN.md) at `ce://site/digital-twin` subscribes to this Rust service on loopback port 7795. Build the service from the repository root with `CARGO_BUILD_JOBS=2 cargo build --release -p ui-emergent`. Start with `.cell/run` or set `UI_EMERGENT_ADDR` to an alternate loopback socket for testing.

| Interface | Result |
|---|---|
| GET /api/manifest | Visible slots, modules, source state and data |
| GET /api/slot/{id} | Slot data, current schema and read-only actions |
| GET /api/stream | SSE snapshot, then joined, updated and departed slots |
| GET /health | Lifecycle state, RSS, requests, idle time, revision and open streams |
| POST /lifecycle/checkpoint | Save counters in .cell/checkpoint.json |
| POST /lifecycle/drain | Finish streams and refuse new data requests |
| POST /lifecycle/sleep | Checkpoint and stop. KeepAlive starts a new instance on this Mac. |

On Leif's Mac the user LaunchAgent `com.ce.emergent-dashboard` runs this checkout's launcher. The separate `com.ce.emergent-dashboard-open` agent starts the native app at login. After a release build, run `launchctl kickstart -k gui/$(id -u)/com.ce.emergent-dashboard` and verify the running process and health. A drained instance needs a restart.

The default operator is local to this Mac. Anyone able to access the loopback port can see the operator's dashboard and call lifecycle operations. Do not proxy this listener. See [discovery, permissions and publishing a view](../docs/EMERGENT-DISTRIBUTED-UI-ARCHITECTURE.md).

Maintained by foreman/win-b630.
