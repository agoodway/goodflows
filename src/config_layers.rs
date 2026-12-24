//! Config layers: the base file, an optional product-owned `X.repo.toml`
//! and a gitignored `X.local.toml` beside it, merged as TOML tables before
//! the result is deserialized and validated once.

use anyhow::Result;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Which file a layer is, in merge order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LayerRole {
    Base,
    Repo,
    Local,
}

impl LayerRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Repo => "repo",
            Self::Local => "local",
        }
    }
}

/// Whether a layer took part in the merge, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerState {
    Applied,
    Absent,
    /// The local layer under CI.
    SkippedCi,
    /// The local layer for Sprite runs and commands.
    SkippedSprite,
}

impl LayerState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Absent => "absent",
            Self::SkippedCi => "skipped_ci",
            Self::SkippedSprite => "skipped_sprite",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LayerFile {
    pub role: LayerRole,
    pub path: PathBuf,
    pub state: LayerState,
}

/// The merged document and where each value came from.
#[derive(Debug, Clone)]
pub struct Merged {
    pub table: toml::Table,
    /// Every layer, applied or not, in merge order.
    pub layers: Vec<LayerFile>,
    /// Key path, such as `jobs.test.command` or `settings.env.RUST_LOG`, to
    /// the last layer that set it. A replaced array is recorded at its own path.
    pub sources: BTreeMap<String, LayerRole>,
}

/// The three layer paths for a base file: `X.toml` pairs with `X.repo.toml`
/// and `X.local.toml` in the same directory.
pub fn layer_paths(base: &Path) -> [(LayerRole, PathBuf); 3] {
    let _ = base;
    unimplemented!("WP-B")
}

/// `Some(SkippedCi)` when the local layer must not apply: `CI` is set to
/// anything other than empty, `0` or `false`, or `GITHUB_ACTIONS` is `true`.
pub fn local_skip(lookup: &dyn Fn(&str) -> Option<String>) -> Option<LayerState> {
    let _ = lookup;
    None
}

/// Merge `layers` (in base, repo, local order) by the plan's rules.
/// Seed: returns the first layer as is.
pub fn merge(layers: Vec<(LayerRole, PathBuf, toml::Table)>) -> Result<Merged> {
    let mut layers = layers.into_iter();
    let (role, path, table) = layers.next().expect("merge needs the base layer");
    Ok(Merged {
        table,
        layers: vec![LayerFile {
            role,
            path,
            state: LayerState::Applied,
        }],
        sources: BTreeMap::new(),
    })
}
