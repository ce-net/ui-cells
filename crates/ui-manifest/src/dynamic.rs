//! Owned, runtime counterpart to Site. Build a new tree off to the side and
//! publish it as a unit. Paths sort parents before children without recursion.
use crate::{Bundle, Module, ViewShape};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct DynamicPlace<T> {
    pub module: Module,
    pub needs: Vec<String>,
    pub payload: T,
}

impl<T> DynamicPlace<T> {
    /// Start with a checked view contract. A publisher may add requirements.
    pub fn new(view: ViewShape, bundle: &Bundle, slot: String, payload: T) -> Self {
        Self {
            module: Module {
                api: view.api.into(),
                major: view.major,
                view: view.name.into(),
                slot,
                file: bundle.file.clone(),
                sha256: bundle.sha256.clone(),
            },
            needs: vec![view.needs.to_owned()],
            payload,
        }
    }
}

#[derive(Clone, Debug)]
pub struct EmergentRegistry<T>(BTreeMap<String, DynamicPlace<T>>);

impl<T> Default for EmergentRegistry<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T> EmergentRegistry<T> {
    /// Empty path is the root. A missing parent leaves a dormant subtree.
    pub fn insert(&mut self, place: DynamicPlace<T>) -> Result<(), &'static str> {
        let slot = &place.module.slot;
        if slot.len() > 1024
            || (!slot.is_empty()
                && slot.split('/').any(|s| {
                    matches!(s, "" | "." | "..")
                        || !s
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                }))
        {
            return Err("invalid slot path");
        }
        if place.needs.is_empty() || place.needs.iter().any(|r| r.trim().is_empty()) {
            return Err("missing view right");
        }
        if self.0.contains_key(slot) {
            return Err("duplicate slot path");
        }
        self.0.insert(slot.clone(), place);
        Ok(())
    }

    /// Attach telemetry without changing a publisher's slot or permissions.
    pub fn payload_mut(&mut self, slot: &str) -> Option<&mut T> {
        self.0.get_mut(slot).map(|p| &mut p.payload)
    }

    /// Apply rights and row caveats before exposing *any* part of a place.
    /// The returned slice of references is also the bundle allowlist.
    pub fn resolve(
        &self,
        has: impl Fn(&str) -> bool,
        visible: impl Fn(&T) -> bool,
    ) -> Vec<&DynamicPlace<T>> {
        let mut open = BTreeSet::new();
        let mut out = Vec::new();
        for (path, place) in &self.0 {
            let parent = path.rsplit_once('/').map_or("", |(p, _)| p);
            if (path.is_empty() || open.contains(parent))
                && place.needs.iter().all(|right| has(right))
                && visible(&place.payload)
            {
                open.insert(path.as_str());
                out.push(place);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(path: &str, right: &str) -> DynamicPlace<String> {
        DynamicPlace {
            module: Module {
                api: "mesh".into(),
                major: 1,
                view: "Cell".into(),
                slot: path.into(),
                file: format!("_c/{path}.js"),
                sha256: "digest".into(),
            },
            needs: vec![right.into()],
            payload: path.into(),
        }
    }

    #[test]
    fn dynamic_parents_gate_children_and_bundles() {
        let mut r = EmergentRegistry::default();
        r.insert(place("ops/private", "read")).unwrap();
        r.insert(place("", "open")).unwrap();
        assert_eq!(r.resolve(|_| true, |_| true).len(), 1);
        r.insert(place("ops", "manage")).unwrap();
        assert_eq!(r.resolve(|_| true, |_| true).len(), 3);
        assert_eq!(r.resolve(|r| r != "manage", |_| true).len(), 1);
        assert_eq!(r.resolve(|_| true, |v| v != "ops").len(), 1);
        assert!(r.resolve(|r| r != "open", |_| true).is_empty());
        assert!(r.insert(place("ops", "read")).is_err());
        for path in ["/x", "a/../b", "a//b", "a?x"] {
            assert!(r.insert(place(path, "read")).is_err());
        }
    }
}
