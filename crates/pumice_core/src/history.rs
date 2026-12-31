//! The record of everything that Pumice changed.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use tempfile::NamedTempFile;

use crate::{Error, SettingId, TaskId, Value};

/// The format of the file. A file with another format counts as damaged.
const VERSION: u32 = 1;
/// The number of entries in the file. Older entries disappear, except for the
/// ones that the user can still undo.
const MAX_ENTRIES: usize = 500;
/// The size of the output that an entry keeps, in bytes.
const MAX_OUTPUT: usize = 16 * 1024;
const FILE_NAME: &str = "history.json";
/// The start and the end of the name of a damaged file. A number is between them.
const DAMAGED_NAME: (&str, &str) = ("history-damaged-", ".json");

/// Something that Pumice did.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "kind")]
pub enum Action {
    /// A maintenance task.
    Task {
        /// The task.
        id: TaskId,
    },
    /// The change of a hidden setting.
    Setting {
        /// The setting.
        id: SettingId,
        /// The value before. `None` is the standard of macOS.
        before: Option<Value>,
        /// The value after.
        after: Option<Value>,
    },
    /// A move to the Trash.
    Trash {
        /// The items of one move.
        items: Vec<TrashedItem>,
    },
    /// A command that cleaned a location.
    Clean {
        /// The name of the location.
        location: String,
    },
    /// The start or the stop of a launch agent.
    Agent {
        /// The label.
        label: String,
        /// The file.
        file: PathBuf,
        /// The state before the change.
        before: AgentStatus,
        /// Whether the agent is on after the change.
        is_on: bool,
    },
}

impl Action {
    /// Returns whether Pumice can return to the state before.
    pub fn can_undo(&self) -> bool {
        match self {
            Self::Setting { .. } | Self::Agent { .. } => true,
            Self::Trash { items } => items.iter().any(TrashedItem::can_return),
            Self::Task { .. } | Self::Clean { .. } => false,
        }
    }
}

/// The state of a launch agent. Both values are independent of each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentStatus {
    /// Whether macOS loads the agent at the next login.
    pub is_enabled: bool,
    /// Whether macOS loaded the agent in this session.
    pub is_loaded: bool,
}

/// An item that Pumice moved to the Trash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashedItem {
    /// The path before the move.
    pub original: PathBuf,
    /// The number of the file or the folder on its disk. It stays the same after a
    /// move, and another item with the same name has another number.
    ///
    /// The number of the disk is not a part of the record, because it can change
    /// after a restart.
    pub file_id: u64,
    /// The size in bytes.
    pub size: u64,
    /// The place of the item.
    pub place: Place,
}

impl TrashedItem {
    /// Returns whether Pumice knows the way back.
    pub fn can_return(&self) -> bool {
        matches!(self.place, Place::Trash { .. })
    }
}

/// The place of an item after a move to the Trash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "name")]
pub enum Place {
    /// The move did not start, or the app ended during the move.
    Planned,
    /// The item is in the Trash.
    Trash {
        /// The path in the Trash.
        path: PathBuf,
    },
    /// The item is at its original path again.
    Original,
    /// Pumice lost the item, because the app ended during the move.
    Unknown,
}

/// How an operation ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "state")]
pub enum Outcome {
    /// The operation runs now.
    Running,
    /// The history contains no result. The app ended before the operation, or it could
    /// not write the result.
    Unknown,
    /// The operation succeeded.
    Done,
    /// The operation failed.
    Failed {
        /// The reason for the user.
        reason: String,
    },
    /// The user undid the operation.
    Undone,
}

/// An entry of the history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// The number. A newer entry has a larger number.
    pub id: u64,
    /// The time in seconds since 1970.
    pub performed_at: i64,
    /// The name for the user.
    pub title: String,
    /// The commands as the user would write them in a terminal.
    pub commands: Vec<String>,
    /// The action.
    pub action: Action,
    /// The output of the commands.
    pub output: String,
    /// The result.
    pub outcome: Outcome,
}

impl Entry {
    /// Returns the time of the action.
    pub fn time(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(u64::try_from(self.performed_at).unwrap_or(0))
    }

    /// Returns whether [`Action::can_undo`] applies to this entry now.
    ///
    /// The state before an operation is known, also if its result is not.
    pub fn can_undo(&self) -> bool {
        matches!(self.outcome, Outcome::Done | Outcome::Unknown) && self.action.can_undo()
    }

    /// Returns whether the end of the operation is not in the history yet.
    pub fn is_running(&self) -> bool {
        self.outcome == Outcome::Running
    }

    /// Returns the reason of a failure.
    pub fn failure(&self) -> Option<&str> {
        match &self.outcome {
            Outcome::Failed { reason } => Some(reason),
            _ => None,
        }
    }
}

/// A new entry without the values that the history adds.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// The name for the user.
    pub title: String,
    /// The commands as the user would write them in a terminal.
    pub commands: Vec<String>,
    /// The action.
    pub action: Action,
}

/// Everything that the history knows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    /// The readable entries. The newest is the first.
    pub entries: Vec<Entry>,
    /// The number of entries and original values that this version cannot read. The
    /// file keeps them.
    pub unreadable: usize,
    /// The files that no version can read. Pumice never removes them.
    pub damaged_files: Vec<PathBuf>,
}

/// The contents of the file.
///
/// The entries and the values stay in the form of the file, so Pumice also keeps
/// the ones that it cannot read.
#[derive(Debug, Serialize, Deserialize)]
struct Contents {
    version: u32,
    next_id: u64,
    /// The oldest entry is the first.
    entries: Vec<Json>,
    /// The value of each setting before the first change of Pumice.
    originals: BTreeMap<String, Json>,
    /// Fields that this version does not know.
    #[serde(flatten)]
    others: BTreeMap<String, Json>,
}

impl Default for Contents {
    fn default() -> Self {
        Self {
            version: VERSION,
            next_id: 1,
            entries: Vec::new(),
            originals: BTreeMap::new(),
            others: BTreeMap::new(),
        }
    }
}

impl Contents {
    fn entries(&self) -> impl DoubleEndedIterator<Item = Entry> {
        self.entries
            .iter()
            .filter_map(|entry| Entry::deserialize(entry).ok())
    }

    fn originals(&self) -> BTreeMap<SettingId, Option<Value>> {
        self.originals
            .iter()
            .filter_map(|(id, value)| {
                let id = SettingId::deserialize(&Json::from(id.as_str())).ok()?;
                Some((id, Option::deserialize(value).ok()?))
            })
            .collect()
    }

    /// Returns the position of an entry.
    fn position(&self, id: u64) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.get("id").and_then(Json::as_u64) == Some(id))
    }

    /// Removes the oldest entries above the limit.
    fn shorten(&mut self) {
        let mut excess = self.entries.len().saturating_sub(MAX_ENTRIES);
        self.entries.retain(|entry| {
            let is_kept = excess == 0
                || Entry::deserialize(entry)
                    .map_or(true, |entry| entry.is_running() || entry.can_undo());
            excess -= usize::from(!is_kept);
            is_kept
        });
    }
}

/// The result of an attempt to read the file.
enum Content {
    Readable(Contents),
    /// The file is not in the format of this version.
    Damaged {
        reason: String,
    },
}

/// The file with everything that Pumice changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History {
    folder: PathBuf,
}

impl History {
    /// Uses the history in the folder. The first change creates the folder.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// Returns everything that the history knows.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not readable.
    pub fn overview(&self) -> Result<Overview, Error> {
        let mut damaged_files = self.damaged_files()?;
        let contents = match self.read()? {
            Content::Readable(contents) => contents,
            Content::Damaged { reason } => {
                log::error!("The history is damaged: {reason}");
                // The next change moves the file, so it can still have this name.
                damaged_files.push(self.file());
                Contents::default()
            }
        };
        let entries: Vec<Entry> = contents.entries().rev().collect();
        let known = entries.len() + contents.originals().len();
        Ok(Overview {
            entries,
            unreadable: contents.entries.len() + contents.originals.len() - known,
            damaged_files,
        })
    }

    /// Returns all readable entries. The newest is the first.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not readable.
    pub fn entries(&self) -> Result<Vec<Entry>, Error> {
        Ok(self.overview()?.entries)
    }

    /// Returns the entry with the number.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not readable.
    pub fn entry(&self, id: u64) -> Result<Option<Entry>, Error> {
        Ok(self.entries()?.into_iter().find(|entry| entry.id == id))
    }

    /// Returns the values of the settings before the first change of Pumice.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not readable.
    pub fn originals(&self) -> Result<BTreeMap<SettingId, Option<Value>>, Error> {
        Ok(match self.read()? {
            Content::Readable(contents) => contents.originals(),
            Content::Damaged { .. } => BTreeMap::new(),
        })
    }

    /// Adds an entry for an operation that starts now. The entry has the result
    /// [`Outcome::Running`] until [`Self::edit`] changes it.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not writable. An operation with a way back must
    /// not start then.
    pub fn begin(&self, record: Record) -> Result<Entry, Error> {
        self.change(|contents| {
            let entry = Entry {
                id: contents.next_id,
                performed_at: seconds_since_1970(SystemTime::now()),
                title: record.title,
                commands: record.commands,
                action: record.action,
                output: String::new(),
                outcome: Outcome::Running,
            };
            contents.next_id += 1;
            contents.entries.push(json(&entry)?);
            contents.shorten();
            Ok(entry)
        })
    }

    /// Changes an entry, and returns its new form.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NothingToUndo`] if the entry does not exist, and another
    /// error if the file is not writable.
    pub fn edit(&self, id: u64, edit: impl FnOnce(&mut Entry)) -> Result<Entry, Error> {
        self.change(|contents| {
            let position = contents.position(id).ok_or(Error::NothingToUndo)?;
            let mut entry = Entry::deserialize(&contents.entries[position])
                .map_err(|error| self.format_error(error))?;
            edit(&mut entry);
            entry.output = shortened(entry.output);
            contents.entries[position] = json(&entry)?;
            Ok(entry)
        })
    }

    /// Removes the entry of an operation that changed nothing.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not writable.
    pub fn remove(&self, id: u64) -> Result<(), Error> {
        self.change(|contents| {
            if let Some(position) = contents.position(id) {
                contents.entries.remove(position);
            }
            Ok(())
        })
    }

    /// Removes all entries, except for the ones of running operations. The original
    /// values of the settings stay, so a restoration still works.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not writable.
    pub fn clear(&self) -> Result<(), Error> {
        self.change(|contents| {
            contents
                .entries
                .retain(|entry| Entry::deserialize(entry).is_ok_and(|entry| entry.is_running()));
            Ok(())
        })
    }

    /// Keeps the value of a setting before its first change. A later call for the
    /// same setting has no effect.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not writable.
    pub fn keep_original(&self, id: SettingId, value: Option<Value>) -> Result<(), Error> {
        self.change(|contents| {
            let value = json(&value)?;
            contents.originals.entry(key(id)?).or_insert(value);
            Ok(())
        })
    }

    /// Forgets the value of a setting after its restoration.
    ///
    /// # Errors
    ///
    /// Returns an error if the file is not writable.
    pub fn forget_original(&self, id: SettingId) -> Result<(), Error> {
        self.change(|contents| {
            contents.originals.remove(&key(id)?);
            Ok(())
        })
    }

    fn file(&self) -> PathBuf {
        self.folder.join(FILE_NAME)
    }

    /// Changes the file. Another thread or another copy of the app waits.
    fn change<T>(
        &self,
        change: impl FnOnce(&mut Contents) -> Result<T, Error>,
    ) -> Result<T, Error> {
        fs::create_dir_all(&self.folder).map_err(Error::at(&self.folder))?;
        let lock = self.folder.join("lock");
        let lock_file = File::create(&lock).map_err(Error::at(&lock))?;
        lock_file.lock().map_err(Error::at(&lock))?;
        let mut contents = match self.read()? {
            Content::Readable(contents) => contents,
            Content::Damaged { reason } => {
                self.keep_damaged_file(&reason)?;
                Contents::default()
            }
        };
        let result = change(&mut contents)?;
        self.write(&contents).map_err(Error::at(self.file()))?;
        Ok(result)
    }

    fn read(&self) -> Result<Content, Error> {
        let file = self.file();
        let content = match fs::read(&file) {
            Ok(content) => content,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Content::Readable(Contents::default()));
            }
            Err(error) => return Err(Error::at(file)(error)),
        };
        Ok(match serde_json::from_slice::<Contents>(&content) {
            Ok(contents) if contents.version == VERSION => Content::Readable(contents),
            Ok(contents) => Content::Damaged {
                reason: format!("the version {} is unknown", contents.version),
            },
            Err(error) => Content::Damaged {
                reason: error.to_string(),
            },
        })
    }

    /// Gives the damaged file another name. It contains the original values, so it
    /// must not disappear.
    fn keep_damaged_file(&self, reason: &str) -> Result<(), Error> {
        let (start, end) = DAMAGED_NAME;
        let copy = (seconds_since_1970(SystemTime::now())..)
            .map(|number| self.folder.join(format!("{start}{number}{end}")))
            .find(|copy| !copy.exists())
            .expect("a folder has fewer files than numbers");
        let file = self.file();
        log::error!("Moved {} to {}: {reason}", file.display(), copy.display());
        fs::rename(&file, &copy).map_err(Error::at(&file))
    }

    fn damaged_files(&self) -> Result<Vec<PathBuf>, Error> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(Error::at(&self.folder)(error)),
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry.map_err(Error::at(&self.folder))?;
            let name = entry.file_name();
            let (start, end) = DAMAGED_NAME;
            if name
                .to_str()
                .is_some_and(|name| name.starts_with(start) && name.ends_with(end))
            {
                files.push(entry.path());
            }
        }
        files.sort();
        Ok(files)
    }

    /// Replaces the file in one step, so a crash leaves a complete file.
    fn write(&self, contents: &Contents) -> io::Result<()> {
        let mut file = NamedTempFile::new_in(&self.folder)?;
        serde_json::to_writer_pretty(&mut file, contents)?;
        file.flush()?;
        file.as_file().sync_all()?;
        file.persist(self.file()).map_err(|error| error.error)?;
        Ok(())
    }

    fn format_error(&self, error: serde_json::Error) -> Error {
        Error::at(self.file())(error.into())
    }

    /// Returns the folder of the history.
    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

/// Returns the form of a value in the file.
fn json(value: &impl Serialize) -> Result<Json, Error> {
    serde_json::to_value(value).map_err(|error| Error::at(FILE_NAME)(error.into()))
}

/// Returns the name of a setting in the file.
fn key(id: SettingId) -> Result<String, Error> {
    Ok(json(&id)?.as_str().unwrap_or_default().to_owned())
}

fn seconds_since_1970(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64)
}

/// Keeps the end of a long output, because errors are at the end.
fn shortened(output: String) -> String {
    if output.len() <= MAX_OUTPUT {
        return output;
    }
    let start = output.ceil_char_boundary(output.len() - MAX_OUTPUT);
    format!("[…]\n{}", &output[start..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        Record {
            title: "Restart the Dock".to_owned(),
            commands: vec!["/usr/bin/killall Dock".to_owned()],
            action: Action::Task {
                id: TaskId::RestartDock,
            },
        }
    }

    fn setting() -> Record {
        Record {
            action: Action::Setting {
                id: SettingId::DockDelay,
                before: Some(Value::Real(0.1)),
                after: None,
            },
            ..record()
        }
    }

    fn trashed(name: &str, place: Place) -> TrashedItem {
        TrashedItem {
            original: Path::new("/home").join(name),
            file_id: 7,
            size: 100,
            place,
        }
    }

    fn add(history: &History, record: Record) -> Entry {
        let entry = history.begin(record).unwrap();
        history
            .edit(entry.id, |entry| entry.outcome = Outcome::Done)
            .unwrap()
    }

    #[test]
    fn the_newest_entry_is_the_first() {
        let folder = tempfile::tempdir().unwrap();
        let history = History::new(folder.path().join("new"));
        assert!(history.entries().unwrap().is_empty());
        let first = add(&history, record());
        let second = add(&history, record());
        // Another copy of the app reads the same file.
        let entries = History::new(folder.path().join("new")).entries().unwrap();
        assert_eq!(entries, [second, first.clone()]);
        assert_eq!(history.entry(first.id).unwrap(), Some(first));
    }

    #[test]
    fn an_operation_is_in_the_file_before_its_end() {
        let folder = tempfile::tempdir().unwrap();
        let history = History::new(folder.path());
        let entry = history.begin(setting()).unwrap();
        assert_eq!(history.entries().unwrap()[0].outcome, Outcome::Running);
        assert!(!entry.can_undo());
        // The state before the change is known, also if its end is not.
        let edit = |outcome: Outcome| {
            history
                .edit(entry.id, |entry| entry.outcome = outcome)
                .unwrap()
        };
        assert!(edit(Outcome::Unknown).can_undo());
        assert!(edit(Outcome::Done).can_undo());
        assert!(!edit(Outcome::Undone).can_undo());
        history.remove(entry.id).unwrap();
        assert!(history.entries().unwrap().is_empty());
        assert!(matches!(
            history.edit(entry.id, |_| {}),
            Err(Error::NothingToUndo)
        ));
    }

    #[test]
    fn the_original_value_is_the_one_before_the_first_change() {
        let folder = tempfile::tempdir().unwrap();
        let history = History::new(folder.path());
        let id = SettingId::ScreenshotFormat;
        history.keep_original(id, None).unwrap();
        history
            .keep_original(id, Some(Value::Text("jpg".into())))
            .unwrap();
        assert_eq!(history.originals().unwrap().get(&id), Some(&None));
        history.forget_original(id).unwrap();
        assert!(history.originals().unwrap().is_empty());
    }

    #[test]
    fn a_cleared_history_keeps_the_original_values_and_running_operations() {
        let folder = tempfile::tempdir().unwrap();
        let history = History::new(folder.path());
        history.keep_original(SettingId::DockDelay, None).unwrap();
        let entry = add(&history, record());
        let running = history.begin(record()).unwrap();
        history.clear().unwrap();
        assert_eq!(history.entries().unwrap(), std::slice::from_ref(&running));
        assert_eq!(history.originals().unwrap().len(), 1);
        // An old number never identifies a new entry.
        assert!(history.begin(record()).unwrap().id > entry.id.max(running.id));
    }

    #[test]
    fn only_complete_changes_can_be_undone() {
        let folder = tempfile::tempdir().unwrap();
        let history = History::new(folder.path());
        let entry = add(&history, setting());
        assert!(entry.can_undo());
        // The exact number survives the file.
        assert!(matches!(
            history.entry(entry.id).unwrap().unwrap().action,
            Action::Setting { before: Some(Value::Real(number)), .. } if number == 0.1
        ));
        let failed = Outcome::Failed {
            reason: "reason".to_owned(),
        };
        let entry = history.edit(entry.id, |entry| entry.outcome = failed);
        let entry = entry.unwrap();
        assert!(!entry.can_undo());
        assert_eq!(entry.failure(), Some("reason"));
        assert!(!add(&history, record()).can_undo());
    }

    #[test]
    fn a_move_can_be_undone_while_an_item_is_in_the_trash() {
        let in_trash = || Place::Trash {
            path: "/home/.Trash/a".into(),
        };
        let can_undo = |places: Vec<Place>| {
            Action::Trash {
                items: places
                    .into_iter()
                    .map(|place| trashed("a", place))
                    .collect(),
            }
            .can_undo()
        };
        assert!(can_undo(vec![Place::Original, in_trash()]));
        assert!(!can_undo(vec![
            Place::Original,
            Place::Unknown,
            Place::Planned
        ]));
    }

    #[test]
    fn an_unreadable_entry_does_not_harm_the_others() {
        let folder = tempfile::tempdir().unwrap();
        let history = History::new(folder.path());
        let id = SettingId::DockDelay;
        history
            .keep_original(id, Some(Value::Boolean(true)))
            .unwrap();
        let first = add(&history, setting());
        let second = add(&history, record());
        // A later version of the app can write such an entry, setting, and field.
        let file = folder.path().join(FILE_NAME);
        let mut content: Json = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        content["entries"][1]["action"]["kind"] = "future-kind".into();
        content["originals"]["future-setting"] = serde_json::json!({ "color": "red" });
        content["future-field"] = 1.into();
        fs::write(&file, content.to_string()).unwrap();

        let overview = history.overview().unwrap();
        assert_eq!(overview.entries, [first]);
        assert_eq!(overview.unreadable, 2);
        assert!(overview.damaged_files.is_empty());
        assert_eq!(history.originals().unwrap().len(), 1);
        // A change writes the unreadable parts back.
        let third = add(&history, record());
        assert!(third.id > second.id);
        let written: Json = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(written["entries"][1], content["entries"][1]);
        assert_eq!(written["originals"], content["originals"]);
        assert_eq!(written["future-field"], 1);
    }

    #[test]
    fn a_damaged_file_stays_on_the_disk() {
        let folder = tempfile::tempdir().unwrap();
        let history = History::new(folder.path());
        let file = folder.path().join(FILE_NAME);
        // Both files become damaged in the same second.
        for content in ["{ broken", "{ also broken"] {
            fs::write(&file, content).unwrap();
            let overview = history.overview().unwrap();
            assert!(overview.entries.is_empty());
            assert!(overview.damaged_files.contains(&file));
            add(&history, record());
        }
        let overview = history.overview().unwrap();
        assert_eq!(overview.entries.len(), 1);
        let mut contents: Vec<String> = overview
            .damaged_files
            .iter()
            .map(|file| fs::read_to_string(file).unwrap())
            .collect();
        contents.sort();
        assert_eq!(contents, ["{ also broken", "{ broken"]);
    }

    #[test]
    fn an_old_entry_stays_while_the_user_can_undo_it() {
        let folder = tempfile::tempdir().unwrap();
        let history = History::new(folder.path());
        let undoable = add(&history, setting());
        let running = history.begin(record()).unwrap();
        let task = add(&history, record());
        // One write replaces the slow way to the limit.
        history
            .change(|contents| {
                let last = contents.entries.last().unwrap().clone();
                contents.entries.resize(MAX_ENTRIES, last);
                Ok(())
            })
            .unwrap();
        add(&history, record());
        assert_eq!(history.entries().unwrap().len(), MAX_ENTRIES);
        assert!(history.entry(undoable.id).unwrap().is_some());
        assert!(history.entry(running.id).unwrap().is_some());
        // The oldest entry without a way back left the history.
        let copies = history.entries().unwrap();
        let copies = copies.iter().filter(|entry| entry.id == task.id).count();
        assert_eq!(copies, MAX_ENTRIES - 3);
    }

    #[test]
    fn a_long_output_keeps_its_end() {
        let output = format!("{}終わり", "あ".repeat(MAX_OUTPUT));
        let kept = shortened(output);
        assert!(kept.len() <= MAX_OUTPUT + "[…]\n".len());
        assert!(kept.ends_with("終わり"));
    }

    #[test]
    fn parallel_changes_all_arrive() {
        let folder = tempfile::tempdir().unwrap();
        let history = History::new(folder.path());
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| add(&history, record()));
            }
        });
        let mut ids: Vec<u64> = history
            .entries()
            .unwrap()
            .iter()
            .map(|entry| entry.id)
            .collect();
        ids.dedup();
        assert_eq!(ids.len(), 8);
    }
}
