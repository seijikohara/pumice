//! An invented Mac for the tests and the pictures.
//!
//! It answers like the engine, and remembers the changes in the memory. Nothing
//! reaches the Mac of the developer.

use std::{
    env, io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime},
};

use pumice_core::{
    APP_FILES, Action, AgentStatus, Backup, Battery, CARGO_TARGETS, Control, DAMAGED_PREFERENCES,
    DiskSpace, Entry, Error, FileVault, LARGE_FILES, Location, MemoryPressure, Outcome, Overview,
    Owner, Place, Power, Readings, SETTINGS, SettingId, Signer, StartupItem, StartupKind,
    StartupProblem, StartupState, TaskId, TrashedItem, Trigger, Updates, Value,
};
use pumice_macos::{
    AppProblem, AppReport, DamagedPreferences, FileQuery, FileSearch, Item, LocationReport,
    LocationState, Machine, SettingState, StartupReport, TrashReport, Usage,
};

use crate::{format, mac::Mac};

const MB: u64 = 1_000_000;
const HOUR: u64 = 60 * 60;
const DAY: u64 = 24 * HOUR;

/// The items of a location: the name, the size in MB, the number of files, and
/// the days since the last use.
type Items = &'static [(&'static str, u64, u64, u64)];

/// The large files of apps and tools in the home folder.
const APP_ITEMS: Items = &[
    (
        "Library/Containers/com.example.harbor/Data/Library/Harbor.sqlite",
        2_860,
        1,
        0,
    ),
    (".vagrant.d/boxes/disk.vmdk", 1_730, 1, 204),
];
const APP_OWNERS: [(&str, &str); 2] = [("Harbor.sqlite", "Harbor"), ("disk.vmdk", ".vagrant.d")];

/// The locations that this Mac has.
const FOLDERS: &[(&str, Items)] = &[
    (
        "xcode-derived-data",
        &[
            ("Lantern-hbqzkcwyodtn", 9_420, 48_210, 1),
            ("Harbor-aeyfkxtspmcl", 5_130, 31_904, 12),
            ("ModuleCache.noindex", 2_310, 4_120, 1),
            ("Sketchbook-dvnwqmrgpl", 1_840, 12_633, 96),
        ],
    ),
    (
        "xcode-ios-device-support",
        &[
            ("iPhone16,1 26.6 (23G71)", 4_910, 2_204, 3),
            ("iPhone16,1 26.2 (23C55)", 4_760, 2_198, 148),
            ("iPad14,3 18.5 (22F76)", 4_410, 2_120, 231),
        ],
    ),
    ("xcode-archives", &[("2026-03-14", 1_120, 320, 292)]),
    ("simulators", &[("Devices", 8_640, 96_020, 2)]),
    ("cargo-registry-cache", &[("cache", 1_240, 2_310, 0)]),
    ("cargo-registry-sources", &[("src", 6_380, 184_020, 0)]),
    ("cargo-git-checkouts", &[("checkouts", 720, 9_120, 41)]),
    ("npm", &[("_cacache", 3_270, 71_300, 4)]),
    ("pnpm-store", &[("store", 4_150, 210_400, 6)]),
    ("gradle-caches", &[("caches", 5_910, 38_020, 63)]),
    ("go-build", &[("go-build", 2_080, 15_010, 9)]),
    (
        "homebrew",
        &[
            ("4c1f90d2--llvm--21.1.8.bottle.tar.gz", 1_890, 1, 24),
            ("b7e3a516--openjdk--25.0.1.bottle.tar.gz", 1_120, 1, 5),
            ("09ad66f8--postgresql@17--17.7.bottle.tar.gz", 450, 1, 61),
        ],
    ),
    (
        "playwright",
        &[
            ("chromium-1194", 640, 310, 20),
            ("webkit-2215", 410, 1_120, 20),
        ],
    ),
    (
        "logs",
        &[
            ("JetBrains", 310, 210, 2),
            ("Homebrew", 24, 96, 5),
            ("sync.log", 11, 1, 0),
        ],
    ),
    (
        "crash-reports",
        &[("Lantern-2026-12-20-101502.ips", 2, 1, 11)],
    ),
    (
        "device-backups",
        &[("00008130-001A2B3C4D5E6F70", 28_400, 51_200, 74)],
    ),
    (
        "installers",
        &[
            ("Xcode_26.6.xip", 3_020, 1, 118),
            ("Figures.dmg", 214, 1, 203),
        ],
    ),
    ("trash", &[(".Trash", 1_930, 1_204, 1)]),
];

/// A Mac that keeps its state in the memory.
#[derive(Default)]
pub struct InventedMac {
    state: Mutex<State>,
}

struct State {
    readings: Readings,
    /// The value of each setting, and the value before the first change.
    settings: Vec<SettingState>,
    startup: Vec<StartupItem>,
    history: Overview,
    trashed: Vec<PathBuf>,
    /// The names of the functions that changed something.
    calls: Vec<String>,
    /// The reason why each operation fails.
    failure: Option<&'static str>,
    /// Whether the history refuses the result of each operation.
    is_history_closed: bool,
    /// Whether a search for large files ends at a limit.
    is_search_short: bool,
    closed_folders: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            readings: readings(),
            settings: settings(),
            startup: startup_items(),
            history: Overview {
                entries: history(),
                ..Overview::default()
            },
            trashed: Vec::new(),
            calls: Vec::new(),
            failure: None,
            is_history_closed: false,
            is_search_short: false,
            closed_folders: 0,
        }
    }
}

impl InventedMac {
    /// Lets the Mac hide the values that need a permission or a tool.
    pub fn hide_values(&self) {
        let readings = &mut self.state().readings;
        readings.backup = None;
        readings.power = None;
        readings.disk_space = readings.disk_space.map(|space| DiskSpace {
            free: space.total / 2,
            ..space
        });
    }

    /// Creates a Mac without problems, changes, and startup items.
    pub fn new_installation() -> Self {
        let mac = Self::default();
        {
            let mut state = mac.state();
            state.history.entries.clear();
            state.startup.clear();
            for setting in &mut state.settings {
                setting.value = None;
                setting.is_changed = false;
                setting.original = None;
            }
            if let Some(space) = &mut state.readings.disk_space {
                space.free = 212_000 * MB;
            }
            state.readings.backup = Some(Backup::Last(ago(HOUR)));
        }
        mac
    }

    /// Lets all later operations fail.
    pub fn fail(&self, reason: &'static str) {
        self.state().failure = Some(reason);
    }

    /// Lets the history refuse the result of all later operations.
    pub fn close_history(&self) {
        self.state().is_history_closed = true;
    }

    /// Lets all later searches for large files end at a limit.
    pub fn shorten_searches(&self) {
        self.state().is_search_short = true;
    }

    /// Lets all later searches for large files find folders that they cannot read.
    pub fn close_folders(&self) {
        self.state().closed_folders = 3;
    }

    /// Adds a task whose end no run of the app saw.
    pub fn interrupt_task(&self) {
        let id = TaskId::RebuildSpotlightIndex;
        let entries = &mut self.state().history.entries;
        let last = entries.iter().map(|entry| entry.id).max();
        let interrupted = Entry {
            id: last.unwrap_or_default() + 1,
            outcome: Outcome::Unknown,
            ..entry(
                60,
                id.task().title,
                id.task().shown_commands(),
                Action::Task { id },
            )
        };
        entries.insert(0, interrupted);
    }

    /// Adds a damaged file, and an entry of a later version of the app.
    pub fn damage_history(&self) {
        let mut state = self.state();
        state.history.unreadable = 1;
        let folder = home().join("Library/Application Support/Pumice");
        state.history.damaged_files = vec![folder.join("history-damaged-1798714800.json")];
    }

    /// Returns the operations that changed something, in their order.
    pub fn calls(&self) -> Vec<String> {
        self.state().calls.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("no test panics with the lock")
    }

    /// Records an operation in the history.
    fn record(&self, call: String, entry: Entry) -> Result<Entry, Error> {
        let mut state = self.state();
        state.calls.push(call);
        if let Some(reason) = state.failure {
            return Err(Error::Command {
                command: entry.commands.join("\n"),
                message: reason.to_owned(),
            });
        }
        let entries = &mut state.history.entries;
        let id = entries.iter().map(|entry| entry.id).max();
        let entry = Entry {
            id: id.unwrap_or_default() + 1,
            ..entry
        };
        entries.insert(0, entry.clone());
        if state.is_history_closed {
            return Err(Error::NotRecorded(Box::new(Error::at("history.json")(
                io::ErrorKind::StorageFull.into(),
            ))));
        }
        Ok(entry)
    }

    fn write(&self, call: &str, id: SettingId, value: Option<Value>) -> Result<Entry, Error> {
        let before = {
            let state = self.state();
            let setting = state.settings.iter().find(|state| state.setting.id == id);
            setting.and_then(|state| state.value.clone())
        };
        let setting = id.setting();
        let action = Action::Setting {
            id,
            before: before.clone(),
            after: value.clone(),
        };
        let arguments = setting.write_arguments(value.as_ref());
        let command = pumice_core::display_command("/usr/bin/defaults", &arguments);
        let entry = entry(0, setting.title, vec![command], action);
        let entry = self.record(format!("{call} {}", setting.key), entry)?;
        let mut state = self.state();
        for state in &mut state.settings {
            if state.setting.id == id {
                if !state.is_changed {
                    state.original = before.clone();
                }
                state.is_changed = state.original != value;
                state.value = value.clone();
            }
        }
        Ok(entry)
    }
}

impl Mac for InventedMac {
    fn health(&self) -> Readings {
        self.state().readings.clone()
    }

    fn machine(&self) -> Machine {
        Machine {
            model: Some("MacBook Pro".to_owned()),
            chip: Some("Apple M4 Pro".to_owned()),
            system: Some("26.7".to_owned()),
        }
    }

    fn run_task(
        &self,
        id: TaskId,
        _: &Control,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<Entry, Error> {
        let output = match id {
            TaskId::ShowSpotlightStatus => {
                "/:\n\tIndexing enabled. \n/System/Volumes/Data:\n\tIndexing enabled. "
            }
            TaskId::ListSnapshots => {
                "Snapshots for disk /:\ncom.apple.TimeMachine.2026-12-31-091502.local\ncom.apple.TimeMachine.2026-12-31-101511.local"
            }
            _ => "",
        };
        output.lines().for_each(on_line);
        let task = id.task();
        let commands = task.shown_commands();
        let mut entry = entry(0, task.title, commands, Action::Task { id });
        output.clone_into(&mut entry.output);
        self.record(format!("run {}", task.title), entry)
    }

    fn check_app(&self, app: &Path) -> Result<AppReport, Error> {
        Ok(AppReport {
            path: app.to_owned(),
            name: "Harbor".to_owned(),
            version: Some("2.4.1".to_owned()),
            signer: developer("Harbor Labs GmbH"),
            is_download: true,
            problems: vec![AppProblem::BrokenSignature(
                "a sealed resource is missing or invalid".to_owned(),
            )],
        })
    }

    fn damaged_preferences(&self, _: &Control) -> Result<Vec<DamagedPreferences>, Error> {
        let file = home().join("Library/Preferences/com.example.sketchbook.plist");
        if self.state().trashed.contains(&file) {
            return Ok(Vec::new());
        }
        let usage = Usage {
            size: 4096,
            freed: 4096,
            files: 1,
            ..Usage::default()
        };
        Ok(vec![DamagedPreferences {
            item: Item::invented(&DAMAGED_PREFERENCES, file, usage),
            reason: "Unexpected character { at line 1".to_owned(),
        }])
    }

    fn scan(
        &self,
        locations: &[&'static Location],
        control: &Control,
        on_report: &mut dyn FnMut(LocationReport),
    ) -> Result<(), Error> {
        for location in locations {
            if control.is_canceled() {
                return Err(Error::Canceled);
            }
            let folder = FOLDERS.iter().find(|(id, _)| *id == location.id);
            let state = if folder.is_some() {
                LocationState::Complete
            } else if location.id == "docker" {
                LocationState::Denied
            } else {
                LocationState::Missing
            };
            let items = folder.map_or(&[][..], |(_, items)| items);
            let parent = home().join(location.path);
            on_report(self.report(location, state, &parent, items));
        }
        Ok(())
    }

    fn find_cargo_targets(&self, _: &[PathBuf], _: &Control) -> Result<LocationReport, Error> {
        let items: Items = &[
            ("lantern/target", 7_810, 21_400, 2),
            ("harbor-sync/target", 3_260, 9_880, 57),
        ];
        let parent = home().join("Projects");
        Ok(self.report(&CARGO_TARGETS, LocationState::Complete, &parent, items))
    }

    fn find_large_files(
        &self,
        folders: &[PathBuf],
        query: FileQuery,
        _: &Control,
    ) -> Result<FileSearch, Error> {
        let library = home().join("Library");
        let refused = folders.iter().find(|folder| folder.starts_with(&library));
        if let Some(path) = refused.filter(|_| !query.includes_apps) {
            return Err(Error::NotSearchable {
                path: path.clone(),
                reason: "Apps keep their data in your Library folder".to_owned(),
            });
        }
        let items: Items = &[
            ("Movies/Coast walk.mov", 6_240, 1, 160),
            ("Documents/Scans 2024.zip", 1_410, 1, 420),
        ];
        let search = |location, items| {
            let mut report = self.report(location, LocationState::Complete, &home(), items);
            report
                .items
                .retain(|item| item.usage().size >= query.min_size);
            report.usage.size = report.items.iter().map(|item| item.usage().size).sum();
            report
        };
        let apps = query.includes_apps.then(|| {
            let mut report = search(&APP_FILES, APP_ITEMS);
            for item in &mut report.items {
                let name = format::name(item.path());
                let owner = APP_OWNERS.iter().find(|(file, _)| *file == name);
                *item = item
                    .clone()
                    .with_owner(owner.map_or("", |(_, owner)| owner));
            }
            report
        });
        let personal = search(&LARGE_FILES, items);
        let state = self.state();
        Ok(FileSearch {
            personal,
            apps,
            is_complete: !state.is_search_short,
            unreadable: state.closed_folders,
        })
    }

    fn trash(&self, items: &[Item]) -> Result<TrashReport, Error> {
        let names: Vec<String> = items.iter().map(|item| format::name(item.path())).collect();
        let action = Action::Trash {
            items: items
                .iter()
                .map(|item| trashed_item(item.path().to_owned(), item.usage().size))
                .collect(),
        };
        let title = match &names[..] {
            [name] => format!("Move {name} to the Trash"),
            _ => format!("Move {} items to the Trash", names.len()),
        };
        let call = format!("trash {}", names.join(", "));
        self.record(call, entry(0, &title, Vec::new(), action))?;
        let paths = items.iter().map(|item| item.path().to_owned());
        self.state().trashed.extend(paths);
        Ok(TrashReport {
            moved: items.to_vec(),
            failures: Vec::new(),
        })
    }

    fn clean(
        &self,
        location: &'static Location,
        _: &Control,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<Entry, Error> {
        on_line("Removed 4120 files");
        let action = Action::Clean {
            location: location.id.to_owned(),
        };
        let title = format!("Clean {}", location.title);
        self.record(
            format!("clean {}", location.id),
            entry(0, &title, Vec::new(), action),
        )
    }

    fn play_trash_sound(&self) {
        self.state().calls.push("sound".to_owned());
    }

    fn read_settings(&self) -> Result<Vec<SettingState>, Error> {
        Ok(self.state().settings.clone())
    }

    fn change_setting(&self, id: SettingId, value: Option<Value>) -> Result<Entry, Error> {
        self.write("change", id, value)
    }

    fn restore_setting(&self, id: SettingId) -> Result<Entry, Error> {
        let original = {
            let state = self.state();
            let setting = state.settings.iter().find(|state| state.setting.id == id);
            setting.and_then(|state| state.original.clone())
        };
        self.write("restore", id, original)
    }

    fn restore_all_settings(&self) -> Result<Vec<Entry>, Error> {
        let changed: Vec<SettingId> = self
            .state()
            .settings
            .iter()
            .filter(|state| state.is_changed)
            .map(|state| state.setting.id)
            .collect();
        changed
            .into_iter()
            .map(|id| self.restore_setting(id))
            .collect()
    }

    fn startup_items(&self) -> Result<StartupReport, Error> {
        Ok(StartupReport {
            items: self.state().startup.clone(),
            has_login_items: true,
        })
    }

    fn agent_commands(&self, item: &StartupItem, is_on: bool) -> Result<Vec<String>, Error> {
        let label = item.label.clone().unwrap_or_default();
        let is_loaded = item.status().is_some_and(|status| status.is_loaded);
        let mut commands = Vec::new();
        if item.is_enabled != is_on {
            let verb = if is_on { "enable" } else { "disable" };
            commands.push(format!("/bin/launchctl {verb} gui/501/{label}"));
        }
        if is_loaded != is_on {
            commands.push(if is_on {
                format!("/bin/launchctl bootstrap gui/501 ~/Library/LaunchAgents/{label}.plist")
            } else {
                format!("/bin/launchctl bootout gui/501/{label}")
            });
        }
        Ok(commands)
    }

    fn set_agent(&self, item: &StartupItem, is_on: bool) -> Result<Entry, Error> {
        let label = item.label.clone().unwrap_or_default();
        let verb = if is_on { "Start" } else { "Stop" };
        let action = Action::Agent {
            label: label.clone(),
            file: item.file.clone().unwrap_or_default(),
            before: item.status().ok_or(Error::NothingToUndo)?,
            is_on,
        };
        let commands = self.agent_commands(item, is_on)?;
        let entry = entry(0, &format!("{verb} {label}"), commands, action);
        let entry = self.record(format!("{verb} {label}"), entry)?;
        for other in &mut self.state().startup {
            if other.label.as_ref() == Some(&label) {
                set_status(
                    other,
                    AgentStatus {
                        is_enabled: is_on,
                        is_loaded: is_on,
                    },
                );
            }
        }
        Ok(entry)
    }

    fn history(&self) -> Result<Overview, Error> {
        Ok(self.state().history.clone())
    }

    fn undo(&self, id: u64, item: Option<usize>) -> Result<(), Error> {
        let action = {
            let mut state = self.state();
            state.calls.push(match item {
                Some(item) => format!("undo {id}, item {item}"),
                None => format!("undo {id}"),
            });
            let mut entries = state.history.entries.iter_mut();
            let entry = entries
                .find(|entry| entry.id == id && entry.can_undo())
                .ok_or(Error::NothingToUndo)?;
            let action = entry.action.clone();
            if let Action::Trash { items } = &mut entry.action {
                for (index, other) in items.iter_mut().enumerate() {
                    if item.is_none_or(|item| item == index) {
                        other.place = Place::Original;
                    }
                }
                if !entry.action.can_undo() {
                    entry.outcome = Outcome::Undone;
                }
            } else {
                entry.outcome = Outcome::Undone;
            }
            action
        };
        let mut state = self.state();
        match action {
            Action::Setting { id, before, .. } => {
                for setting in &mut state.settings {
                    if setting.setting.id == id {
                        setting.is_changed = setting.original != before;
                        setting.value.clone_from(&before);
                    }
                }
            }
            Action::Agent { label, before, .. } => {
                for item in &mut state.startup {
                    if item.label.as_ref() == Some(&label) {
                        set_status(item, before);
                    }
                }
            }
            Action::Trash { items } => {
                let returned = |path: &PathBuf| {
                    items.iter().enumerate().any(|(index, other)| {
                        other.original == *path && item.is_none_or(|item| item == index)
                    })
                };
                state.trashed.retain(|path| !returned(path));
            }
            Action::Task { .. } | Action::Clean { .. } => {}
        }
        Ok(())
    }

    fn clear_history(&self) -> Result<(), Error> {
        let mut state = self.state();
        state.calls.push("clear".to_owned());
        state.history.entries.clear();
        Ok(())
    }
}

impl InventedMac {
    fn report(
        &self,
        location: &'static Location,
        state: LocationState,
        parent: &Path,
        items: Items,
    ) -> LocationReport {
        let trashed = &self.state().trashed;
        let items: Vec<Item> = items
            .iter()
            .map(|&(name, size, files, days)| {
                let is_shared = matches!(location.id, "pnpm-store" | "cargo-targets");
                let usage = Usage {
                    size: size * MB,
                    // Other files use the same blocks.
                    freed: if is_shared { size * MB / 5 } else { size * MB },
                    files,
                    last_used: Some(ago(days * DAY + HOUR)),
                    unreadable: 0,
                };
                let path = if format::name(parent) == name {
                    parent.to_owned()
                } else {
                    parent.join(name)
                };
                let is_in_cloud = path.starts_with(home().join("Documents"));
                Item::invented(location, path, usage).with_cloud(is_in_cloud)
            })
            .filter(|item| !trashed.iter().any(|path| path == item.path()))
            .collect();
        let sum = |value: fn(&Usage) -> u64| items.iter().map(|item| value(&item.usage())).sum();
        LocationReport {
            location,
            state,
            usage: Usage {
                size: sum(|usage| usage.size),
                freed: sum(|usage| usage.freed),
                files: sum(|usage| usage.files),
                last_used: items.iter().filter_map(|item| item.usage().last_used).max(),
                unreadable: 0,
            },
            items,
        }
    }
}

/// Changes the state of an agent.
fn set_status(item: &mut StartupItem, status: AgentStatus) {
    item.is_enabled = status.is_enabled;
    item.state = match (status.is_loaded, status.is_enabled) {
        (true, _) => StartupState::Waiting,
        (false, true) => StartupState::NotLoaded,
        (false, false) => StartupState::Disabled,
    };
}

/// Creates the record of an item in the Trash.
fn trashed_item(original: PathBuf, size: u64) -> TrashedItem {
    TrashedItem {
        place: Place::Trash {
            path: home().join(".Trash").join(format::name(&original)),
        },
        original,
        file_id: 0,
        size,
    }
}

fn home() -> PathBuf {
    env::home_dir().unwrap_or_else(|| PathBuf::from("/Users/mina"))
}

fn ago(seconds: u64) -> SystemTime {
    SystemTime::now() - Duration::from_secs(seconds)
}

fn developer(name: &str) -> Signer {
    Signer::Developer {
        name: name.to_owned(),
        team: Some("A1B2C3D4E5".to_owned()),
    }
}

fn readings() -> Readings {
    Readings {
        disk_space: Some(DiskSpace {
            total: 994_660 * MB,
            free: 14_200 * MB,
            purgeable: 4_100 * MB,
        }),
        disk_status: Some("Verified".to_owned()),
        power: Some(Power::Battery(Battery {
            cycles: 212,
            capacity_percent: Some(91),
            condition: "Good".to_owned(),
        })),
        backup: Some(Backup::Last(ago(12 * DAY))),
        started_at: Some(ago(4 * DAY + 3 * HOUR)),
        memory_pressure: Some(MemoryPressure::Normal),
        swap_used: Some(1_270 * MB),
        memory: Some(25_769 * MB),
        updates: Some(Updates {
            offered: Vec::new(),
            checked_at: Some(ago(9 * HOUR)),
        }),
        file_vault: Some(FileVault::On),
    }
}

/// Some values are the ones of Pumice, and one is older than Pumice.
fn settings() -> Vec<SettingState> {
    SETTINGS
        .iter()
        .map(|setting| {
            let (value, is_changed) = match setting.id {
                SettingId::ShowHiddenFiles => (Some(Value::Boolean(true)), true),
                SettingId::DockDelay => (Some(Value::Real(0.)), true),
                SettingId::ScreenshotFormat => (Some(Value::Text("jpg".to_owned())), true),
                SettingId::KeyRepeat => (Some(Value::Integer(1)), false),
                _ => (None, false),
            };
            SettingState {
                setting,
                value,
                is_changed,
                original: None,
                is_managed: setting.id == SettingId::SaveToICloud,
            }
        })
        .collect()
}

fn startup_items() -> Vec<StartupItem> {
    let agents = home().join("Library/LaunchAgents");
    let item = |kind, owner, title: &str, label: &str, program: &str| StartupItem {
        kind,
        owner,
        title: title.to_owned(),
        label: Some(label.to_owned()),
        file: match (kind, owner) {
            (StartupKind::LoginItem, _) => None,
            (StartupKind::Agent, Owner::User) => Some(agents.join(format!("{label}.plist"))),
            (StartupKind::Agent, Owner::AllUsers) => {
                Some(format!("/Library/LaunchAgents/{label}.plist").into())
            }
            (StartupKind::Daemon, _) => {
                Some(format!("/Library/LaunchDaemons/{label}.plist").into())
            }
        },
        program: Some(program.into()),
        arguments: Vec::new(),
        signer: developer("Harbor Labs GmbH"),
        triggers: vec![Trigger::Start],
        state: StartupState::Waiting,
        is_enabled: true,
        problem: None,
    };
    let missing = "/Applications/Sketchbook.app/Contents/MacOS/SketchbookHelper";
    vec![
        StartupItem {
            signer: Signer::Unknown,
            state: StartupState::NotLoaded,
            problem: Some(StartupProblem::MissingProgram(missing.into())),
            arguments: vec!["--check-updates".to_owned()],
            triggers: vec![Trigger::Interval(Duration::from_secs(6 * HOUR))],
            ..item(
                StartupKind::Agent,
                Owner::User,
                "SketchbookHelper",
                "com.example.sketchbook.helper",
                missing,
            )
        },
        StartupItem {
            label: None,
            state: StartupState::Waiting,
            ..item(
                StartupKind::LoginItem,
                Owner::User,
                "Harbor",
                "",
                "/Applications/Harbor.app",
            )
        },
        StartupItem {
            label: None,
            signer: developer("Lantern Studio"),
            state: StartupState::Disabled,
            is_enabled: false,
            ..item(
                StartupKind::LoginItem,
                Owner::User,
                "Lantern",
                "",
                "/Applications/Lantern.app",
            )
        },
        StartupItem {
            signer: Signer::AdHoc,
            triggers: vec![Trigger::Start, Trigger::Always],
            state: StartupState::Running { pid: 812 },
            arguments: vec![
                "--data-dir=/opt/homebrew/var/postgresql@17".to_owned(),
                "--port=5432".to_owned(),
            ],
            ..item(
                StartupKind::Agent,
                Owner::User,
                "postgres",
                "homebrew.mxcl.postgresql@17",
                "/opt/homebrew/opt/postgresql@17/bin/postgres",
            )
        },
        StartupItem {
            signer: Signer::Unsigned,
            triggers: vec![Trigger::Calendar],
            arguments: vec![home().join("bin/notes-backup").display().to_string()],
            ..item(
                StartupKind::Agent,
                Owner::User,
                "notes-backup",
                "com.example.mina.notes-backup",
                "/bin/zsh",
            )
        },
        item(
            StartupKind::Agent,
            Owner::AllUsers,
            "Harbor Updater",
            "com.example.harbor.updater",
            "/Library/Application Support/Harbor/Updater.app/Contents/MacOS/Updater",
        ),
        StartupItem {
            triggers: vec![Trigger::Demand],
            state: StartupState::Running { pid: 344 },
            ..item(
                StartupKind::Daemon,
                Owner::AllUsers,
                "Harbor Network Helper",
                "com.example.harbor.network",
                "/Library/PrivilegedHelperTools/com.example.harbor.network",
            )
        },
    ]
}

fn entry(age: u64, title: &str, commands: Vec<String>, action: Action) -> Entry {
    Entry {
        id: 0,
        performed_at: format::seconds(ago(age)),
        title: title.to_owned(),
        commands,
        action,
        output: String::new(),
        outcome: Outcome::Done,
    }
}

fn history() -> Vec<Entry> {
    let format = SettingId::ScreenshotFormat;
    let jpeg = Value::Text("jpg".to_owned());
    let derived_data = home().join("Library/Developer/Xcode/DerivedData");
    let entries = vec![
        entry(
            20 * 60,
            format.setting().title,
            vec!["/usr/bin/defaults write com.apple.screencapture type -string jpg".to_owned()],
            Action::Setting {
                id: format,
                before: None,
                after: Some(jpeg),
            },
        ),
        Entry {
            output: "Snapshots for disk /:\ncom.apple.TimeMachine.2026-12-31-091502.local"
                .to_owned(),
            ..entry(
                3 * HOUR,
                "Show the local snapshots",
                vec!["/usr/bin/tmutil listlocalsnapshots /".to_owned()],
                Action::Task {
                    id: TaskId::ListSnapshots,
                },
            )
        },
        entry(
            DAY + 2 * HOUR,
            "Move 3 items to the Trash",
            Vec::new(),
            Action::Trash {
                items: vec![
                    trashed_item(derived_data.join("Atlas-cxqpvlmtwz"), 6_120 * MB),
                    trashed_item(home().join("Movies/Rehearsal.mov"), 3_480 * MB),
                    TrashedItem {
                        place: Place::Original,
                        ..trashed_item(home().join("Downloads/Harbor 4.2.dmg"), 310 * MB)
                    },
                ],
            },
        ),
        Entry {
            outcome: Outcome::Failed {
                reason: "`go clean -cache` failed. The directory is not empty.".to_owned(),
            },
            output: "go: unlinkat ~/Library/Caches/go-build/4f: directory not empty".to_owned(),
            ..entry(
                2 * DAY,
                "Clean Go build cache",
                vec!["go clean -cache".to_owned()],
                Action::Clean {
                    location: "go-build".to_owned(),
                },
            )
        },
        Entry {
            outcome: Outcome::Undone,
            ..entry(
                5 * DAY,
                "Stop com.example.mina.notes-backup",
                vec![
                    "/bin/launchctl disable gui/501/com.example.mina.notes-backup".to_owned(),
                    "/bin/launchctl bootout gui/501/com.example.mina.notes-backup".to_owned(),
                ],
                Action::Agent {
                    label: "com.example.mina.notes-backup".to_owned(),
                    file: home().join("Library/LaunchAgents/com.example.mina.notes-backup.plist"),
                    before: AgentStatus {
                        is_enabled: true,
                        is_loaded: true,
                    },
                    is_on: false,
                },
            )
        },
    ];
    let count = entries.len() as u64;
    entries
        .into_iter()
        .zip(0..)
        .map(|(entry, index)| Entry {
            id: count - index,
            ..entry
        })
        .collect()
}
