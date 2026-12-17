//! Bounded reads of declarative advertisements. No executing repo files,
//! crawling remote home mounts, following advertised URLs or exporting env.
use crate::compose::{place, Slot, Tree, EXPLORER};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub fn read(path: &Path) -> Option<String> {
    const MAX: u64 = 256 * 1024;
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX {
        return None;
    }
    let mut s = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX + 1)
        .read_to_string(&mut s)
        .ok()?;
    (s.len() <= MAX as usize).then_some(s)
}

pub fn json_file(path: &Path) -> Option<Value> {
    serde_json::from_str(&read(path)?).ok()
}

pub fn entries(path: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .collect();
    files.sort();
    files
}

pub fn text<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| {
        value[k]
            .as_str()
            .filter(|s| !s.trim().is_empty() && s.len() <= 256)
    })
}

fn strings(v: &Value) -> Vec<&str> {
    // Only identifiers, never op bodies or commands.
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            v.as_str()
                .or_else(|| text(v, &["name", "capability", "id"]))
        })
        .chain(v.as_str())
        .filter(|s| s.len() <= 256)
        .take(100)
        .collect()
}

fn needs(ui: &Value) -> Option<Vec<String>> {
    match ui.get("needs") {
        None => Some(vec![]),
        Some(Value::String(s)) if !s.trim().is_empty() => Some(vec![s.clone()]),
        Some(Value::Array(a)) if !a.is_empty() => a
            .iter()
            .map(|v| {
                v.as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
            })
            .collect(),
        _ => None,
    }
}

#[derive(Default)]
pub struct Discovery {
    pub tree: Tree,
    declared: BTreeMap<(String, String), Vec<String>>,
    pub worktrees: Vec<String>,
    pub nodes: BTreeSet<String>,
}

impl Discovery {
    pub fn scan(home: &Path) -> Self {
        let mut d = Self::default();
        place(
            &mut d.tree,
            Slot::new(
                "root",
                "Mesh observatory",
                "ui.emergent.dashboard@1",
                json!({}),
            ),
            vec![],
        );
        place(
            &mut d.tree,
            Slot::new(
                EXPLORER,
                "Capability explorer",
                "ui.slot.discovery@1",
                json!({}),
            ),
            vec![],
        );
        for (root, node) in [
            ("dev", "local"),
            ("dev/ce-dotcell/cells", "local"),
            ("ce-os/synced/dotcell/cells", "synced"),
        ] {
            for path in entries(&home.join(root)) {
                let Some(repo) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if repo.starts_with("emberwild-wt-") {
                    d.worktrees.push(repo.to_owned());
                }
                let dir = path.join(".cell");
                if !dir.is_dir() {
                    continue;
                }
                let mut dna = None;
                for name in ["dna.json", "manifest.json", "cell.json"] {
                    if dir.join(name).exists() {
                        dna = json_file(&dir.join(name));
                        break;
                    }
                }
                // Don't fall back to an unrestricted view on a torn DNA write.
                if let Some(doc) = dna {
                    d.advertise(&doc, node, repo, ".cell", false);
                } else if !dir.join("dna.json").exists() && dir.join("cell.toml").is_file() {
                    d.advertise(&json!({"name":repo}), node, repo, "cell.toml", false);
                }
            }
        }
        // Listing only the mount points is intentional. A remote stat can
        // block for minutes when a sleeping laptop has a stale FUSE mount.
        for path in entries(&home.join("ce-os")) {
            if let Some(name) = path
                .file_name()
                .and_then(|v| v.to_str())
                .filter(|n| *n != "synced" && !n.ends_with(".json"))
            {
                d.nodes.insert(name.to_owned());
            }
        }
        for path in [
            ".ce/cluster-peers.json",
            ".config/ce/cluster-peers.json",
            ".local/state/ce-dotcell/cluster-peers.json",
            "ce-os/cluster-peers.json",
            "dev/ecosystem/plan/cluster-peers.json",
            "ce-os/synced/dotcell/mesh-catalog.json",
            "ce-os/synced/dotcell/ui-manifest.json",
            ".ce/ui-manifest.json",
        ] {
            if let Some(doc) = json_file(&home.join(path)) {
                d.beacons(&doc, path);
            }
        }
        for path in entries(&home.join("ce-os/synced/dotcell/beacons")) {
            if path.extension().is_some_and(|s| s == "json") {
                if let Some(doc) = json_file(&path) {
                    d.beacons(&doc, "beacon");
                }
            }
        }
        d
    }

    fn beacons(&mut self, doc: &Value, source: &str) {
        let publisher = text(doc, &["publisher_node", "node"]).unwrap_or("mesh");
        let stale = doc["updated_at"]
            .as_i64()
            .is_some_and(|t| ui_chain::now_s().saturating_sub(t) > 120)
            || doc["expires_at"]
                .as_i64()
                .is_some_and(|t| t <= ui_chain::now_s());
        let records = doc["peers"]
            .as_array()
            .or_else(|| doc["cells"].as_array())
            .or_else(|| doc.as_array());
        for record in records
            .map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(doc))
            .iter()
            .take(1024)
        {
            let node = text(record, &["node", "mesh_node", "ip", "host"]).unwrap_or(publisher);
            let offline = stale
                || record["online"] == false
                || record["healthy"] == false
                || record["expires_at"]
                    .as_i64()
                    .is_some_and(|t| t <= ui_chain::now_s());
            if let Some(cells) = record["cells"].as_array() {
                for cell in cells.iter().take(512) {
                    self.advertise(cell, node, "", source, offline);
                }
            } else {
                self.advertise(record, node, "", source, offline);
            }
        }
    }

    pub fn watched(&mut self, node: &str, cells: &Value) {
        let node = if node == "macbook" { "local" } else { node };
        for cell in cells.as_array().into_iter().flatten().take(2048) {
            let Some(api) = text(cell, &["api"]) else {
                continue;
            };
            if let Some(paths) = self.declared.get(&(node.to_owned(), api.to_owned())) {
                for path in paths {
                    if let Some(s) = self.tree.payload_mut(path) {
                        if cell["online"] == false {
                            s.missing("No reply from cells.watch");
                        } else if let Some(count) = cell["processes"].as_u64() {
                            s.data["processes"] = json!(count);
                            if count == 0 {
                                s.missing("No running processes");
                            } else if s.hole.is_none() {
                                s.status = "live".into();
                            }
                        }
                    }
                }
                continue;
            }
            self.advertise(cell, node, "", "cells.watch", cell["processes"] == 0);
        }
    }

    pub fn advertise(&mut self, doc: &Value, node: &str, repo: &str, source: &str, offline: bool) {
        if !doc.is_object() {
            return;
        }
        let name = text(doc, &["cell_id", "cell", "name", "api", "id", "ce_uri"]).unwrap_or(repo);
        if name.is_empty() {
            return;
        }
        if source != "cells.watch" {
            self.declared.entry((node.into(), name.into())).or_default();
        }
        let ui = &doc["ui"];
        let Some(base) = needs(ui) else { return };
        let caps: BTreeSet<_> = ["provides", "capabilities", "caps"]
            .iter()
            .flat_map(|k| strings(&doc[*k]))
            .collect();
        let facets = match ui.get("views") {
            None => std::slice::from_ref(ui),
            Some(Value::Array(a)) => a.as_slice(),
            _ => return,
        };
        for (i, view) in facets.iter().take(32).enumerate() {
            let mut rights = base.clone();
            if ui.get("views").is_some() {
                if !view.is_object() {
                    continue;
                }
                let Some(extra) = needs(view) else { continue };
                rights.extend(extra);
            }
            let field = |key: &str| text(view, &[key]).or_else(|| text(ui, &[key]));
            let region = field("slot").unwrap_or("catalog");
            let title = field("title")
                .or_else(|| text(doc, &["display_name", "title"]))
                .unwrap_or(name);
            let cap = field("capability")
                .or_else(|| caps.first().copied())
                .unwrap_or(name);
            let index = i.to_string();
            let identity = json!([
                node,
                repo,
                name,
                field("id").or_else(|| field("view")).unwrap_or(&index)
            ]);
            let hash = hex::encode(Sha256::digest(identity.to_string()));
            let key: String = name
                .chars()
                .take(70)
                .map(|c| {
                    if c.is_ascii_alphanumeric() || ".-_".contains(c) {
                        c
                    } else {
                        '-'
                    }
                })
                .collect();
            let id = format!("cell.{key}.{}", &hash[..16]);
            let mut data = json!({"source":source, "repo":repo, "provides":caps,
                "version":text(doc,&["version"]), "runtime":text(doc,&["runtime","stack","kind"]),
                "uri":text(doc,&["ce_uri"]).filter(|v|v.starts_with("ce://")).map(|v|{
                    if v.starts_with("ce://web/") || v.starts_with("ce://site/") && v[10..].contains(':') {
                        format!("ce://site/{key}")
                    }else{v.to_owned()}
                }),
                "ops":strings(&doc["ops"]), "view":field("view")});
            if let Some(v) = view.get("data").or_else(|| ui.get("data")) {
                if v.to_string().len() <= 16384 {
                    data["value"] = v.clone();
                }
            }
            let mut s = Slot::new(&id, title, cap, data);
            s.region = region.into();
            s.cell = name.into();
            s.node = node.into();
            if let Some(n) = doc["processes"].as_u64() {
                s.data["processes"] = json!(n);
            }
            if offline || doc["online"] == false || field("status") == Some("offline") {
                s.missing("Publisher offline or advertisement expired");
            } else if source != "cells.watch" && source != "worker" {
                s.status = "declared".into();
            }
            if source != "cells.watch" {
                self.declared
                    .entry((node.into(), name.into()))
                    .or_default()
                    .push(s.module.slot.clone());
            }
            place(&mut self.tree, s, rights);
        }
    }
}
