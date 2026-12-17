//! The local HTTP adapter and a ce-wire caller share a checked view contract.
use ce_wire::{Api, Caller};
use std::path::PathBuf;

ce_wire::api! {
    api Dashboard = "ui.emergent.dashboard", version 1;
    types { pub struct Snapshot { pub json: String } }
    ops { 1 => Resolve(()) -> Snapshot, needs "ui.emergent.dashboard:read"; }
    streams { 2 => Watch(()) -> stream Snapshot, needs "ui.emergent.dashboard:read"; }
}

ui_part::views! {
    api Dashboard;
    view Observatory {
        props {} needs "ui.emergent.dashboard:read"; events {}
        data { manifest: Resolve } streams { changes: Watch by json }
        slots { explorer: "ui.emergent.dashboard@1" } speaks [1];
    }
    view Panel {
        props { id: String } needs "ui.emergent.dashboard:read"; events {}
        data { details: Resolve } streams {} slots {} speaks [1];
    }
    view Explorer {
        props {} needs "ui.emergent.dashboard:read"; events {}
        data { catalog: Resolve } streams {} slots {} speaks [1];
    }
    view Capability {
        props { id: String } needs "ui.emergent.dashboard:read"; events {}
        data { details: Resolve } streams {} slots {} speaks [1];
    }
    parts {}
}

pub const EARNINGS_READ: &str = "business.earnings:read";

pub const API: &str = Dashboard::NAME;

/// A single operator per loopback listener. A configured grant must be held by
/// the viewer key and chain to the separately pinned root. Recheck each scan.
pub enum Viewer {
    Local,
    Grant {
        dir: PathBuf,
        root: ce_gate::ce_identity::NodeId,
        gate: Box<ce_gate::Gate<Dashboard>>,
    },
}

impl Viewer {
    pub fn configured() -> Result<Self, String> {
        match (
            std::env::var_os("UI_EMERGENT_VIEWER_DIR"),
            std::env::var_os("UI_EMERGENT_ROOT"),
        ) {
            (None, None) => Ok(Self::Local),
            (Some(dir), Some(root)) => {
                let id = hex::decode(root.to_string_lossy().as_bytes())
                    .ok()
                    .and_then(|b| b.try_into().ok())
                    .ok_or("invalid UI_EMERGENT_ROOT")?;
                Ok(Self::Grant {
                    dir: dir.into(),
                    root: id,
                    gate: Box::new(ce_gate::Gate::new(id, vec![])),
                })
            }
            _ => Err("set both UI_EMERGENT_VIEWER_DIR and UI_EMERGENT_ROOT".into()),
        }
    }

    pub fn caller(&self) -> Result<Caller, String> {
        match self {
            Self::Local => Ok(Caller {
                name: "loopback".into(),
                rights: vec![VIEWS[0].needs.into(), EARNINGS_READ.into()],
            }),
            Self::Grant { dir, root, gate } => {
                let key = ui_chain::CellKey::load(API, dir)?;
                if key.root() != *root {
                    return Err("untrusted viewer root".into());
                }
                let hello = ce_wire::Hello {
                    api: API.into(),
                    version: Dashboard::VERSION,
                    schema: Dashboard::SCHEMA,
                    token: ce_gate::proof::<Dashboard>(&key.id, &key.grant),
                    spawn: false,
                };
                let caller = gate.check(&hello, ui_chain::now_ms())?;
                if caller.name == "everyone" {
                    return Err("no anonymous fallback".into());
                }
                if caller.path_prefix().is_some() {
                    return Err("dashboard requires a grant without a path prefix".into());
                }
                Ok(caller)
            }
        }
    }
}
