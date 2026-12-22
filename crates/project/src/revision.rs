//! Immutable revisions: digests over actual bytes, not commit SHAs.

use crate::id::RevisionId;
use serde::{Deserialize, Serialize};
use sha2::{Digest as ShaDigest, Sha256};
use std::fmt;

/// Upper bound for an explicit formulation solve on a snapshot.
pub const MAX_REVIEW_MS: u64 = 3_600_000;

/// A change from a parent revision to this one, typed for display and
/// staleness propagation (editing an upstream rule makes descendants
/// stale for the new version without rewriting historical verdicts).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    Source { path: String },
    Formulation,
    Mapping,
    Data { path: String },
    Evaluator,
    Assumptions,
    ObjectivePolicy,
}

/// One named byte-slice of revision input. The digest covers actual bytes
/// (including dirty, uncommitted content), length-framed so part boundaries
/// are unambiguous.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub kind: String,
    pub path: Option<String>,
    pub bytes: Vec<u8>,
}

impl Part {
    pub fn bytes(kind: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            kind: kind.into(),
            path: None,
            bytes: bytes.into(),
        }
    }

    pub fn file(
        kind: impl Into<String>,
        path: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
    ) -> Self {
        Self {
            kind: kind.into(),
            path: Some(path.into()),
            bytes: bytes.into(),
        }
    }
}

/// Digest over the revision input set. Distinct inputs never collide by
/// framing: each part contributes kind, optional path, length and bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RevisionDigest(pub String);

impl RevisionDigest {
    pub fn compute(parts: &[Part]) -> Self {
        let mut hasher = Sha256::new();
        for part in parts {
            hasher.update(part.kind.as_bytes());
            hasher.update([0]);
            match &part.path {
                Some(p) => {
                    hasher.update([1]);
                    hasher.update(p.as_bytes());
                }
                None => hasher.update([0]),
            }
            hasher.update((part.bytes.len() as u64).to_le_bytes());
            hasher.update(&part.bytes);
        }
        Self(hex(&hasher.finalize()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RevisionDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// An immutable revision record. `digest` is the identity; `id` is the
/// address. Parents link the graph; changes describe the edit.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub id: RevisionId,
    pub digest: RevisionDigest,
    pub parents: Vec<RevisionId>,
    pub changes: Vec<Change>,
    pub created_at: String,
}

impl Revision {
    /// Root revision: no parents, empty change list.
    pub fn root(parts: &[Part], created_at: impl Into<String>) -> Self {
        Self {
            id: RevisionId::generate(),
            digest: RevisionDigest::compute(parts),
            parents: Vec::new(),
            changes: Vec::new(),
            created_at: created_at.into(),
        }
    }

    pub fn child(
        parent: &Revision,
        parts: &[Part],
        changes: Vec<Change>,
        created_at: impl Into<String>,
    ) -> Self {
        Self {
            id: RevisionId::generate(),
            digest: RevisionDigest::compute(parts),
            parents: vec![parent.id.clone()],
            changes,
            created_at: created_at.into(),
        }
    }

    /// True when `self` is `ancestor` or descends from it.
    pub fn descends_from(&self, ancestor: &RevisionId, graph: &RevisionGraph) -> bool {
        if &self.id == ancestor {
            return true;
        }
        self.parents.iter().any(|p| {
            graph
                .get(p)
                .is_some_and(|parent| parent.descends_from(ancestor, graph))
        })
    }
}

/// In-memory view of the revision graph (the store persists the same rows).
#[derive(Default, Clone, Debug)]
pub struct RevisionGraph {
    revisions: Vec<Revision>,
}

impl RevisionGraph {
    pub fn add(&mut self, revision: Revision) {
        self.revisions.push(revision);
    }

    pub fn get(&self, id: &RevisionId) -> Option<&Revision> {
        self.revisions.iter().find(|r| &r.id == id)
    }

    pub fn head(&self) -> Option<&Revision> {
        self.revisions.last()
    }

    /// Revisions whose input changed because any of `changed` ancestors
    /// changed: descendants of a revision that carries one of the change kinds.
    pub fn stale_after(&self, id: &RevisionId) -> Vec<&Revision> {
        self.revisions
            .iter()
            .filter(|r| r.descends_from(id, self))
            .collect()
    }

    pub fn len(&self) -> usize {
        self.revisions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.revisions.is_empty()
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(tag: u8) -> Vec<Part> {
        vec![
            Part::bytes("source", b"fn main() {}"),
            Part::file("data", "loads.csv", vec![b'1', b'2', tag]),
        ]
    }

    #[test]
    fn digest_covers_actual_bytes_including_dirty_input() {
        let a = RevisionDigest::compute(&parts(1));
        let b = RevisionDigest::compute(&parts(2));
        assert_ne!(a, b, "a dirty byte must change the digest");
        assert_eq!(a, RevisionDigest::compute(&parts(1)), "digests are stable");
    }

    #[test]
    fn framing_separates_concatenated_parts() {
        let x = RevisionDigest::compute(&[Part::bytes("a", b"bc"), Part::bytes("c", b"")]);
        let y = RevisionDigest::compute(&[Part::bytes("a", b"b"), Part::bytes("c", b"c")]);
        assert_ne!(x, y);
    }

    #[test]
    fn parent_links_and_staleness() {
        let root = Revision::root(&parts(0), "2026-12-12T00:00:00Z");
        let child = Revision::child(
            &root,
            &parts(0),
            vec![Change::Source {
                path: "src/lib.rs".into(),
            }],
            "2026-12-12T00:01:00Z",
        );
        let grand = Revision::child(
            &child,
            &parts(0),
            vec![Change::Mapping],
            "2026-12-12T00:02:00Z",
        );
        let mut graph = RevisionGraph::default();
        graph.add(root.clone());
        graph.add(child.clone());
        graph.add(grand.clone());
        assert!(grand.descends_from(&root.id, &graph));
        assert!(!root.descends_from(&grand.id, &graph));
        let stale: Vec<_> = graph
            .stale_after(&root.id)
            .iter()
            .map(|r| r.id.clone())
            .collect();
        assert_eq!(stale.len(), 3);
        assert!(stale.contains(&child.id) && stale.contains(&grand.id));
    }
}
