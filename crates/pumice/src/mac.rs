//! Everything that the window reads and changes on the Mac.
//!
//! The tests and the pictures replace [`Engine`] with an invented Mac, so they
//! change nothing on the Mac of the developer.

use std::path::{Path, PathBuf};

use pumice_core::{
    Control, Entry, Error, Location, Overview, Readings, SettingId, StartupItem, TaskId, Value,
};
use pumice_macos::{
    AppReport, DamagedPreferences, Engine, FileQuery, FileSearch, Item, LocationReport, Machine,
    SettingState, StartupReport, TrashReport,
};

/// The functions of the Mac. All of them block, except for the sound.
///
/// [`Engine`] documents each function.
#[allow(
    clippy::missing_errors_doc,
    reason = "the functions of the engine describe their errors"
)]
pub trait Mac: Send + Sync + 'static {
    fn health(&self) -> Readings;
    fn machine(&self) -> Machine;
    fn run_task(
        &self,
        id: TaskId,
        control: &Control,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<Entry, Error>;
    fn check_app(&self, app: &Path) -> Result<AppReport, Error>;
    fn damaged_preferences(&self, control: &Control) -> Result<Vec<DamagedPreferences>, Error>;
    fn scan(
        &self,
        locations: &[&'static Location],
        control: &Control,
        on_report: &mut dyn FnMut(LocationReport),
    ) -> Result<(), Error>;
    fn find_cargo_targets(
        &self,
        folders: &[PathBuf],
        control: &Control,
    ) -> Result<LocationReport, Error>;
    /// Searches the home folder if `folders` is empty.
    fn find_large_files(
        &self,
        folders: &[PathBuf],
        query: FileQuery,
        control: &Control,
    ) -> Result<FileSearch, Error>;
    fn trash(&self, items: &[Item]) -> Result<TrashReport, Error>;
    fn clean(
        &self,
        location: &'static Location,
        control: &Control,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<Entry, Error>;
    fn play_trash_sound(&self);
    fn read_settings(&self) -> Result<Vec<SettingState>, Error>;
    fn change_setting(&self, id: SettingId, value: Option<Value>) -> Result<Entry, Error>;
    fn restore_setting(&self, id: SettingId) -> Result<Entry, Error>;
    fn restore_all_settings(&self) -> Result<Vec<Entry>, Error>;
    fn startup_items(&self) -> Result<StartupReport, Error>;
    fn agent_commands(&self, item: &StartupItem, is_on: bool) -> Result<Vec<String>, Error>;
    fn set_agent(&self, item: &StartupItem, is_on: bool) -> Result<Entry, Error>;
    fn history(&self) -> Result<Overview, Error>;
    fn undo(&self, entry: u64, item: Option<usize>) -> Result<(), Error>;
    fn clear_history(&self) -> Result<(), Error>;
}

impl Mac for Engine {
    fn health(&self) -> Readings {
        self.health()
    }

    fn machine(&self) -> Machine {
        self.machine()
    }

    fn run_task(
        &self,
        id: TaskId,
        control: &Control,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<Entry, Error> {
        self.run_task(id, control, on_line)
    }

    fn check_app(&self, app: &Path) -> Result<AppReport, Error> {
        self.check_app(app)
    }

    fn damaged_preferences(&self, control: &Control) -> Result<Vec<DamagedPreferences>, Error> {
        self.damaged_preferences(control)
    }

    fn scan(
        &self,
        locations: &[&'static Location],
        control: &Control,
        on_report: &mut dyn FnMut(LocationReport),
    ) -> Result<(), Error> {
        self.scan(locations, control, on_report)
    }

    fn find_cargo_targets(
        &self,
        folders: &[PathBuf],
        control: &Control,
    ) -> Result<LocationReport, Error> {
        self.find_cargo_targets(folders, control)
    }

    fn find_large_files(
        &self,
        folders: &[PathBuf],
        query: FileQuery,
        control: &Control,
    ) -> Result<FileSearch, Error> {
        if folders.is_empty() {
            self.find_large_files(query, control)
        } else {
            self.find_large_files_in(folders, query, control)
        }
    }

    fn trash(&self, items: &[Item]) -> Result<TrashReport, Error> {
        self.trash(items)
    }

    fn clean(
        &self,
        location: &'static Location,
        control: &Control,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<Entry, Error> {
        self.clean(location, control, on_line)
    }

    fn play_trash_sound(&self) {
        pumice_macos::play_trash_sound();
    }

    fn read_settings(&self) -> Result<Vec<SettingState>, Error> {
        self.read_settings()
    }

    fn change_setting(&self, id: SettingId, value: Option<Value>) -> Result<Entry, Error> {
        self.change_setting(id, value)
    }

    fn restore_setting(&self, id: SettingId) -> Result<Entry, Error> {
        self.restore_setting(id)
    }

    fn restore_all_settings(&self) -> Result<Vec<Entry>, Error> {
        self.restore_all_settings()
    }

    fn startup_items(&self) -> Result<StartupReport, Error> {
        self.startup_items(&Control::default())
    }

    fn agent_commands(&self, item: &StartupItem, is_on: bool) -> Result<Vec<String>, Error> {
        self.agent_commands(item, is_on)
    }

    fn set_agent(&self, item: &StartupItem, is_on: bool) -> Result<Entry, Error> {
        self.set_agent(item, is_on)
    }

    fn history(&self) -> Result<Overview, Error> {
        self.history()
    }

    fn undo(&self, entry: u64, item: Option<usize>) -> Result<(), Error> {
        self.undo(entry, item)
    }

    fn clear_history(&self) -> Result<(), Error> {
        self.clear_history()
    }
}
