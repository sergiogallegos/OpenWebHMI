//! Persistent OpenWebHMI project storage.

#![deny(missing_docs)]

/// Storage API and filesystem persistence.
pub mod store;
/// Project, tag, driver, and view schema types.
pub mod types;
/// Project versioning and change event types.
pub mod version;

pub use store::{ArtifactKind, ProjectStore};
pub use types::{
    AlarmConditionConfig, AlarmConfig, Binding, BindingSource, Component, DriverConfig,
    HistoryConfig, Project, ProjectSummary, ScriptConfig, ScriptTriggerConfig, TagConfig, Theme,
    ThemeMode, ThemePresentation, ThemeVariables, View,
};
pub use version::{ChangeAction, ProjectChange};

pub use store::revisions::{Application, RevisionAction, RevisionState};
