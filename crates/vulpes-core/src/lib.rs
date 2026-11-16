//! Vulpes Engine core: the project and asset model and the shared operations
//! used by every Vulpes application (Hub, Editor, Material Studio, CLI).
//!
//! User interfaces stay thin; everything that can be tested without a window
//! lives here. See `docs/ARCHITECTURE.md` and ADRs 0004–0006.

pub mod asset;
pub mod assetdb;
pub mod atomic;
pub mod document;
pub mod error;
pub mod history;
pub mod input;
pub mod lock;
pub mod material;
pub mod mesh;
pub mod names;
pub mod ops;
pub mod project;
pub mod scene;
pub mod validate;
pub mod watch;

pub use asset::{AssetId, AssetKind, CURRENT_FORMAT_VERSION};
pub use assetdb::{AssetChange, AssetDatabase, AssetEntry};
pub use document::{
    AssetDocument, DiskEvent, DiskState, DocumentAsset, MaterialDocument, OpenResult, RECOVERY_DIR,
    SceneDocument,
};
pub use error::{CoreError, Result};
pub use history::History;
pub use input::{Action, InputKey, InputMap};
pub use lock::{AssetLock, LockInfo, LockOutcome};
pub use material::{AlphaMode, Material, TextureSlot};
pub use mesh::{MeshAsset, MeshGeometry};
pub use names::ProjectPath;
pub use project::Project;
pub use scene::{
    BodyKind, Camera, Collider, ColliderShape, Entity, EntityId, Environment, Light, LightKind,
    MeshRenderer, RigidBody, Scene, WorldCollider, WorldShape,
};
pub use validate::{Issue, Severity};
pub use watch::ProjectWatcher;

/// Version of the Vulpes Engine crates, taken from the workspace manifest.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_version_is_semver_like() {
        assert_eq!(ENGINE_VERSION.split('.').count(), 3);
    }
}
