//! Reads and maintains macOS for Pumice.
//!
//! [`Engine`] is the entry point. All its functions block, so call them from a
//! background thread. Share one engine between the threads in an `Arc`.
//!
//! 1. Create an [`Engine`] with the folder for the history.
//! 2. Show the catalogs of `pumice_core`. Each entry contains its explanation.
//! 3. Run a task with [`Engine::run_task`]. A callback receives each line of the
//!    output. A `Control` cancels a long function from another thread.
//! 4. Measure `LOCATIONS` with [`Engine::scan`]. A callback receives a
//!    [`LocationReport`] after each location. Pass each [`Item`] of the report to
//!    [`Engine::trash`], or the location to [`Engine::clean`]. The field `removal`
//!    of the location tells which function applies.
//! 5. Read the hidden settings with [`Engine::read_settings`]. After
//!    [`Engine::change_setting`], offer the step in `Setting::reload`.
//! 6. Read the startup items with [`Engine::startup_items`], and the health with
//!    [`Engine::health`]. `Readings::checks` returns the levels and the reasons.
//! 7. Show [`Engine::history`]. [`Engine::undo`] returns to the state before an
//!    entry, and [`Engine::restore_all_settings`] resets all settings.
//!
//! Each function that changes something adds an entry to the history. The errors
//! contain texts for the user.
//!
//! The other functions serve the window of the app: [`show_earlier_instance`],
//! [`WindowFrame`], [`read_text`], [`write_text`], [`play_trash_sound`], and
//! [`wait_before_quit`].

mod application;
mod boundary;
mod command;
mod defaults;
mod engine;
mod folder;
mod health;
mod instance;
mod parallel;
mod preferences;
mod quit;
mod scan;
mod settings;
mod signature;
mod sound;
mod startup;
mod system;
mod trash;
mod usage;
mod window_frame;

pub use application::{AppProblem, AppReport};
pub use defaults::{read_text, write_text};
pub use engine::{Engine, TrashReport};
pub use health::Machine;
pub use instance::show_earlier_instance;
pub use preferences::DamagedPreferences;
pub use quit::wait_before_quit;
pub use scan::{FileQuery, FileSearch, Item, LocationReport, LocationState};
pub use settings::SettingState;
pub use sound::play_trash_sound;
pub use startup::StartupReport;
pub use usage::Usage;
pub use window_frame::WindowFrame;
