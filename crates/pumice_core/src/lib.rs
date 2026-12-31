//! The knowledge of Pumice, without a user interface and without changes to the
//! Mac.
//!
//! The crate contains catalogs. Each entry explains what it changes, what the
//! user loses, how to return, and which document proves the effect.
//!
//! - [`SYMPTOMS`] leads from a problem to its [`Remedy`]
//! - [`TASKS`] contains the maintenance tasks and their commands
//! - [`SETTINGS`] contains the hidden settings of macOS
//! - [`LOCATIONS`] contains the folders that use disk space
//! - [`BACKGROUND_JOBS`] contains the work that macOS does by itself
//!
//! The other modules understand the values that `pumice_macos` reads.
//! [`Readings::checks`] turns measured values into levels and reasons.
//! [`History`] records each change, so the user can undo it.
//!
//! `pumice_macos` runs the tasks. Its `Engine` is the entry point of the app.

#![forbid(unsafe_code)]

mod background;
mod command;
mod control;
mod error;
mod health;
mod history;
mod location;
mod setting;
mod size;
mod source;
mod startup;
mod symptom;
mod task;
mod value;

pub use background::{BACKGROUND_JOBS, BackgroundJob, PERIODIC_EXPLANATION};
pub use command::{FixedCommand, display_command};
pub use control::Control;
pub use error::Error;
pub use health::{
    Backup, Battery, Check, DiskSpace, FileVault, Level, MemoryPressure, Power, Readings, Subject,
    Updates,
};
pub use history::{
    Action, AgentStatus, Entry, History, Outcome, Overview, Place, Record, TrashedItem,
};
pub use location::{
    APP_FILES, Access, CARGO_TARGETS, DAMAGED_PREFERENCES, Group, LARGE_FILES, LOCATIONS, Location,
    Parts, Recovery, Removal, location,
};
pub use setting::{Area, Choice, Constant, Host, Kind, Reload, SETTINGS, Setting, SettingId};
pub use size::format_size;
pub use source::Source;
pub use startup::{
    Domain, Job, LoginItem, Owner, Signer, StartupItem, StartupKind, StartupProblem, StartupState,
    Trigger, is_apple_label, parse_login_items, service_file,
};
pub use symptom::{Remedy, SYMPTOMS, Symptom};
pub use task::{Afterwards, Impact, TASKS, Task, TaskId};
pub use value::Value;
