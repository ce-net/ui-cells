# Mesh observatory

Design and implementation by foreman/win-b630, 2026-12-17

The [native Digital Twin](CE-OS-COSMIC-ICED-NATIVE-DESIGN.md) is the login surface on macOS and the OPS desktop on Linux. It renders the Rust service's SSE snapshot and deltas with wgpu. The HTTP shell below remains available for the UI host contract and diagnostics.

## What the page shows

The question at login is which machines and capabilities are here today. A row of totals would lose the link between a worker and what it contributes. The wide view therefore puts a constellation of real slots next to worker telemetry. The same slots have a searchable, keyboard-accessible list below the instruments. Selecting a node in the map filters that list. Nothing in the diagram estimates geographic position, measured latency or traffic.

```
CE-Net    Overview    Capabilities    Activity            Stream    Nairobi time
+--------------------------------------------+-------------------------------+
| Capability mesh                            | Worker fleet                  |
|          machine clusters and their views  | CE OS health and inventory    |
| visible counts             status legend   | Qwen4 benchmark               |
+--------------------------------------------+-------------------------------+
| Nairobi Compute Cloud                      | AI sessions                   |
| daily checklist and economics              | Work queue                    |
+--------------------------------------------+-------------------------------+
| Capability explorer       search / machine / declared slot                 |
+----------------------------------------------------------------------------+
```

Align headings, controls and text to the left, figures to the right. Use Michroma for the wordmark, Geist for reading and JetBrains Mono for machine addresses and measurements. The palette is night #080e19, instrument #101927, frost #eef5ff, ice #68def2, iris #b09bff and amber #ffc078. Reserve the most saturated marks for the map, instrument readings and state. Narrow screens stack the instruments. A data update should preserve the reader's selection and search.

## Publishing a capability view

Create `~/dev/<repo>/.cell/dna.json`. A cell without a UI facet gets a catalog view. For example, a meter could publish this declaration.

```json
{
  "cell_id": "lab.meter",
  "provides": ["lab.meter@1"],
  "ce_uri": "ce://lab/meter",
  "ui": {
    "slot": "instruments",
    "title": "Bench meter",
    "needs": "lab.meter:read",
    "data": {"unit": "V"}
  }
}
```

The example requires a grant. Omit `needs` for a view intended for everyone with dashboard access. A cell can publish several views under `ui.views`, an array of objects with the same fields. Give each a distinct stable `id`. Requirements from the containing facet and each view are cumulative. A string or a nonempty array means every named right is required. The key is derived from node, repo, cell and view ID, falling back to view name or array position. Changing title, data, permissions or destination can update the same slot. Write atomically to avoid transient absence during edits.

Publishers can send the same objects in a `cells` array with a `node` and optional Unix-second `expires_at` in `~/ce-os/synced/dotcell/beacons/<publisher>.json`. This uses the existing CE OS sync path. A beacon should only contain display-safe fields. A `ce://` identifier is descriptive. The dashboard never executes a publisher's module, command or action, or follows a URL supplied by a beacon.

## Composition and streams

1. The Rust collector scans direct child repositories, `~/dev/ce-dotcell/cells` and `~/ce-os/synced/dotcell/cells`. DNA, older manifest and cell JSON formats, and bare cell.toml markers are recognized. The reader accepts regular files up to 256 KiB. It selects identifiers, operation names, version, display metadata, capability names from both dialects, and explicit UI data up to 16 KiB per view. Raw DNA never goes to a browser.
2. The collector reads the synced mesh catalog, local and synced ui-manifest files, and cluster-peers snapshots. It lists CE OS mount names without walking remote home directories. A new mount starts a bounded `cells.watch State` poll through the installed CE CLI. The ops-1 mount maps to foreman-ops-1. If a watch matches a local declaration, only its liveness changes. A separate machine can publish a replica independently. A timed-out watcher leaves named offline slots for up to two minutes. An empty successful snapshot removes departed services immediately.
3. A scan builds an owned `ui_manifest::EmergentRegistry<Slot>` alongside the unchanged static `Site` resolver. Checked `ui_part::views!` contracts supply the view shapes. Path order enforces parent-before-child visibility. The observatory owns the instruments and explorer. The explorer creates a distinct outlet per declared region, including previously unknown names, moves updated children and drops empty outlets.
4. The server resolves one operator per loopback listener. The manifest, slot lookup, SHA-256 module allowlist and SSE stream all use the same immutable, already-filtered snapshot. No hidden slots, raw rights or reasons for a denial are included in the diff. A missing data source leaves a named hole with a reason. A refused grant removes its contents.
5. The shell fetches the manifest and connects to `/api/stream`. Each connection starts with an authoritative `snapshot` event, closing the fetch/subscribe race. A `delta` contains the revision, joined/updated/left IDs and the full changed slots in `put`. Each subscriber diffs against its own last delivered snapshot. The server retains the latest generation using Tokio watch and sends idle keepalives. Reconnects do not require a replay journal. A restarted process can restart revision numbering.
6. The browser hashes the bytes fetched from `/_c/<sha256>.js` using Web Crypto, then imports those same bytes via a temporary blob URL. A single digest serves many instances. The host preserves unchanged DOM and tears down removed views. The shared kit supplies the local fonts and tokens. This SSE adapter runs without a TypeScript compiler or a browser-side CE key. The static site gateway and generated ce-wire bindings remain available for signed-in sites.

## Access boundaries

By default any local process able to reach this port gets only the dashboard read right. That includes plan text, device telemetry, session names and aggregate queue counts. Loopback is the trust boundary for the Mac. Binding a public address is refused. Browser Host and Origin checks, same-origin assets and a restrictive content security policy protect the local endpoints. There is no user switch via headers, parameters or advertised metadata.

To restrict an instance to a signed viewer, set both `UI_EMERGENT_VIEWER_DIR` (containing `identity/node.key` and `grant.hex`) and `UI_EMERGENT_ROOT` (the trusted 32-byte issuer ID in hex). The key must hold the grant. Each scan verifies the root and a fresh signed Hello with ce-gate. An invalid or expired grant resolves to an empty manifest. Path-scoped grants are unsupported. A viewer needs `ui.emergent.dashboard:read` plus each view's additional rights. ui-chain applies inherited node, cell and slot row caveats and hides unfilterable panels for scoped dashboard grants. Access changes take effect at the next completed scan. The local CLI uses the Mac's existing authorization for fixed read operations. Separate listeners or a signed-person gateway are needed for separate trust domains.

## Source and timing contract

| Source | What the observatory uses |
|---|---|
| Local scans | Four-second delay after each scan. The most recent dated Nairobi plan supplies checkbox completion, terms and projected economics. These are plan targets. |
| LAN | CE OS health on port 18635 reports online state and thread count. Qwen health on 19653 is independent. Processor and RAM labels come from the two-worker inventory. Neither is inferred from a ping. |
| Qwen4 | `~/dev/ecosystem/plan/qwen4-2laptop-bench-latest.json` supplies results. Compare matching 64-token prefill runs and identify a decode timeout explicitly. The full measurements are inspectable. |
| Activity | tmux session names and timestamps, Foreman running instances, Emberwild worktree names and a read-only count by status from Foreman's SQLite queue. A tmux session is not proof of active model inference. |
| Mesh | At most two concurrent CLI calls. Watchers and Foreman poll after 20 seconds. Work queue and public market inventory poll after 60 seconds. Failures remain distinct from zero counts. |

See [the cell handbook](../.cell/CELL.md) for startup, endpoints, lifecycle and the login agents. Run `CARGO_BUILD_JOBS=2 cargo test --workspace`. The integration suite uses a temporary home, a random loopback port, real SSE framing and signed test grants. It exercises capability changes and lifecycle shutdown without draining the user's listener.
