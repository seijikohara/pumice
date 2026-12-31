//! The entry point of the crate.

use std::{
    env,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use pumice_core::{
    Action, AgentStatus, Control, Entry, Error, History, LOCATIONS, Location, Outcome, Overview,
    Place, Readings, Record, Removal, Setting, SettingId, StartupItem, TaskId, TrashedItem, Value,
};

use crate::{
    application::{self, AppReport},
    command::{Invocation, terminal_search_path},
    health::{self, Machine},
    preferences::{self, DamagedPreferences},
    scan::{self, FileQuery, FileSearch, Item, Limits, LocationReport},
    settings::{self, SettingState},
    startup::{self, Agent, LAUNCHCTL, StartupReport},
    trash,
};

/// The README shows less than 15 seconds for 900,000 files, so the time is sufficient
/// for a large disk. A search of 250,000 files and 150,000 packages with both numbers
/// at their limits needed 310 MB of memory.
const SEARCH_LIMITS: Limits = Limits {
    time: Duration::from_secs(5 * 60),
    files: 10_000,
    packages: 50_000,
};

/// The result of a move to the Trash.
#[derive(Debug, Default)]
pub struct TrashReport {
    /// The items in the Trash.
    pub moved: Vec<Item>,
    /// The reasons why the other items stayed.
    pub failures: Vec<Error>,
}

/// Runs everything that Pumice offers, and records each change in the history.
///
/// All functions block. Call them from a background thread.
#[derive(Debug)]
pub struct Engine {
    home: PathBuf,
    history: History,
    /// The entries that an earlier run did not end, and that the file does not contain in
    /// their complete form. `None` means that the engine did not look for them.
    interrupted: Mutex<Option<Vec<Interrupted>>>,
    /// The path of `launchctl`. The tests replace it with a script.
    launchctl: String,
    /// The search path of the developer tools. The login shell needs some time to
    /// report it, so the engine asks once.
    search_path: OnceLock<OsString>,
    /// The number of running functions that change the Mac or the history.
    running: AtomicUsize,
}

/// An operation that an earlier run of the app started, but did not end.
#[derive(Clone, Debug)]
struct Interrupted {
    id: u64,
    /// The items of a move that left their original paths, with their places. `None`
    /// means another operation, whose result nobody knows.
    moved: Option<Vec<TrashedItem>>,
}

impl Interrupted {
    /// Looks for the items of the operation.
    fn new(home: &Path, entry: Entry) -> Self {
        let moved = match entry.action {
            Action::Trash { mut items } => {
                for item in &mut items {
                    if item.place == Place::Planned {
                        item.place = trash::locate(home, item);
                    }
                }
                Some(moved_items(items))
            }
            _ => None,
        };
        Self {
            id: entry.id,
            moved,
        }
    }

    /// Changes the entry to its complete form.
    fn complete(&self, entry: &mut Entry) {
        match &self.moved {
            Some(items) => end_move(entry, items.clone()),
            None => entry.outcome = Outcome::Unknown,
        }
    }
}

/// Counts a running function until its end.
struct Running<'a>(&'a AtomicUsize);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Engine {
    /// Creates an engine for the present user. The history is in the folder, which
    /// the first change creates.
    ///
    /// # Errors
    ///
    /// Returns an error if the user has no home folder.
    pub fn new(data_folder: impl Into<PathBuf>) -> Result<Self, Error> {
        let home = env::home_dir()
            .ok_or_else(|| Error::at("~")(io::Error::from(io::ErrorKind::NotFound)))?;
        Self::with_home(&home, data_folder)
    }

    fn with_home(home: &Path, data_folder: impl Into<PathBuf>) -> Result<Self, Error> {
        Ok(Self {
            // The scans refuse each path that contains a symbolic link.
            home: home.canonicalize().map_err(Error::at(home))?,
            history: History::new(data_folder),
            interrupted: Mutex::new(None),
            launchctl: LAUNCHCTL.to_owned(),
            search_path: OnceLock::new(),
            running: AtomicUsize::new(0),
        })
    }

    /// Returns whether a function changes the Mac or the history now. The app must
    /// not end before the function returns.
    pub fn is_busy(&self) -> bool {
        self.running.load(Ordering::Relaxed) > 0
    }

    fn running(&self) -> Running<'_> {
        self.running.fetch_add(1, Ordering::Relaxed);
        Running(&self.running)
    }

    /// Returns the record of all changes.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not readable.
    pub fn history(&self) -> Result<Overview, Error> {
        let waiting = self.recover();
        let mut overview = self.history.overview()?;
        // A full disk can prevent that the file contains the interruption.
        overview.entries.retain_mut(|entry| {
            let interrupted = waiting.iter().find(|(other, _)| other.id == entry.id);
            let Some((interrupted, _)) = interrupted.filter(|_| entry.is_running()) else {
                return true;
            };
            interrupted.complete(entry);
            // A move without an effect leaves no entry.
            interrupted
                .moved
                .as_ref()
                .is_none_or(|items| !items.is_empty())
        });
        Ok(overview)
    }

    /// Removes the entries of all complete operations. The original values of the
    /// settings stay.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not writable.
    pub fn clear_history(&self) -> Result<(), Error> {
        let _running = self.running();
        self.recover();
        self.history.clear()
    }

    /// Completes the entries whose operations another run of the app started, but did
    /// not end. Returns the entries that the file does not contain in their complete
    /// form, with the reasons. The next call tries only these entries again.
    fn recover(&self) -> Vec<(Interrupted, Error)> {
        let mut interrupted = self.lock_interrupted();
        if interrupted.is_none() {
            match self.history.entries() {
                Ok(entries) => {
                    let entries = entries.into_iter().filter(Entry::is_running);
                    let found = entries.map(|entry| {
                        log::warn!("The app ended during the operation \"{}\"", entry.title);
                        Interrupted::new(&self.home, entry)
                    });
                    *interrupted = Some(found.collect());
                }
                Err(error) => log::error!("Cannot complete the history: {error}"),
            }
        }
        let mut waiting = Vec::new();
        for entry in interrupted.iter_mut().flat_map(std::mem::take) {
            if let Err(error) = self.complete(&entry) {
                log::error!("Cannot complete an entry of the history: {error}");
                waiting.push((entry, error));
            }
        }
        if let Some(interrupted) = interrupted.as_mut() {
            interrupted.extend(waiting.iter().map(|(entry, _)| entry.clone()));
        }
        waiting
    }

    fn lock_interrupted(&self) -> MutexGuard<'_, Option<Vec<Interrupted>>> {
        self.interrupted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the complete form of an entry.
    fn complete(&self, interrupted: &Interrupted) -> Result<(), Error> {
        let entry = self.history.entry(interrupted.id)?;
        // Another copy of the app can complete the entry between two attempts.
        if !entry.is_some_and(|entry| entry.is_running()) {
            return Ok(());
        }
        if interrupted.moved.as_ref().is_some_and(Vec::is_empty) {
            return self.history.remove(interrupted.id);
        }
        self.history
            .edit(interrupted.id, |entry| interrupted.complete(entry))
            .map(drop)
    }

    /// Records an operation that starts now. An operation with a way back must not
    /// start without its record.
    fn begin(&self, record: Record) -> Result<Entry, Error> {
        self.recover();
        // The search for interrupted operations must not find the operations of this run.
        self.lock_interrupted().get_or_insert_default();
        self.history.begin(record)
    }

    /// Records the end of an operation.
    fn finish(&self, id: u64, output: String, result: Result<(), Error>) -> Result<Entry, Error> {
        let outcome = match &result {
            Ok(()) => Outcome::Done,
            Err(error) => Outcome::Failed {
                reason: error.to_string(),
            },
        };
        let entry = self.history.edit(id, |entry| {
            entry.output = output;
            entry.outcome = outcome;
        });
        match (result, entry) {
            (Ok(()), entry) => entry.map_err(not_recorded),
            (Err(error), entry) => {
                if let Err(error) = entry {
                    log::error!("The history does not contain a failure: {error}");
                }
                Err(error)
            }
        }
    }

    /// Runs a task, and reports each line of the output. A task with
    /// `needs_administrator` shows the password window of macOS.
    ///
    /// A cancellation ends the commands of the user. macOS does not let Pumice end
    /// a command of the administrator after the password.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotAuthorized`] if the user closes the password window,
    /// [`Error::NotRecorded`] if the task succeeded without a complete record, and
    /// another error if a command fails.
    pub fn run_task(
        &self,
        id: TaskId,
        control: &Control,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<Entry, Error> {
        let task = id.task();
        self.run_recorded(
            Invocation::for_task(task),
            Record {
                title: task.title.to_owned(),
                commands: task.shown_commands(),
                action: Action::Task { id },
            },
            control,
            on_line,
        )
    }

    /// Runs the command that removes the data of a location with
    /// [`Removal::Command`]. The command does not use the Trash.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoTool`] if the tool is not installed,
    /// [`Error::NotRemovable`] for a location without a command, and another error
    /// if the command fails.
    pub fn clean(
        &self,
        location: &'static Location,
        control: &Control,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<Entry, Error> {
        let Removal::Command(command) = location.removal else {
            return Err(Error::NotRemovable("It has no command".to_owned()));
        };
        // Only the commands of the catalog run.
        if !LOCATIONS.contains(location) {
            return Err(Error::NotRemovable("It is not in the catalog".to_owned()));
        }
        let run = Invocation::tool(&command, self.search_path.get_or_init(terminal_search_path))?;
        self.run_recorded(
            vec![run],
            Record {
                title: format!("Clean {}", location.title),
                commands: vec![command.display()],
                action: Action::Clean {
                    location: location.id.to_owned(),
                },
            },
            control,
            on_line,
        )
    }

    /// Runs commands without a way back. A record would not help the user to undo them,
    /// so the commands also run if the history is not writable. On a full disk, the
    /// history has no space until a task frees some.
    fn run_recorded(
        &self,
        runs: Vec<Invocation>,
        record: Record,
        control: &Control,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<Entry, Error> {
        if control.is_canceled() {
            return Err(Error::Canceled);
        }
        let _running = self.running();
        let entry = self.begin(record);
        let mut output = String::new();
        let result = runs.iter().try_for_each(|run| {
            run.run(control, &mut |line| {
                output.push_str(line);
                output.push('\n');
                on_line(line);
            })
            .map(drop)
        });
        if let Err(error @ Error::NotAuthorized) = result {
            // No command started.
            if let Ok(entry) = entry {
                self.forget(entry.id);
            }
            return Err(error);
        }
        match entry {
            Ok(entry) => self.finish(entry.id, output, result),
            Err(error) => {
                log::error!("The history does not contain an operation: {error}");
                result.and(Err(not_recorded(error)))
            }
        }
    }

    /// Removes the entry of an operation that changed nothing.
    fn forget(&self, id: u64) {
        if let Err(error) = self.history.remove(id) {
            log::error!("The history contains an operation without an effect: {error}");
        }
    }

    /// Reads all hidden settings.
    ///
    /// # Errors
    ///
    /// Returns an error if a domain or the history is not readable.
    pub fn read_settings(&self) -> Result<Vec<SettingState>, Error> {
        let mut originals = self.history.originals()?;
        Ok(settings::read_all()?
            .into_iter()
            .map(|(setting, value)| {
                let original = originals.remove(&setting.id);
                SettingState {
                    setting,
                    value,
                    is_changed: original.is_some(),
                    original: original.flatten(),
                    is_managed: settings::is_managed(setting),
                }
            })
            .collect())
    }

    /// Changes a hidden setting. `None` returns to the standard of macOS.
    ///
    /// The change is visible after the step in `Setting::reload`. The caller starts
    /// this step, because it can close windows.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidValue`] for a value that the setting does not offer,
    /// and [`Error::ValueNotKept`] if macOS keeps another value.
    pub fn change_setting(&self, id: SettingId, value: Option<Value>) -> Result<Entry, Error> {
        self.change(id.setting(), value)
    }

    fn change(&self, setting: &Setting, value: Option<Value>) -> Result<Entry, Error> {
        if let Some(value) = &value
            && !setting.accepts(value)
        {
            return Err(Error::InvalidValue(value.to_string()));
        }
        self.write_setting(setting, value)
    }

    /// Writes a value that the setting offers or that it had before.
    fn write_setting(&self, setting: &Setting, value: Option<Value>) -> Result<Entry, Error> {
        let _running = self.running();
        let before = settings::read(setting)?;
        // The original value must be safe before the change.
        self.history.keep_original(setting.id, before.clone())?;
        let entry = self.begin(Record {
            title: setting.title.to_owned(),
            commands: vec![
                settings::command(setting, value.as_ref())
                    .shown()
                    .to_owned(),
            ],
            action: Action::Setting {
                id: setting.id,
                before,
                after: value.clone(),
            },
        })?;
        let result = settings::write(setting, value.as_ref());
        let entry = self.finish(entry.id, String::new(), result)?;
        self.forget_if_original(setting, value.as_ref())
            .map_err(not_recorded)?;
        Ok(entry)
    }

    /// Forgets the original value if the setting has it again.
    fn forget_if_original(&self, setting: &Setting, value: Option<&Value>) -> Result<(), Error> {
        let originals = self.history.originals()?;
        match originals.get(&setting.id) {
            Some(original) if settings::is_same(original.as_ref(), value) => {
                self.history.forget_original(setting.id)
            }
            _ => Ok(()),
        }
    }

    /// Returns a setting to the value before the first change of Pumice.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NothingToUndo`] if Pumice did not change the setting.
    pub fn restore_setting(&self, id: SettingId) -> Result<Entry, Error> {
        self.restore(id.setting())
    }

    fn restore(&self, setting: &Setting) -> Result<Entry, Error> {
        let original = self
            .history
            .originals()?
            .remove(&setting.id)
            .ok_or(Error::NothingToUndo)?;
        self.write_setting(setting, original)
    }

    /// Returns all settings to the values before the first change of Pumice. A
    /// failure does not stop the function.
    ///
    /// # Errors
    ///
    /// Returns the first failure after the last setting.
    pub fn restore_all_settings(&self) -> Result<Vec<Entry>, Error> {
        let _running = self.running();
        let mut entries = Vec::new();
        let mut failure = None;
        for id in self.history.originals()?.into_keys() {
            match self.restore_setting(id) {
                Ok(entry) => entries.push(entry),
                // A setting that did not change matters more than a missing record.
                Err(error) if matches!(failure, None | Some(Error::NotRecorded(_))) => {
                    failure = Some(error);
                }
                Err(error) => log::error!("Cannot reset {id:?}: {error}"),
            }
        }
        failure.map_or(Ok(entries), Err)
    }

    /// Measures locations of the catalog, and reports each of them as soon as it is
    /// complete. The order is the one of the argument.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Canceled`] after a cancellation. A location that is not
    /// readable has a [`LocationState`](crate::LocationState) instead of an error.
    pub fn scan(
        &self,
        locations: &[&'static Location],
        control: &Control,
        on_report: &mut dyn FnMut(LocationReport),
    ) -> Result<(), Error> {
        for location in locations {
            on_report(scan::scan(&self.home, location, control)?);
        }
        Ok(())
    }

    /// Searches folders for the build folders of Cargo. The search also enters hidden
    /// folders, except for the ones directly in the home folder.
    ///
    /// # Errors
    ///
    /// Returns [`Error::OutsideFolder`] if a folder is not in the home folder, and
    /// [`Error::Canceled`] after a cancellation.
    pub fn find_cargo_targets(
        &self,
        folders: &[PathBuf],
        control: &Control,
    ) -> Result<LocationReport, Error> {
        scan::find_cargo_targets(&self.home, folders, control)
    }

    /// Searches the home folder for large files. The search leaves out the Library
    /// folder, hidden folders, caches, and the libraries of Photos and Music.
    ///
    /// [`FileQuery::includes_apps`] adds the Library folder and hidden folders. Pumice
    /// only shows their files, because each of them belongs to an app or a tool.
    ///
    /// macOS asks the user for the access to the folders Desktop, Documents, and
    /// Downloads.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Canceled`] after a cancellation.
    pub fn find_large_files(
        &self,
        query: FileQuery,
        control: &Control,
    ) -> Result<FileSearch, Error> {
        self.find_large_files_in(std::slice::from_ref(&self.home), query, control)
    }

    /// Searches folders for large files. The search leaves out the same items as
    /// [`Self::find_large_files`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::OutsideFolder`] if a folder is not in the home folder,
    /// [`Error::NotSearchable`] if it contains the data of apps or tools, such as a
    /// hidden folder without [`FileQuery::includes_apps`], and
    /// [`Error::Canceled`] after a cancellation.
    pub fn find_large_files_in(
        &self,
        folders: &[PathBuf],
        query: FileQuery,
        control: &Control,
    ) -> Result<FileSearch, Error> {
        scan::find_large_files(&self.home, folders, query, SEARCH_LIMITS, control)
    }

    /// Moves items to the Trash, and records them as one entry. The disk space becomes
    /// free only after the user empties the Trash.
    ///
    /// An item stays if it changed after the scan, if a symbolic link is in its path,
    /// or if macOS denies the move. [`TrashReport::failures`] contains the reasons.
    ///
    /// # Errors
    ///
    /// Returns an error if the history is not writable. All items stay then.
    pub fn trash(&self, items: &[Item]) -> Result<TrashReport, Error> {
        let _running = self.running();
        // The plan identifies each item, so the next run of the app finds it after an
        // interruption.
        let mut planned: Vec<TrashedItem> = items
            .iter()
            .map(|item| TrashedItem {
                original: item.path().to_owned(),
                file_id: item.identity().file,
                size: item.usage().size,
                place: Place::Planned,
            })
            .collect();
        let entry = self.begin(Record {
            title: move_title(&planned),
            commands: Vec::new(),
            action: Action::Trash {
                items: planned.clone(),
            },
        })?;
        let mut report = TrashReport::default();
        for (index, item) in items.iter().enumerate() {
            match trash::move_to_trash(&self.home, item) {
                Ok(place) => planned[index].place = place,
                Err(error) => {
                    report.failures.push(error);
                    continue;
                }
            }
            if let Err(error) = self.record_items(entry.id, &planned) {
                log::error!("Cannot record a move to the Trash: {error}");
                // The user could not find the way back without the history.
                match trash::put_back(&self.home, &planned[index]) {
                    Ok(()) => planned[index].place = Place::Planned,
                    Err(error) => {
                        report.failures.push(error);
                        report.moved.push(item.clone());
                    }
                }
                let staying = &items[index + usize::from(planned[index].place != Place::Planned)..];
                let failures = staying.iter().map(|item| item.path().to_owned());
                report.failures.extend(failures.map(Error::NoHistory));
                break;
            }
            report.moved.push(item.clone());
        }
        match self.finish_move(entry.id, planned) {
            Ok(()) => {}
            Err(error) if report.moved.is_empty() => {
                log::error!("The history contains a move without an effect: {error}");
            }
            Err(error) => report.failures.push(not_recorded(error)),
        }
        Ok(report)
    }

    fn record_items(&self, id: u64, items: &[TrashedItem]) -> Result<Entry, Error> {
        self.history.edit(id, |entry| {
            entry.action = Action::Trash {
                items: items.to_owned(),
            };
        })
    }

    /// Completes the entry of a move. The items that stayed leave the entry.
    fn finish_move(&self, id: u64, items: Vec<TrashedItem>) -> Result<(), Error> {
        let items = moved_items(items);
        if items.is_empty() {
            return self.history.remove(id);
        }
        self.history
            .edit(id, |entry| end_move(entry, items))
            .map(drop)
    }

    /// Undoes an entry of the history. For a move to the Trash, `item` selects one of
    /// its items by the position in the entry. `None` selects all of them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NothingToUndo`] if `Entry::can_undo` is false,
    /// [`Error::NotInTrash`] if the Trash does not contain the item anymore,
    /// [`Error::Occupied`] if another item is at the original path, and another
    /// error if the step fails. After an interruption, the function returns an error if
    /// the history is not writable.
    pub fn undo(&self, entry_id: u64, item: Option<usize>) -> Result<(), Error> {
        let _running = self.running();
        let waiting = self.recover();
        // The file would refuse the result of the undo too.
        if let Some((_, error)) = waiting.into_iter().find(|(entry, _)| entry.id == entry_id) {
            return Err(error);
        }
        let entry = self
            .history
            .entry(entry_id)?
            .filter(Entry::can_undo)
            .ok_or(Error::NothingToUndo)?;
        match &entry.action {
            Action::Setting { id, before, .. } => {
                let setting = id.setting();
                self.undo_setting(setting, before.as_ref())?;
            }
            Action::Trash { items } => return self.undo_move(entry_id, items, item),
            Action::Agent {
                label,
                file,
                before,
                ..
            } => {
                let agent = Agent::new(&self.home, &self.launchctl, label, file)?;
                agent.change(agent.status()?, *before)?;
            }
            Action::Task { .. } | Action::Clean { .. } => return Err(Error::NothingToUndo),
        }
        self.history
            .edit(entry_id, |entry| entry.outcome = Outcome::Undone)
            .map(drop)
            .map_err(not_recorded)
    }

    /// Returns items from the Trash. A failure does not stop the function.
    fn undo_move(
        &self,
        entry_id: u64,
        items: &[TrashedItem],
        selected: Option<usize>,
    ) -> Result<(), Error> {
        let selected: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(index, item)| selected.is_none_or(|one| one == *index) && item.can_return())
            .map(|(index, _)| index)
            .collect();
        let mut returned = Vec::new();
        let mut failures = Vec::new();
        for &index in &selected {
            match trash::put_back(&self.home, &items[index]) {
                Ok(()) => returned.push(index),
                Err(error) => failures.push(error),
            }
        }
        if !returned.is_empty() {
            self.history
                .edit(entry_id, |entry| {
                    if let Action::Trash { items } = &mut entry.action {
                        for &index in &returned {
                            items[index].place = Place::Original;
                        }
                    }
                    if !entry.action.can_undo() {
                        entry.outcome = Outcome::Undone;
                    }
                })
                .map_err(not_recorded)?;
        }
        let total = selected.len();
        match (failures.into_iter().next(), total) {
            (None, 0) => Err(Error::NothingToUndo),
            (None, _) => Ok(()),
            (Some(error), 1) => Err(error),
            (Some(error), _) => Err(Error::NotAllReturned {
                returned: returned.len(),
                total,
                reason: Box::new(error),
            }),
        }
    }

    fn undo_setting(&self, setting: &Setting, before: Option<&Value>) -> Result<(), Error> {
        self.history
            .keep_original(setting.id, settings::read(setting)?)?;
        settings::write(setting, before)?;
        self.forget_if_original(setting, before)
            .map_err(not_recorded)
    }

    /// Lists the programs that start by themselves.
    ///
    /// # Errors
    ///
    /// Returns an error if a folder is not readable, and [`Error::Canceled`] after a
    /// cancellation.
    pub fn startup_items(&self, control: &Control) -> Result<StartupReport, Error> {
        startup::read(&self.home, control)
    }

    /// Returns the commands that [`Self::set_agent`] runs.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotOwnAgent`] if `StartupItem::can_change` is false, and
    /// another error if the file changed.
    pub fn agent_commands(&self, item: &StartupItem, is_on: bool) -> Result<Vec<String>, Error> {
        let agent = self.agent(item)?;
        let before = item.status().map_or_else(|| agent.status(), Ok)?;
        Ok(agent.shown(before, target(is_on)))
    }

    fn agent(&self, item: &StartupItem) -> Result<Agent, Error> {
        let (Some(label), Some(file), true) = (&item.label, &item.file, item.can_change()) else {
            return Err(Error::NotOwnAgent(item.title.clone()));
        };
        Agent::new(&self.home, &self.launchctl, label, file)
    }

    /// Starts or stops a launch agent of the user, also for all later logins. The
    /// file stays.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotOwnAgent`] if `StartupItem::can_change` is false,
    /// [`Error::ForeignAgent`] if launchd uses the label for another file, and
    /// another error if `launchctl` fails.
    pub fn set_agent(&self, item: &StartupItem, is_on: bool) -> Result<Entry, Error> {
        let _running = self.running();
        let agent = self.agent(item)?;
        let before = agent.status()?;
        let after = target(is_on);
        let verb = if is_on { "Start" } else { "Stop" };
        let entry = self.begin(Record {
            title: format!("{verb} {}", item.title),
            commands: agent.shown(before, after),
            action: Action::Agent {
                label: item.label.clone().unwrap_or_default(),
                file: item.file.clone().unwrap_or_default(),
                before,
                is_on,
            },
        })?;
        let result = agent.change(before, after);
        self.finish(entry.id, String::new(), result)
    }

    /// Reads the values for the health of the Mac. `Readings::checks` explains them.
    pub fn health(&self) -> Readings {
        health::read()
    }

    /// Reads the names of the Mac and its system.
    pub fn machine(&self) -> Machine {
        health::machine()
    }

    /// Finds the preferences files that macOS cannot read.
    ///
    /// # Errors
    ///
    /// Returns an error if the folder is not readable.
    pub fn damaged_preferences(&self, control: &Control) -> Result<Vec<DamagedPreferences>, Error> {
        preferences::find(&self.home, control)
    }

    /// Checks an app that does not open. The function only reads.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoApp`] if the path is not an app.
    pub fn check_app(&self, app: &Path) -> Result<AppReport, Error> {
        application::check(app)
    }
}

/// Explains that the change is complete, although the history does not show it.
fn not_recorded(error: Error) -> Error {
    Error::NotRecorded(Box::new(error))
}

/// Returns the state that a switch leads to.
fn target(is_on: bool) -> AgentStatus {
    AgentStatus {
        is_enabled: is_on,
        is_loaded: is_on,
    }
}

/// Returns the items that are not at their original paths.
fn moved_items(mut items: Vec<TrashedItem>) -> Vec<TrashedItem> {
    items.retain(|item| !matches!(item.place, Place::Planned | Place::Original));
    items
}

/// Changes the entry of a move to its form after the end of the move.
fn end_move(entry: &mut Entry, items: Vec<TrashedItem>) {
    let is_lost = items.iter().any(|item| item.place == Place::Unknown);
    entry.title = move_title(&items);
    entry.action = Action::Trash { items };
    entry.outcome = if is_lost {
        Outcome::Unknown
    } else {
        Outcome::Done
    };
}

fn move_title(items: &[TrashedItem]) -> String {
    match items {
        [item] => {
            let name = item.original.file_name().unwrap_or_default();
            format!("Move {} to the Trash", name.display())
        }
        _ => format!("Move {} items to the Trash", items.len()),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt as _};

    use pumice_core::{Host, StartupKind, location};

    use super::*;
    use crate::{
        settings::tests::TestSetting,
        startup::tests::{LABEL, Launchctl, OFF, ON, WAITING_FOR_LOGIN, agent},
    };

    fn engine() -> (tempfile::TempDir, Engine) {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("home");
        fs::create_dir(&home).unwrap();
        let engine = Engine::with_home(&home, folder.path().join("data")).unwrap();
        (folder, engine)
    }

    /// Creates logs in the invented home, and finds them with a scan. The largest is the
    /// first.
    fn logs(engine: &Engine, names: &[&str]) -> Vec<Item> {
        let folder = engine.home.join("Library/Logs");
        fs::create_dir_all(&folder).unwrap();
        for (index, name) in names.iter().enumerate() {
            let size = (names.len() - index) * 100_000;
            fs::write(folder.join(name), vec![b'x'; size]).unwrap();
        }
        let logs = location("logs").unwrap();
        scan::scan(&engine.home, logs, &Control::default())
            .unwrap()
            .items
    }

    /// Runs `work` while the history is not writable.
    fn with_closed_history<T>(engine: &Engine, work: impl FnOnce() -> T) -> T {
        let set_mode = |mode| {
            let permissions = fs::Permissions::from_mode(mode);
            fs::set_permissions(engine.history.folder(), permissions).unwrap();
        };
        set_mode(0o500);
        let result = work();
        set_mode(0o700);
        result
    }

    fn entries(engine: &Engine) -> Vec<Entry> {
        engine.history().unwrap().entries
    }

    #[test]
    #[ignore = "the test changes the real settings"]
    fn a_setting_returns_to_the_first_value() {
        let setting = TestSetting::new("io.github.seijikohara.pumice.tests.first", Host::Any);
        let (_folder, engine) = engine();
        let read = || settings::read(&setting).unwrap();
        settings::write(&setting, Some(&Value::Boolean(false))).unwrap();
        engine.change(&setting, Some(Value::Boolean(true))).unwrap();
        engine.change(&setting, None).unwrap();
        assert_eq!(read(), None);
        assert_eq!(engine.history.originals().unwrap().len(), 1);
        engine.restore(&setting).unwrap();
        assert_eq!(read(), Some(Value::Boolean(false)));
        assert!(engine.history.originals().unwrap().is_empty());
        assert!(matches!(
            engine.restore(&setting),
            Err(Error::NothingToUndo)
        ));
        assert_eq!(engine.history.entries().unwrap().len(), 3);
    }

    #[test]
    #[ignore = "the test changes the real settings"]
    fn a_setting_refuses_a_foreign_value() {
        let setting = TestSetting::new("io.github.seijikohara.pumice.tests.foreign", Host::Any);
        let (_folder, engine) = engine();
        assert!(matches!(
            engine.change(&setting, Some(Value::Text("x; rm".to_owned()))),
            Err(Error::InvalidValue(_))
        ));
        assert_eq!(settings::read(&setting).unwrap(), None);
        assert!(engine.history.entries().unwrap().is_empty());
    }

    #[test]
    #[ignore = "the test changes the real settings"]
    fn an_undone_setting_is_not_changed() {
        let setting = TestSetting::new("io.github.seijikohara.pumice.tests.undo", Host::Any);
        let (_folder, engine) = engine();
        engine.change(&setting, Some(Value::Boolean(true))).unwrap();
        engine.undo_setting(&setting, None).unwrap();
        assert_eq!(settings::read(&setting).unwrap(), None);
        assert!(engine.history.originals().unwrap().is_empty());
    }

    #[test]
    #[ignore = "the test changes the real settings"]
    fn a_setting_changes_only_with_a_record() {
        let setting = TestSetting::new("io.github.seijikohara.pumice.tests.record", Host::Any);
        let (_folder, engine) = engine();
        // The first change creates the folder of the history.
        engine
            .change(&setting, Some(Value::Boolean(false)))
            .unwrap();
        let result = with_closed_history(&engine, || {
            engine.change(&setting, Some(Value::Boolean(true)))
        });
        assert!(matches!(result, Err(Error::File { .. })));
        assert_eq!(
            settings::read(&setting).unwrap(),
            Some(Value::Boolean(false))
        );
    }

    #[test]
    #[ignore = "the test uses the real Trash"]
    fn the_history_returns_the_items_of_one_move() {
        let (_folder, engine) = engine();
        let items = logs(&engine, &["a.log", "b.log", "c.log"]);
        // One of the items changes after the scan.
        fs::rename(items[1].path(), engine.home.join("old")).unwrap();
        fs::write(items[1].path(), "new").unwrap();
        let report = engine.trash(&items).unwrap();
        assert_eq!(report.moved, [items[0].clone(), items[2].clone()]);
        assert!(matches!(report.failures[..], [Error::ChangedSinceScan(_)]));
        assert_eq!(fs::read_to_string(items[1].path()).unwrap(), "new");

        let entry = entries(&engine).remove(0);
        assert_eq!(entry.title, "Move 2 items to the Trash");
        assert_eq!(entry.outcome, Outcome::Done);
        // Each item has its own way back.
        engine.undo(entry.id, Some(1)).unwrap();
        assert!(!items[0].path().exists());
        assert!(items[2].path().exists());
        assert!(matches!(
            engine.undo(entry.id, Some(1)),
            Err(Error::NothingToUndo)
        ));
        assert!(entries(&engine)[0].can_undo());
        engine.undo(entry.id, None).unwrap();
        assert!(items[0].path().exists());
        assert_eq!(entries(&engine)[0].outcome, Outcome::Undone);
        assert!(matches!(
            engine.undo(entry.id, None),
            Err(Error::NothingToUndo)
        ));
    }

    #[test]
    fn a_move_that_changes_nothing_leaves_no_entry() {
        let (_folder, engine) = engine();
        let items = logs(&engine, &["a.log"]);
        fs::remove_file(items[0].path()).unwrap();
        let report = engine.trash(&items).unwrap();
        assert!(report.moved.is_empty());
        assert_eq!(report.failures.len(), 1);
        assert!(entries(&engine).is_empty());
    }

    #[test]
    fn an_item_stays_if_the_history_is_not_writable() {
        let (_folder, engine) = engine();
        let items = logs(&engine, &["a.log", "b.log"]);
        engine
            .begin(Record {
                title: "Test".to_owned(),
                commands: Vec::new(),
                action: Action::Task {
                    id: TaskId::ListSnapshots,
                },
            })
            .unwrap();
        let result = with_closed_history(&engine, || engine.trash(&items));
        assert!(matches!(result, Err(Error::File { .. })));
        assert!(items.iter().all(|item| item.path().exists()));
    }

    /// Creates the state after an interrupted move: the first item is in the Trash of the
    /// invented home, the second one stayed, and the third one disappeared.
    fn interrupted_move(engine: &Engine) -> (Entry, Vec<Item>) {
        let items = logs(engine, &["moved.log", "waiting.log", "lost.log"]);
        let planned = |item: &Item| TrashedItem {
            original: item.path().to_owned(),
            file_id: item.identity().file,
            size: item.usage().size,
            place: Place::Planned,
        };
        let entry = engine
            .begin(Record {
                title: "Move 3 items to the Trash".to_owned(),
                commands: Vec::new(),
                action: Action::Trash {
                    items: items.iter().map(planned).collect(),
                },
            })
            .unwrap();
        let trash = engine.home.join(".Trash");
        fs::create_dir(&trash).unwrap();
        fs::rename(items[0].path(), trash.join("moved.log")).unwrap();
        fs::remove_file(items[2].path()).unwrap();
        (entry, items)
    }

    /// Creates the engine of the next run of the app.
    fn next_run(folder: &tempfile::TempDir, engine: &Engine) -> Engine {
        Engine::with_home(&engine.home, folder.path().join("data")).unwrap()
    }

    #[test]
    fn a_full_disk_only_delays_the_way_back() {
        let (folder, engine) = engine();
        let (entry, items) = interrupted_move(&engine);
        let next = next_run(&folder, &engine);
        let (shown, refused) = with_closed_history(&next, || {
            (entries(&next).remove(0), next.undo(entry.id, None))
        });
        // The page shows where the items are, although the file does not contain it.
        assert_eq!(shown.outcome, Outcome::Unknown);
        let Action::Trash { items: found } = &shown.action else {
            unreachable!();
        };
        let trashed = engine.home.join(".Trash/moved.log");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].place, Place::Trash { path: trashed });
        assert_eq!(found[1].place, Place::Unknown);
        // The reason is the history, and the item is still in the Trash.
        assert!(matches!(refused, Err(Error::File { .. })), "{refused:?}");
        assert!(!items[0].path().exists());
        // The way back needs no restart of the app.
        next.undo(entry.id, None).unwrap();
        assert!(items[0].path().exists());
        assert_eq!(entries(&next)[0].outcome, Outcome::Undone);
    }

    #[test]
    fn a_later_recovery_does_not_touch_the_operations_of_this_run() {
        let (folder, engine) = engine();
        let record = |location: &str| Record {
            title: location.to_owned(),
            commands: Vec::new(),
            action: Action::Clean {
                location: location.to_owned(),
            },
        };
        for location in ["one", "two"] {
            engine.begin(record(location)).unwrap();
        }
        let next = next_run(&folder, &engine);
        with_closed_history(&next, || entries(&next));
        // Another copy of the app can complete an entry in the meantime.
        let edit = |entry: &mut Entry| entry.outcome = Outcome::Done;
        engine.history.edit(1, edit).unwrap();
        next.begin(record("three")).unwrap();
        let written = next.history.entries().unwrap().into_iter();
        let outcomes: Vec<_> = written.map(|entry| entry.outcome).collect();
        let expected = [Outcome::Running, Outcome::Unknown, Outcome::Done];
        assert_eq!(outcomes, expected);
        assert_eq!(entries(&next)[0].outcome, Outcome::Running);
    }

    #[test]
    fn the_next_run_completes_an_interrupted_move() {
        let (folder, engine) = engine();
        let (entry, items) = interrupted_move(&engine);
        let trash = engine.home.join(".Trash");
        let next = next_run(&folder, &engine);
        let completed = entries(&next).remove(0);
        // Nobody knows what happened to the lost item.
        assert_eq!(completed.outcome, Outcome::Unknown);
        let Action::Trash { items: found } = &completed.action else {
            unreachable!();
        };
        // The item that stayed is not a part of the entry.
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[0].place,
            Place::Trash {
                path: trash.join("moved.log")
            }
        );
        assert_eq!(found[1].place, Place::Unknown);
        next.undo(entry.id, None).unwrap();
        assert!(items[0].path().exists());
        assert_eq!(entries(&next)[0].outcome, Outcome::Undone);
    }

    /// Creates an engine whose `launchctl` is a script, and an agent of the user.
    fn engine_with_agent() -> (tempfile::TempDir, Engine, Launchctl, PathBuf) {
        let (folder, mut engine) = engine();
        let agents = engine.home.join("Library/LaunchAgents");
        fs::create_dir_all(&agents).unwrap();
        let file = agents.join("agent.plist");
        fs::write(&file, agent("/bin/ls")).unwrap();
        let launchctl = Launchctl::new(folder.path());
        engine.launchctl = launchctl.program();
        (folder, engine, launchctl, file)
    }

    fn own_agent(engine: &Engine) -> StartupItem {
        let report = engine.startup_items(&Control::default()).unwrap();
        let mut items = report.items.into_iter();
        items
            .find(|item| item.kind == StartupKind::Agent && item.label.as_deref() == Some(LABEL))
            .unwrap()
    }

    #[test]
    fn an_undone_agent_has_both_parts_of_its_earlier_state() {
        let (_folder, engine, launchctl, _) = engine_with_agent();
        let item = own_agent(&engine);
        assert_eq!(item.status(), Some(WAITING_FOR_LOGIN));
        assert_eq!(engine.agent_commands(&item, false).unwrap().len(), 1);
        // The item was not loaded, so the change stops only its next start.
        let entry = engine.set_agent(&item, false).unwrap();
        assert_eq!(launchctl.status(), OFF);
        engine.undo(entry.id, None).unwrap();
        assert_eq!(launchctl.status(), WAITING_FOR_LOGIN);
        let entry = engine.set_agent(&item, true).unwrap();
        assert_eq!(launchctl.status(), ON);
        engine.undo(entry.id, None).unwrap();
        assert_eq!(launchctl.status(), WAITING_FOR_LOGIN);
        assert_eq!(entries(&engine)[0].outcome, Outcome::Undone);
    }

    #[test]
    fn a_failed_change_of_an_agent_is_in_the_history() {
        let (_folder, engine, launchctl, file) = engine_with_agent();
        let item = own_agent(&engine);
        launchctl.load(&file);
        launchctl.mark("stuck");
        assert!(matches!(
            engine.set_agent(&item, false),
            Err(Error::AgentStays { .. })
        ));
        assert_eq!(launchctl.status(), ON);
        let entry = entries(&engine).remove(0);
        assert!(entry.failure().unwrap().contains("Boot-out failed"));
        assert!(!entry.can_undo());
    }

    #[test]
    fn an_agent_with_the_label_of_another_file_stays() {
        let (_folder, engine, launchctl, _) = engine_with_agent();
        let item = own_agent(&engine);
        launchctl.load(Path::new("/Library/LaunchAgents/other.plist"));
        assert!(matches!(
            engine.set_agent(&item, false),
            Err(Error::ForeignAgent { .. })
        ));
        assert!(launchctl.log().is_empty());
        assert!(entries(&engine).is_empty());
    }

    #[test]
    fn a_result_without_a_record_is_not_a_failure_of_the_change() {
        let (_folder, engine) = engine();
        let folder = engine.history.folder().display().to_string();
        let record = Record {
            title: "Test".to_owned(),
            commands: Vec::new(),
            action: Action::Clean {
                location: "test".to_owned(),
            },
        };
        // The command closes the history, as a full disk does.
        let runs = vec![Invocation::new("/bin/chmod", &["500", &folder])];
        let result = engine.run_recorded(runs, record, &Control::default(), &mut |_| {});
        let permissions = fs::Permissions::from_mode(0o700);
        fs::set_permissions(engine.history.folder(), permissions).unwrap();
        assert!(matches!(result, Err(Error::NotRecorded(_))));
        assert_eq!(entries(&engine)[0].outcome, Outcome::Running);
    }

    #[test]
    fn a_task_runs_without_the_history() {
        let (_folder, engine) = engine();
        fs::create_dir(engine.history.folder()).unwrap();
        let result = with_closed_history(&engine, || {
            engine.run_task(TaskId::ListSnapshots, &Control::default(), &mut |_| {})
        });
        assert!(matches!(result, Err(Error::NotRecorded(_))));
        let record = Record {
            title: "Test".to_owned(),
            commands: Vec::new(),
            action: Action::Clean {
                location: "test".to_owned(),
            },
        };
        let runs = vec![Invocation::new("/bin/sh", &["-c", "echo one; exit 1"])];
        let mut lines = Vec::new();
        let result = with_closed_history(&engine, || {
            engine.run_recorded(runs, record, &Control::default(), &mut |line| {
                lines.push(line.to_owned());
            })
        });
        // The failure of the command is more important than the history.
        assert!(matches!(result, Err(Error::Command { .. })));
        assert_eq!(lines, ["one"]);
        assert!(entries(&engine).is_empty());
    }

    #[test]
    fn the_next_run_explains_an_interrupted_command() {
        let (folder, engine) = engine();
        for location in ["one", "two"] {
            engine
                .begin(Record {
                    title: "Test".to_owned(),
                    commands: Vec::new(),
                    action: Action::Clean {
                        location: location.to_owned(),
                    },
                })
                .unwrap();
        }
        let outcomes = |engine: &Engine| {
            let entries = entries(engine).into_iter();
            entries.map(|entry| entry.outcome).collect::<Vec<_>>()
        };
        // The operations of this run stay as they are.
        assert_eq!(outcomes(&engine), [Outcome::Running, Outcome::Running]);
        let restart = || Engine::with_home(&engine.home, folder.path().join("data")).unwrap();
        let unknown = [Outcome::Unknown, Outcome::Unknown];
        // A full disk does not hide the interruption.
        let next = restart();
        let seen = with_closed_history(&next, || outcomes(&next));
        assert_eq!(seen, unknown);
        assert_eq!(outcomes(&next), unknown);
        assert_eq!(outcomes(&restart()), unknown);
    }

    #[test]
    fn a_failed_command_is_in_the_history() {
        let (_folder, engine) = engine();
        let record = Record {
            title: "Test".to_owned(),
            commands: Vec::new(),
            action: Action::Clean {
                location: "test".to_owned(),
            },
        };
        let runs = vec![
            Invocation::new("/bin/echo", &["one"]),
            Invocation::new("/bin/sh", &["-c", "echo two; exit 1"]),
            Invocation::new("/bin/echo", &["three"]),
        ];
        let result = engine.run_recorded(runs, record, &Control::default(), &mut |_| {});
        assert!(matches!(result, Err(Error::Command { .. })));
        let entries = engine.history.entries().unwrap();
        assert_eq!(entries[0].output, "one\ntwo\n");
        assert!(entries[0].failure().unwrap().contains("two"));
        assert!(!entries[0].can_undo());
    }

    #[test]
    fn the_engine_is_busy_until_the_end_of_an_operation() {
        let (_folder, engine) = engine();
        let record = Record {
            title: "Test".to_owned(),
            commands: Vec::new(),
            action: Action::Clean {
                location: "test".to_owned(),
            },
        };
        assert!(!engine.is_busy());
        let runs = vec![Invocation::new("/bin/sh", &["-c", "echo one; exit 1"])];
        let mut states = Vec::new();
        let result = engine.run_recorded(runs, record, &Control::default(), &mut |_| {
            states.push(engine.is_busy());
        });
        assert!(result.is_err());
        assert_eq!(states, [true]);
        assert!(!engine.is_busy());
    }

    #[test]
    fn a_task_that_only_reads_runs() {
        let (_folder, engine) = engine();
        let mut lines = 0;
        let entry = engine
            .run_task(TaskId::ListSnapshots, &Control::default(), &mut |_| {
                lines += 1;
            })
            .unwrap();
        assert!(lines > 0);
        assert_eq!(
            entry.action,
            Action::Task {
                id: TaskId::ListSnapshots
            }
        );
    }

    #[test]
    fn a_canceled_task_does_not_start() {
        let (_folder, engine) = engine();
        let control = Control::default();
        control.cancel();
        // This task would show the password window.
        let result = engine.run_task(TaskId::FlushDnsCache, &control, &mut |_| {});
        assert!(matches!(result, Err(Error::Canceled)));
        assert!(engine.history.entries().unwrap().is_empty());
    }

    #[test]
    fn a_search_stays_in_the_selected_folders() {
        let (folder, engine) = engine();
        for name in ["Movies", "Music"] {
            fs::create_dir(engine.home.join(name)).unwrap();
            fs::write(engine.home.join(name).join("file"), [1; 100_000]).unwrap();
        }
        let query = FileQuery {
            min_size: 50_000,
            includes_apps: false,
        };
        let find =
            |folder: PathBuf| engine.find_large_files_in(&[folder], query, &Control::default());
        let report = find(engine.home.join("Movies")).unwrap().personal;
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0].path(), engine.home.join("Movies/file"));
        assert!(matches!(
            find(folder.path().to_owned()),
            Err(Error::OutsideFolder(_))
        ));
    }

    #[test]
    fn a_location_without_a_command_is_not_cleanable() {
        let (_folder, engine) = engine();
        let result = engine.clean(location("logs").unwrap(), &Control::default(), &mut |_| {});
        assert!(matches!(result, Err(Error::NotRemovable(_))));
    }
}
