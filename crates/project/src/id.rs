//! Typed identifiers for durable Studio records.
//! IDs are random 128-bit values, hex-encoded, no meaning beyond identity.

use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Marker type parameter: makes every ID kind a distinct static type.
pub trait IdKind {
    const PREFIX: &'static str;
}

macro_rules! define_id {
    ($name:ident, $kind:ident, $prefix:literal) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $kind;

        impl IdKind for $kind {
            const PREFIX: &'static str = $prefix;
        }

        #[derive(Serialize, Deserialize, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            pub fn generate() -> Self {
                let mut bytes = [0u8; 16];
                rand::rng().fill_bytes(&mut bytes);
                Self(format!("{}-{}", $prefix, hex(&bytes)))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Parse without validating provenance: accepts any string that
            /// carries the right prefix. Identity is opaque.
            pub fn parse(s: &str) -> Option<Self> {
                s.strip_prefix(concat!($prefix, "-"))
                    .map(|_| Self(s.to_owned()))
            }
        }

        impl IdKindLabel for $name {
            fn label() -> &'static str {
                $prefix
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }
    };
}

pub trait IdKindLabel {
    fn label() -> &'static str;
}

define_id!(ProblemId, ProblemKind, "problem");
define_id!(FormulationId, FormulationKind, "formulation");
define_id!(ProjectId, ProjectKind, "prj");
define_id!(RevisionId, RevisionKind, "rev");
define_id!(RunId, RunKind, "run");
define_id!(JobId, JobKind, "job");
define_id!(CandidateId, CandidateKind, "cnd");
define_id!(RequestId, RequestKind, "req");
define_id!(DatasetId, DatasetKind, "wb-ds");
define_id!(DatasetRevisionId, DatasetRevisionKind, "wb-rev");
define_id!(ProfileId, ProfileKind, "wb-pf");
define_id!(BuildId, BuildKind, "wb-build");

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

    #[test]
    fn ids_are_unique_and_prefixed() {
        let a = ProjectId::generate();
        let b = ProjectId::generate();
        assert_ne!(a, b);
        assert!(a.0.starts_with("prj-"));
        assert_eq!(ProjectId::parse(a.as_str()), Some(a));
        assert_eq!(ProjectId::parse("run-nope"), None);
    }

    #[test]
    fn ids_survive_json_roundtrip() {
        let id = RunId::generate();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, format!("\"{id}\""));
        assert_eq!(serde_json::from_str::<RunId>(&json).unwrap(), id);
    }
}
