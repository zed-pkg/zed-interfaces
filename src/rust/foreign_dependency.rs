//! Preliminary resolved Maven/NuGet graph contract.
//! Native resolvers remain authoritative for version selection and asset selection.
//! Validation here checks structural consistency, not resolver completeness or trust.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const FOREIGN_GRAPH_SCHEMA_V1: &str = "zed.foreign-dependency-graph/v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ForeignEcosystem {
    Maven,
    Nuget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForeignArtifact {
    pub sha256: String,
    pub size: u64,
}

impl ForeignArtifact {
    pub fn verify_bytes(&self, bytes: &[u8]) -> bool {
        self.size > 0
            && self.size == bytes.len() as u64
            && self.sha256 == hex::encode(Sha256::digest(bytes))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForeignNode {
    // Maven: group:artifact:type[:classifier]; NuGet: normalized lowercase ID.
    pub coordinate: String,
    pub version: String,
    // Logical configured registry identity, not a URL or credential.
    pub registry_id: String,
    pub artifact: ForeignArtifact,
    pub dependencies: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForeignGraph {
    pub schema: String,
    pub ecosystem: ForeignEcosystem,
    // One resolver target per graph (e.g. JDK 25 or .NET TFM/RID).
    pub target: String,
    pub resolver_version: String,
    pub roots: BTreeSet<String>,
    pub nodes: BTreeMap<String, ForeignNode>,
}

fn token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 256
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn coordinate_valid(ecosystem: ForeignEcosystem, s: &str) -> bool {
    match ecosystem {
        ForeignEcosystem::Maven => {
            let parts: Vec<_> = s.split(':').collect();
            (parts.len() == 3 || parts.len() == 4) && parts.into_iter().all(token)
        }
        ForeignEcosystem::Nuget => token(s) && s == s.to_ascii_lowercase(),
    }
}

fn exact_version(s: &str) -> bool {
    token(s)
        && s.bytes().next().is_some_and(|b| b.is_ascii_digit())
        && !s.to_ascii_lowercase().contains("snapshot")
}

impl ForeignGraph {
    /// Structural checks for the initial restricted exact-version subset.
    /// Does not authenticate the resolver or prove it included every dependency.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema != FOREIGN_GRAPH_SCHEMA_V1 {
            return Err("unsupported foreign graph schema");
        }
        if !token(&self.target) || !exact_version(&self.resolver_version) {
            return Err("invalid target or resolver pin");
        }
        if self.roots.is_empty() || self.nodes.len() > 50_000 {
            return Err("empty or oversized graph");
        }
        let mut edge_count = 0usize;
        for (key, node) in &self.nodes {
            if key != &node.coordinate
                || !coordinate_valid(self.ecosystem, key)
                || !exact_version(&node.version)
                || !token(&node.registry_id)
            {
                return Err("invalid foreign package identity");
            }
            if node.artifact.size == 0
                || node.artifact.sha256.len() != 64
                || !node
                    .artifact
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err("invalid artifact identity");
            }
            edge_count = edge_count.saturating_add(node.dependencies.len());
            if edge_count > 500_000 {
                return Err("too many dependency edges");
            }
            if node
                .dependencies
                .iter()
                .any(|dep| !self.nodes.contains_key(dep))
            {
                return Err("dangling dependency edge");
            }
        }
        let mut visited = BTreeSet::new();
        let mut pending: Vec<&String> = self.roots.iter().collect();
        while let Some(key) = pending.pop() {
            if visited.insert(key) {
                let node = self.nodes.get(key).ok_or("missing root")?;
                pending.extend(node.dependencies.iter());
            }
        }
        if visited.len() != self.nodes.len() {
            return Err("unreachable dependency node");
        }
        Ok(())
    }

    /// Stable for a given graph; no claim of cross-language canonical JSON.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, &'static str> {
        self.validate()?;
        serde_json::to_vec(self).map_err(|_| "serialization failed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(ecosystem: ForeignEcosystem) -> ForeignGraph {
        let coordinate = match ecosystem {
            ForeignEcosystem::Maven => "org.example:demo:jar",
            ForeignEcosystem::Nuget => "example.demo",
        }
        .to_string();
        let node = ForeignNode {
            coordinate: coordinate.clone(),
            version: "1.2.3".into(),
            registry_id: "fixture".into(),
            artifact: ForeignArtifact {
                sha256: hex::encode(Sha256::digest(b"fixture")),
                size: 7,
            },
            dependencies: BTreeSet::new(),
        };
        ForeignGraph {
            schema: FOREIGN_GRAPH_SCHEMA_V1.into(),
            ecosystem,
            target: "linux-x64".into(),
            resolver_version: "3.9.9".into(),
            roots: BTreeSet::from([coordinate.clone()]),
            nodes: BTreeMap::from([(coordinate, node)]),
        }
    }

    #[test]
    fn both_ecosystems_round_trip_and_verify() {
        for ecosystem in [ForeignEcosystem::Maven, ForeignEcosystem::Nuget] {
            let g = graph(ecosystem);
            let bytes = g.canonical_bytes().unwrap();
            let parsed: ForeignGraph = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(g, parsed);
            assert_eq!(bytes, parsed.canonical_bytes().unwrap());
            let artifact = &g.nodes.values().next().unwrap().artifact;
            assert!(artifact.verify_bytes(b"fixture"));
            assert!(!artifact.verify_bytes(b"changed"));
        }
    }

    #[test]
    fn rejects_unresolved_edges_and_floating_versions() {
        let mut g = graph(ForeignEcosystem::Maven);
        g.nodes
            .values_mut()
            .next()
            .unwrap()
            .dependencies
            .insert("missing".into());
        assert!(g.validate().is_err());
        let mut g = graph(ForeignEcosystem::Maven);
        g.nodes.values_mut().next().unwrap().version = "1.0-SNAPSHOT".into();
        assert!(g.validate().is_err());
        let mut g = graph(ForeignEcosystem::Nuget);
        g.nodes.values_mut().next().unwrap().version = "[1.0,2.0)".into();
        assert!(g.validate().is_err());
    }

    #[test]
    fn rejects_missing_root_and_unknown_schema() {
        let mut g = graph(ForeignEcosystem::Nuget);
        g.roots = BTreeSet::from(["missing".into()]);
        assert!(g.validate().is_err());
        let mut g = graph(ForeignEcosystem::Nuget);
        g.schema = "future".into();
        assert!(g.validate().is_err());
    }
}
