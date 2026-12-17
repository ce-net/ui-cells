use crate::contract::{API, VIEWS};
use ce_wire::Caller;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use ui_chain::{holds, layer_view, Caveats};
use ui_manifest::{Bundle, DynamicPlace, EmergentRegistry, Module};

pub const EXPLORER: &str = "mesh.capabilities";

/// Only embedded, reviewed renderers become executable. Publisher text,
/// including ce:// links, can never supply script bytes or a module URL.
fn bundles() -> &'static [(Bundle, &'static str)] {
    static ALL: OnceLock<Vec<(Bundle, &str)>> = OnceLock::new();
    ALL.get_or_init(|| {
        [
            include_str!("../web/observatory.js"),
            include_str!("../web/panel.js"),
            include_str!("../web/explorer.js"),
            include_str!("../web/capability.js"),
        ]
        .into_iter()
        .map(|js| {
            let sha256 = hex::encode(Sha256::digest(js.as_bytes()));
            (
                Bundle {
                    file: format!("_c/{sha256}.js"),
                    sha256,
                },
                js,
            )
        })
        .collect()
    })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Slot {
    pub id: String,
    pub title: String,
    pub node: String,
    pub cell: String,
    pub region: String,
    pub capability: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hole: Option<String>,
    pub data: Value,
    pub module: Module,
}

impl Slot {
    pub fn new(id: &str, title: &str, capability: &str, data: Value) -> Self {
        let (shape, path) = match id {
            "root" => (0, String::new()),
            EXPLORER => (2, id.into()),
            _ if id.starts_with("cell.") => (3, format!("{EXPLORER}/{id}")),
            _ => (1, id.into()),
        };
        let place = DynamicPlace::new(VIEWS[shape], &bundles()[shape].0, path, ());
        Self {
            id: id.into(),
            title: title.into(),
            node: "local".into(),
            cell: API.into(),
            region: "overview".into(),
            capability: capability.into(),
            status: "live".into(),
            hole: None,
            data,
            module: place.module,
        }
    }

    pub fn missing(&mut self, reason: &str) {
        self.status = "offline".into();
        self.hole = Some(reason.into());
    }

    pub fn detail(&self) -> Value {
        let mut properties = json!({});
        if let Some(obj) = self.data.as_object() {
            for (k, v) in obj {
                let ty = match v {
                    Value::Bool(_) => "boolean",
                    Value::Number(_) => "number",
                    Value::String(_) => "string",
                    Value::Array(_) => "array",
                    Value::Object(_) => "object",
                    Value::Null => "null",
                };
                properties[k] = json!({"type":ty});
            }
        }
        let mut body = json!(self);
        body["schema"] = json!({"type":"object","properties":properties});
        body["actions"] = json!([
            {"name":"inspect","method":"GET","href":format!("/api/slot/{}",self.id)},
            {"name":"watch","method":"GET","href":"/api/stream","key":self.id}
        ]);
        body
    }
}

pub type Tree = EmergentRegistry<Slot>;

pub fn place(tree: &mut Tree, slot: Slot, mut needs: Vec<String>) {
    needs.push(VIEWS[0].needs.into());
    let place = DynamicPlace {
        module: slot.module.clone(),
        needs,
        payload: slot,
    };
    if let Err(reason) = tree.insert(place) {
        eprintln!("ui-emergent: skipped placement ({reason})");
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Manifest {
    pub site: &'static str,
    pub engine: &'static str,
    pub generated_at_unix: i64,
    pub revision: u64,
    pub capability_count: usize,
    pub slots: Vec<Slot>,
}

impl Manifest {
    pub fn resolve(tree: &Tree, caller: &Caller, revision: u64) -> Self {
        let cv = Caveats::of(caller, API);
        let allowed = tree.resolve(
            |r| holds(caller, r),
            |s| {
                if caller.path_prefix().is_some() {
                    return false;
                }
                // Containers have no private data. Aggregate panels cannot be
                // narrowed safely to one machine, so hide them for scoped callers.
                match s.id.as_str() {
                    "root" | EXPLORER => true,
                    _ if s.module.view == "Capability" => {
                        let row = |key: &str| match key {
                            "cell" => Some(s.cell.clone()),
                            "node" => Some(s.node.clone()),
                            "slot" => Some(s.region.clone()),
                            _ => None,
                        };
                        layer_view::visible_by(&cv, row)
                            && layer_view::visible_by(&Caveats::of(caller, &s.cell), row)
                    }
                    _ => cv.is_empty(),
                }
            },
        );
        let slots: Vec<_> = allowed.into_iter().map(|p| p.payload.clone()).collect();
        let capability_count = slots
            .iter()
            .filter(|s| s.module.view == "Capability")
            .count();
        Self {
            site: API,
            engine: "ui-emergent",
            generated_at_unix: ui_chain::now_s(),
            revision,
            capability_count,
            slots,
        }
    }

    pub fn bundle(&self, file: &str) -> Option<&'static str> {
        if !self.slots.iter().any(|s| s.module.file == file) {
            return None;
        }
        bundles()
            .iter()
            .find(|(b, _)| b.file == file)
            .map(|(_, js)| *js)
    }

    /// Diff from what this subscriber actually received. Slow subscribers may
    /// skip generations without missing a deletion or accumulating a queue.
    pub fn delta(&self, before: &Self) -> Value {
        let mut old: BTreeMap<_, _> = before.slots.iter().map(|s| (&s.id, s)).collect();
        let mut joined = Vec::new();
        let mut updated = Vec::new();
        let mut put = Vec::new();
        for s in &self.slots {
            match old.remove(&s.id) {
                None => joined.push(&s.id),
                Some(prev) if s != prev => updated.push(&s.id),
                _ => continue,
            }
            put.push(s);
        }
        let left: BTreeSet<_> = old.into_keys().collect();
        json!({"revision":self.revision,"generated_at_unix":self.generated_at_unix,
            "capability_count":self.capability_count,"joined":joined,"updated":updated,"left":left,"put":put})
    }
}
