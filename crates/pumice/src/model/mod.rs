//! The state of the Mac that all pages share, and the operations that change it.
//!
//! All functions of the Mac run in the background. The pages observe the model.

mod disk;

pub use disk::{Disk, DiskActivity, Moved, Share, Total};

use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::SystemTime,
};

use futures_channel::mpsc;
use gpui_kit::{AppContext as _, Context, EventEmitter, SharedString};
use pumice_core::{
    Action, CARGO_TARGETS, Check, Control, Entry, Error, LARGE_FILES, LOCATIONS, Location,
    Overview, Reload, SettingId, StartupItem, TaskId, Value,
};
use pumice_macos::{
    AppReport, DamagedPreferences, FileQuery, Item, LocationReport, Machine, SettingState,
    StartupReport,
};

use crate::{format, mac::Mac, settings::Settings};

/// The number of lines that a page shows. The history contains more.
const LINE_LIMIT: usize = 400;

/// A page of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Page {
    #[default]
    Health,
    Symptoms,
    DiskSpace,
    HiddenSettings,
    StartupItems,
    History,
}

/// A place in the window that a link or a command shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    Page(Page),
    /// A symptom with its remedies.
    Symptom(&'static str),
    Task(TaskId),
    Setting(SettingId),
}

/// Something that the window must show.
pub enum ModelEvent {
    Show(Destination),
    /// An operation failed whose page has no place for the reason.
    Failed {
        title: SharedString,
        reason: SharedString,
        /// Whether Full Disk Access solves the problem.
        needs_access: bool,
    },
    /// An operation succeeded whose page does not show the result.
    Done(SharedString),
}

/// A value of the Mac that the app reads in the background.
pub struct Reading<T> {
    /// A page keeps the value while it changes its own state.
    value: Option<Rc<T>>,
    failure: Option<SharedString>,
    is_running: bool,
    /// The number of the last request. An older answer has no effect.
    number: u64,
}

impl<T> Default for Reading<T> {
    fn default() -> Self {
        Self {
            value: None,
            failure: None,
            is_running: false,
            number: 0,
        }
    }
}

impl<T> Reading<T> {
    /// Returns the last value, also during a new request.
    pub fn value(&self) -> Option<&Rc<T>> {
        self.value.as_ref()
    }

    pub fn failure(&self) -> Option<&SharedString> {
        self.failure.as_ref()
    }

    pub fn is_running(&self) -> bool {
        self.is_running
    }
}

/// The health of the Mac.
pub struct Health {
    /// The most urgent check is the first.
    pub checks: Vec<Check>,
    pub started_at: Option<SystemTime>,
    /// The time of the checks in seconds since 1970.
    pub read_at: i64,
}

impl Health {
    /// Returns the checks that need a step of the user.
    pub fn urgent(&self) -> usize {
        self.checks
            .iter()
            .filter(|check| check.level.is_urgent())
            .count()
    }
}

/// A command that shows its output while it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    Task(TaskId),
    /// The command of a location with this name.
    Clean(&'static str),
}

/// The last run of a [`Job`].
pub struct Run {
    control: Control,
    pub lines: VecDeque<SharedString>,
    pub state: RunState,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunState {
    Running,
    /// The user stopped the command, but it still runs.
    Stopping,
    Done,
    Canceled,
    Failed(SharedString),
}

impl Run {
    pub fn is_running(&self) -> bool {
        matches!(self.state, RunState::Running | RunState::Stopping)
    }
}

pub struct Model {
    mac: Arc<dyn Mac>,
    health: Reading<Health>,
    machine: Reading<Machine>,
    settings: Reading<Vec<SettingState>>,
    startup: Reading<StartupReport>,
    history: Reading<Overview>,
    app_check: Reading<AppReport>,
    damaged_preferences: Reading<Vec<DamagedPreferences>>,
    disk: Disk,
    runs: HashMap<Job, Run>,
    /// The changed settings that need a step before their effect is visible.
    reloads: BTreeSet<SettingId>,
    /// The settings and the startup items that change now.
    changing: HashSet<SharedString>,
    /// The number of running operations that change the Mac.
    operations: usize,
}

impl EventEmitter<ModelEvent> for Model {}

impl Model {
    /// Reads everything that the sidebar and the first page show. The disk space
    /// waits for a command of the user.
    pub fn new(mac: Arc<dyn Mac>, cx: &mut Context<Self>) -> Self {
        let mut model = Self {
            mac,
            health: Reading::default(),
            machine: Reading::default(),
            settings: Reading::default(),
            startup: Reading::default(),
            history: Reading::default(),
            app_check: Reading::default(),
            damaged_preferences: Reading::default(),
            disk: Disk::default(),
            runs: HashMap::new(),
            reloads: BTreeSet::new(),
            changing: HashSet::new(),
            operations: 0,
        };
        model.read_health(cx);
        model.read(|model| &mut model.machine, |mac| Ok(mac.machine()), cx);
        model.read_settings(cx);
        model.read_startup_items(cx);
        model.read_history(cx);
        model
    }

    pub fn health(&self) -> &Reading<Health> {
        &self.health
    }

    pub fn machine(&self) -> Option<&Rc<Machine>> {
        self.machine.value()
    }

    pub fn settings(&self) -> &Reading<Vec<SettingState>> {
        &self.settings
    }

    pub fn startup_items(&self) -> &Reading<StartupReport> {
        &self.startup
    }

    pub fn history(&self) -> &Reading<Overview> {
        &self.history
    }

    pub fn app_check(&self) -> &Reading<AppReport> {
        &self.app_check
    }

    pub fn damaged_preferences(&self) -> &Reading<Vec<DamagedPreferences>> {
        &self.damaged_preferences
    }

    pub fn disk(&self) -> &Disk {
        &self.disk
    }

    pub fn run(&self, job: Job) -> Option<&Run> {
        self.runs.get(&job)
    }

    /// Returns whether a maintenance task runs now.
    pub fn is_running_task(&self) -> bool {
        self.runs
            .iter()
            .any(|(job, run)| matches!(job, Job::Task(_)) && run.is_running())
    }

    /// Returns whether a change of the setting waits for its step.
    pub fn needs_reload(&self, id: SettingId) -> bool {
        self.reloads.contains(&id)
    }

    /// Returns whether an operation changes the setting or the startup item now.
    pub fn is_changing(&self, key: &str) -> bool {
        self.changing.contains(key)
    }

    /// Returns whether an operation changes the Mac now.
    pub fn is_busy(&self) -> bool {
        self.operations > 0
    }

    /// Returns the number of settings that Pumice changed.
    pub fn changed_settings(&self) -> usize {
        self.settings.value().map_or(0, |settings| {
            settings.iter().filter(|state| state.is_changed).count()
        })
    }

    /// Returns the number of startup items that cannot work.
    pub fn broken_startup_items(&self) -> usize {
        self.startup.value().map_or(0, |report| {
            let items = report.items.iter();
            items.filter(|item| item.problem.is_some()).count()
        })
    }

    pub fn show(&self, destination: Destination, cx: &mut Context<Self>) {
        cx.emit(ModelEvent::Show(destination));
    }

    /// Reads the content of a page again.
    pub fn refresh(&mut self, page: Page, cx: &mut Context<Self>) {
        match page {
            Page::Health => self.read_health(cx),
            // The symptoms are a part of the app.
            Page::Symptoms => {}
            Page::DiskSpace => self.measure_again(cx),
            Page::HiddenSettings => self.read_settings(cx),
            Page::StartupItems => self.read_startup_items(cx),
            Page::History => self.read_history(cx),
        }
    }

    fn read_health(&mut self, cx: &mut Context<Self>) {
        let read = |mac: &dyn Mac| {
            let readings = mac.health();
            let now = SystemTime::now();
            let mut checks = readings.checks(now);
            // The sort keeps the order of the checks with the same level.
            checks.sort_by_key(|check| std::cmp::Reverse(check.level));
            Ok(Health {
                checks,
                started_at: readings.started_at,
                read_at: format::seconds(now),
            })
        };
        self.read(|model| &mut model.health, read, cx);
    }

    fn read_settings(&mut self, cx: &mut Context<Self>) {
        self.read(|model| &mut model.settings, |mac| mac.read_settings(), cx);
    }

    fn read_startup_items(&mut self, cx: &mut Context<Self>) {
        self.read(|model| &mut model.startup, |mac| mac.startup_items(), cx);
    }

    fn read_history(&mut self, cx: &mut Context<Self>) {
        self.read(|model| &mut model.history, |mac| mac.history(), cx);
    }

    pub fn check_app(&mut self, app: PathBuf, cx: &mut Context<Self>) {
        self.app_check.value = None;
        let read = move |mac: &dyn Mac| mac.check_app(&app);
        self.read(|model| &mut model.app_check, read, cx);
    }

    pub fn find_damaged_preferences(&mut self, cx: &mut Context<Self>) {
        let read = |mac: &dyn Mac| mac.damaged_preferences(&Control::default());
        self.read(|model| &mut model.damaged_preferences, read, cx);
    }

    /// Reads a value in the background, and keeps the earlier one until then.
    fn read<T: Send + 'static>(
        &mut self,
        field: fn(&mut Self) -> &mut Reading<T>,
        read: impl FnOnce(&dyn Mac) -> Result<T, Error> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let reading = field(self);
        reading.number += 1;
        reading.is_running = true;
        let number = reading.number;
        cx.notify();
        self.spawn(
            read,
            move |model, result, _| {
                let reading = field(model);
                if reading.number != number {
                    return;
                }
                reading.is_running = false;
                match result {
                    Ok(value) => {
                        reading.value = Some(Rc::new(value));
                        reading.failure = None;
                    }
                    Err(error) => {
                        log::warn!("Cannot read a value: {error}");
                        reading.failure = Some(sentence(&error));
                    }
                }
            },
            cx,
        );
    }

    /// Calls the Mac in the background, and then `finish` with the result.
    fn spawn<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Mac) -> T + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.stream(
            move |mac, _: &mut dyn FnMut(())| work(mac),
            |_, ()| {},
            finish,
            cx,
        );
    }

    /// Calls the Mac in the background. `on_part` gets each part of the result as
    /// soon as it exists.
    fn stream<P: Send + 'static, T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Mac, &mut dyn FnMut(P)) -> T + Send + 'static,
        on_part: impl Fn(&mut Self, P) + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let mac = self.mac.clone();
        let (sender, mut parts) = mpsc::unbounded();
        let work = cx.background_spawn(async move {
            work(&*mac, &mut |part| {
                // The receiver is gone after the window closed.
                let _ = sender.unbounded_send(part);
            })
        });
        cx.spawn(async move |this, cx| {
            while let Ok(part) = parts.recv().await {
                let is_open = this.update(cx, |this, cx| {
                    on_part(this, part);
                    cx.notify();
                });
                if is_open.is_err() {
                    return;
                }
            }
            let result = work.await;
            // The window can be closed.
            let _ = this.update(cx, |this, cx| {
                finish(this, result, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs an operation that changes the Mac. The window waits for its end before
    /// it closes. The history contains the operation afterwards.
    fn change<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&dyn Mac) -> T + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.operations += 1;
        cx.notify();
        let finish = |this: &mut Self, result, cx: &mut Context<Self>| {
            this.end_operation(cx);
            finish(this, result, cx);
        };
        self.spawn(work, finish, cx);
    }

    fn end_operation(&mut self, cx: &mut Context<Self>) {
        self.operations -= 1;
        self.read_history(cx);
    }

    fn fail(&self, title: impl Into<SharedString>, error: &Error, cx: &mut Context<Self>) {
        cx.emit(ModelEvent::Failed {
            title: title.into(),
            reason: sentence(error),
            needs_access: needs_access(error),
        });
    }

    /// Returns the result of a change. A change without a record in the history is
    /// complete, so the user gets only a message about the record.
    fn completed<T>(&self, result: Result<T, Error>, cx: &mut Context<Self>) -> Result<(), Error> {
        match result {
            Ok(_) => Ok(()),
            Err(error @ Error::NotRecorded(_)) => {
                self.fail("The history is not complete", &error, cx);
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    /// Runs a task, or cleans a location with the command of its tool.
    pub fn start(&mut self, job: Job, cx: &mut Context<Self>) {
        if self.run(job).is_some_and(Run::is_running) {
            return;
        }
        let control = Control::default();
        let run = Run {
            control: control.clone(),
            lines: VecDeque::new(),
            state: RunState::Running,
        };
        self.runs.insert(job, run);
        self.operations += 1;
        cx.notify();
        self.stream(
            move |mac, on_line: &mut dyn FnMut(SharedString)| {
                let on_line = &mut |line: &str| on_line(line.to_owned().into());
                match job {
                    Job::Task(id) => mac.run_task(id, &control, on_line),
                    Job::Clean(id) => {
                        let location = LOCATIONS.iter().find(|location| location.id == id);
                        let location = location.ok_or_else(|| {
                            Error::NotRemovable("It is not in the catalog".into())
                        })?;
                        mac.clean(location, &control, on_line)
                    }
                }
            },
            move |this, line| {
                if let Some(run) = this.runs.get_mut(&job) {
                    run.lines.push_back(line);
                    if run.lines.len() > LINE_LIMIT {
                        run.lines.pop_front();
                    }
                }
            },
            move |this, result, cx| this.finish_run(job, result, cx),
            cx,
        );
    }

    fn finish_run(&mut self, job: Job, result: Result<Entry, Error>, cx: &mut Context<Self>) {
        self.end_operation(cx);
        let result = self.completed(result, cx);
        let is_done = result.is_ok();
        if let Some(run) = self.runs.get_mut(&job) {
            run.state = match result {
                Ok(()) => RunState::Done,
                Err(Error::Canceled) => RunState::Canceled,
                Err(error) => RunState::Failed(sentence(&error)),
            };
        }
        match job {
            Job::Task(id) if is_done => self
                .reloads
                .retain(|setting| setting.setting().reload != Reload::Task(id)),
            Job::Task(_) => {}
            // A failed command can also remove a part of the data.
            Job::Clean(id) => {
                if let Some(location) = LOCATIONS.iter().find(|location| location.id == id) {
                    self.measure(vec![location], cx);
                }
            }
        }
    }

    /// Stops a command as soon as possible.
    pub fn stop(&mut self, job: Job, cx: &mut Context<Self>) {
        if let Some(run) = self.runs.get_mut(&job)
            && run.state == RunState::Running
        {
            run.control.cancel();
            run.state = RunState::Stopping;
            cx.notify();
        }
    }

    /// Measures all locations that need no permission, and the given ones. A location
    /// that the app measured before stays in the result.
    pub fn measure_all(&mut self, protected: &[&'static Location], cx: &mut Context<Self>) {
        if self.disk.activity.is_some() {
            return;
        }
        let locations = LOCATIONS
            .iter()
            .filter(|location| {
                !location.is_protected()
                    || protected.contains(location)
                    || self.disk.report(location.id).is_some()
            })
            .collect();
        self.disk.clear();
        self.measure(locations, cx);
    }

    /// Measures the same locations as before.
    fn measure_again(&mut self, cx: &mut Context<Self>) {
        if self.disk.measured_at.is_some() {
            self.measure_all(&[], cx);
        }
    }

    /// Measures some locations, and keeps the reports of all others.
    pub fn measure(&mut self, locations: Vec<&'static Location>, cx: &mut Context<Self>) {
        if self.disk.activity.is_some() {
            return;
        }
        let control = Control::default();
        self.disk.failure = None;
        self.disk.activity = Some(DiskActivity::Measuring {
            waiting: locations.clone(),
            control: control.clone(),
        });
        cx.notify();
        self.stream(
            move |mac, on_report: &mut dyn FnMut(LocationReport)| {
                mac.scan(&locations, &control, on_report)
            },
            |this, report| this.disk.add(report),
            |this, result, _| {
                this.disk.measured_at = Some(format::now());
                this.finish_scan(result);
            },
            cx,
        );
    }

    fn finish_scan(&mut self, result: Result<(), Error>) {
        self.disk.activity = None;
        match result {
            // The page shows the locations that were complete before.
            Ok(()) | Err(Error::Canceled) => {}
            Err(error) => self.disk.failure = Some(sentence(&error)),
        }
    }

    /// Searches folders for the build folders of Cargo.
    pub fn find_cargo_targets(&mut self, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.search(
            &CARGO_TARGETS,
            move |mac, control| mac.find_cargo_targets(&folders, control),
            Disk::add,
            cx,
        );
    }

    /// Searches folders for large files. No folder means the home folder.
    pub fn find_large_files(
        &mut self,
        folders: Vec<PathBuf>,
        query: FileQuery,
        cx: &mut Context<Self>,
    ) {
        self.search(
            &LARGE_FILES,
            move |mac, control| mac.find_large_files(&folders, query, control),
            Disk::add_files,
            cx,
        );
    }

    fn search<T: Send + 'static>(
        &mut self,
        location: &'static Location,
        search: impl FnOnce(&dyn Mac, &Control) -> Result<T, Error> + Send + 'static,
        add: impl FnOnce(&mut Disk, T) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.disk.activity.is_some() {
            return;
        }
        let control = Control::default();
        self.disk.search_failure = None;
        self.disk.activity = Some(DiskActivity::Searching {
            location,
            control: control.clone(),
        });
        cx.notify();
        self.spawn(
            move |mac| search(mac, &control),
            move |this, result, _| {
                this.disk.activity = None;
                match result {
                    Ok(found) => add(&mut this.disk, found),
                    Err(Error::Canceled) => {}
                    Err(error) => {
                        this.disk.search_failure = Some((location, sentence(&error)));
                    }
                }
            },
            cx,
        );
    }

    /// Stops the measurement or the search.
    pub fn stop_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(
            DiskActivity::Measuring { control, .. } | DiskActivity::Searching { control, .. },
        ) = &self.disk.activity
        {
            control.cancel();
            cx.notify();
        }
    }

    pub fn select_items(&mut self, items: &[Item], is_selected: bool, cx: &mut Context<Self>) {
        self.disk.select(items, is_selected);
        cx.notify();
    }

    /// Moves the selected items to the Trash.
    pub fn trash_selection(&mut self, cx: &mut Context<Self>) {
        let items = self.disk.selection();
        if items.is_empty() || self.disk.activity.is_some() {
            return;
        }
        self.disk.activity = Some(DiskActivity::Moving { count: items.len() });
        self.trash(
            items,
            |this, moved, failures, _| {
                this.disk.activity = None;
                this.disk.remove(&moved);
                this.disk.moved = Some(Moved::new(&moved, failures));
            },
            cx,
        );
    }

    /// Hides the message about the last move to the Trash.
    pub fn forget_move(&mut self, cx: &mut Context<Self>) {
        self.disk.moved = None;
        cx.notify();
    }

    /// Moves a damaged preferences file to the Trash.
    pub fn trash_preferences(&mut self, item: Item, cx: &mut Context<Self>) {
        self.trash(
            vec![item],
            |this, moved, failures, cx| {
                if let Some(files) = &mut this.damaged_preferences.value {
                    Rc::make_mut(files).retain(|file| !moved.contains(&file.item));
                }
                for reason in failures {
                    cx.emit(ModelEvent::Failed {
                        title: "The file stays".into(),
                        reason,
                        needs_access: false,
                    });
                }
            },
            cx,
        );
    }

    fn trash(
        &mut self,
        items: Vec<Item>,
        finish: impl FnOnce(&mut Self, Vec<Item>, Vec<SharedString>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.change(
            move |mac| match mac.trash(&items) {
                Ok(report) => (report.moved, report.failures.iter().map(sentence).collect()),
                Err(error) => (Vec::new(), vec![sentence(&error)]),
            },
            |this, (moved, failures), cx| {
                if !moved.is_empty() && Settings::get(cx).plays_trash_sound {
                    this.mac.play_trash_sound();
                }
                finish(this, moved, failures, cx);
            },
            cx,
        );
    }

    /// Changes a hidden setting. `None` is the standard of macOS.
    pub fn change_setting(&mut self, id: SettingId, value: Option<Value>, cx: &mut Context<Self>) {
        self.write_setting(id, move |mac| mac.change_setting(id, value), cx);
    }

    /// Returns a hidden setting to the value before the first change of Pumice.
    pub fn restore_setting(&mut self, id: SettingId, cx: &mut Context<Self>) {
        self.write_setting(id, move |mac| mac.restore_setting(id), cx);
    }

    fn write_setting(
        &mut self,
        id: SettingId,
        write: impl FnOnce(&dyn Mac) -> Result<Entry, Error> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let key = SharedString::from(id.setting().key);
        if !self.changing.insert(key.clone()) {
            return;
        }
        self.change(
            write,
            move |this, result, cx| {
                this.changing.remove(&key);
                match this.completed(result, cx) {
                    Ok(()) => this.remember_reload(id),
                    Err(error) => {
                        this.fail(format!("{} did not change", id.setting().title), &error, cx);
                    }
                }
                this.read_settings(cx);
            },
            cx,
        );
    }

    fn remember_reload(&mut self, id: SettingId) {
        if id.setting().reload != Reload::Nothing {
            self.reloads.insert(id);
        }
    }

    /// Returns all hidden settings to the values before the first change.
    pub fn restore_all_settings(&mut self, cx: &mut Context<Self>) {
        // A failure does not stop the function, so all of them can change.
        let changed: Vec<SettingId> = self.settings.value().map_or_else(Vec::new, |settings| {
            let changed = settings.iter().filter(|state| state.is_changed);
            changed.map(|state| state.setting.id).collect()
        });
        self.change(
            |mac| mac.restore_all_settings(),
            move |this, result, cx| {
                for id in changed {
                    this.remember_reload(id);
                }
                match result {
                    Ok(entries) => cx.emit(ModelEvent::Done(
                        format!(
                            "{} returned to the earlier value",
                            format::count(entries.len(), "setting")
                        )
                        .into(),
                    )),
                    result => {
                        if let Err(error) = this.completed(result, cx) {
                            this.fail("A setting did not change", &error, cx);
                        }
                    }
                }
                this.read_settings(cx);
            },
            cx,
        );
    }

    /// Returns the commands that start or stop an agent, or the reason why Pumice
    /// cannot do it. The function reads one small file.
    ///
    /// # Errors
    ///
    /// Returns the reason why Pumice cannot change the item.
    pub fn agent_commands(
        &self,
        item: &StartupItem,
        is_on: bool,
    ) -> Result<Vec<String>, SharedString> {
        self.mac
            .agent_commands(item, is_on)
            .map_err(|error| sentence(&error))
    }

    /// Starts or stops an agent of the user.
    pub fn set_agent(&mut self, item: StartupItem, is_on: bool, cx: &mut Context<Self>) {
        let key = SharedString::from(item.label.clone().unwrap_or_default());
        if !self.changing.insert(key.clone()) {
            return;
        }
        let title = item.title.clone();
        self.change(
            move |mac| mac.set_agent(&item, is_on),
            move |this, result, cx| {
                this.changing.remove(&key);
                if let Err(error) = this.completed(result, cx) {
                    let verb = if is_on { "start" } else { "stop" };
                    this.fail(format!("{title} did not {verb}"), &error, cx);
                }
                this.read_startup_items(cx);
            },
            cx,
        );
    }

    /// Returns to the state before an entry of the history. For a move to the Trash,
    /// `item` selects one of its items.
    pub fn undo(&mut self, entry: &Entry, item: Option<usize>, cx: &mut Context<Self>) {
        let action = entry.action.clone();
        let id = entry.id;
        let title = match (&action, item) {
            (Action::Trash { items }, Some(index)) => format::name(&items[index].original),
            _ => entry.title.clone(),
        };
        self.change(
            move |mac| mac.undo(id, item),
            move |this, result, cx| {
                match this.completed(result, cx) {
                    Ok(()) => cx.emit(ModelEvent::Done(format!("Undone: {title}").into())),
                    Err(error) => this.fail(format!("Cannot undo: {title}"), &error, cx),
                }
                match action {
                    Action::Setting { id, .. } => {
                        this.remember_reload(id);
                        this.read_settings(cx);
                    }
                    Action::Agent { .. } => this.read_startup_items(cx),
                    Action::Trash { .. } | Action::Task { .. } | Action::Clean { .. } => {}
                }
            },
            cx,
        );
    }

    pub fn clear_history(&mut self, cx: &mut Context<Self>) {
        self.change(
            |mac| mac.clear_history(),
            |this, result, cx| {
                if let Err(error) = result {
                    this.fail("The history stays", &error, cx);
                }
            },
            cx,
        );
    }
}

/// Returns whether Full Disk Access solves the problem.
fn needs_access(error: &Error) -> bool {
    match error {
        Error::NoTrashAccess => true,
        Error::NotAllReturned { reason, .. } => needs_access(reason),
        _ => false,
    }
}

/// Returns the text of an error with a period at its end.
fn sentence(error: &Error) -> SharedString {
    let text = error.to_string();
    let text = text.trim_end();
    if text.ends_with(['.', '!', '?']) {
        text.to_owned().into()
    } else {
        format!("{text}.").into()
    }
}
