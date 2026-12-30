//! The programs that macOS starts by itself.
//!
//! `pumice_macos` reads the files and runs `launchctl`. This module understands
//! their contents.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use plist::Value;

use crate::AgentStatus;

/// The folders in which launchd searches for a program without a path.
const PROGRAM_FOLDERS: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];
/// The programs that run the file in their first argument.
const INTERPRETERS: [&str; 6] = ["sh", "bash", "zsh", "python3", "perl", "ruby"];
/// The start of the labels that belong to macOS.
const APPLE_LABEL: &str = "com.apple.";

/// The kind of a startup item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StartupKind {
    /// An app that macOS opens at login.
    LoginItem,
    /// A program that runs for the user who logs in.
    Agent,
    /// A program that runs with the rights of the system, also without a login.
    Daemon,
}

/// Who installed a startup item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    /// The item belongs to the user. Pumice can stop it.
    User,
    /// The item belongs to all users. Its app or the System Settings can stop it.
    AllUsers,
}

/// An event that starts a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trigger {
    /// The login of the user, or the start of the Mac for a daemon.
    Start,
    /// macOS starts the program again whenever it ends.
    Always,
    /// A fixed time between two runs.
    Interval(Duration),
    /// Fixed times of the day, the week, or the month.
    Calendar,
    /// A change of a file or a folder.
    FileChange,
    /// A request of another program.
    Demand,
}

/// What an item does at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StartupState {
    /// The program runs.
    Running {
        /// The process.
        pid: u32,
    },
    /// macOS starts the program at the next trigger.
    Waiting,
    /// The user or an app turned the item off.
    Disabled,
    /// macOS did not load the item. It can load it at the next login.
    NotLoaded,
    /// macOS gave no answer.
    Unknown,
}

/// Why an item cannot work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartupProblem {
    /// The program or the script does not exist. The app is probably gone.
    MissingProgram(PathBuf),
    /// The file has no label, so macOS ignores it.
    NoLabel,
    /// The file names no program.
    NoProgram,
    /// The file is not a property list.
    Unreadable(String),
    /// Another file has the same label, so launchd uses only one of them.
    SharedLabel(PathBuf),
}

/// Who signed a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signer {
    /// Apple, as a part of macOS.
    Apple,
    /// A developer with a certificate of Apple.
    Developer {
        /// The name in the certificate.
        name: String,
        /// The identifier of the team.
        team: Option<String>,
    },
    /// The signature contains no identity. A local build has such a signature.
    AdHoc,
    /// The program has no signature. All scripts belong to this group.
    Unsigned,
    /// The program does not exist, or macOS gave no answer.
    Unknown,
}

/// A program that macOS starts by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupItem {
    /// The kind.
    pub kind: StartupKind,
    /// The owner.
    pub owner: Owner,
    /// The name for the user.
    pub title: String,
    /// The name that launchd uses.
    pub label: Option<String>,
    /// The file that describes the item. A login item has none.
    pub file: Option<PathBuf>,
    /// The program, or the app of a login item.
    pub program: Option<PathBuf>,
    /// The arguments after the program.
    pub arguments: Vec<String>,
    /// The signer of the program.
    pub signer: Signer,
    /// The events that start the program.
    pub triggers: Vec<Trigger>,
    /// The present state.
    pub state: StartupState,
    /// Whether macOS starts the item at the next login. A program can still run after
    /// the user turned its item off.
    pub is_enabled: bool,
    /// The reason why the item cannot work.
    pub problem: Option<StartupProblem>,
}

impl StartupItem {
    /// Returns whether Pumice can stop and start the item.
    ///
    /// launchd identifies an item by its label alone. The change of a label that
    /// another item uses would stop the other item.
    pub fn can_change(&self) -> bool {
        self.kind == StartupKind::Agent
            && self.owner == Owner::User
            && self
                .label
                .as_deref()
                .is_some_and(|label| !is_apple_label(label))
            && !matches!(self.problem, Some(StartupProblem::SharedLabel(_)))
    }

    /// Returns the state in the form of the history. `None` means that macOS gave no
    /// answer.
    pub fn status(&self) -> Option<AgentStatus> {
        let is_loaded = match self.state {
            StartupState::Running { .. } | StartupState::Waiting => true,
            StartupState::Disabled | StartupState::NotLoaded => false,
            StartupState::Unknown => return None,
        };
        Some(AgentStatus {
            is_enabled: self.is_enabled,
            is_loaded,
        })
    }
}

/// Returns whether the label belongs to macOS.
pub fn is_apple_label(label: &str) -> bool {
    label
        .get(..APPLE_LABEL.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(APPLE_LABEL))
}

/// The contents of a file for launchd.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Job {
    /// The name.
    pub label: Option<String>,
    /// The program with its resolved path.
    pub program: Option<PathBuf>,
    /// The arguments after the program.
    pub arguments: Vec<String>,
    /// The events that start the program.
    pub triggers: Vec<Trigger>,
    /// Whether the file itself turns the item off.
    pub is_disabled: bool,
    /// The seconds that launchd waits for the end of the program. `None` is the
    /// standard of launchd, and 0 has no limit.
    pub exit_timeout: Option<u64>,
}

impl Job {
    /// Reads the contents of a file for launchd.
    ///
    /// # Errors
    ///
    /// Returns the explanation of the parser if the content is not a dictionary
    /// in a property list.
    pub fn parse(content: &[u8]) -> Result<Self, String> {
        let value: Value = plist::from_bytes(content).map_err(|error| error.to_string())?;
        let entries = value
            .as_dictionary()
            .ok_or("The property list is not a dictionary")?;
        let text = |key: &str| entries.get(key).and_then(Value::as_string);
        let is_on = |key: &str| entries.get(key).and_then(Value::as_boolean) == Some(true);
        let mut words: Vec<String> = entries
            .get("ProgramArguments")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_string)
            .map(str::to_owned)
            .collect();
        let first = (!words.is_empty()).then(|| words.remove(0));
        let program = text("Program").map(str::to_owned).or(first);
        Ok(Self {
            label: text("Label")
                .filter(|label| !label.is_empty())
                .map(str::to_owned),
            program: program.as_deref().map(resolve_program),
            arguments: words,
            triggers: triggers(entries),
            is_disabled: is_on("Disabled"),
            exit_timeout: entries
                .get("ExitTimeOut")
                .and_then(Value::as_unsigned_integer),
        })
    }

    /// Finds the reason why the job cannot work.
    pub fn problem(&self) -> Option<StartupProblem> {
        if self.label.is_none() {
            return Some(StartupProblem::NoLabel);
        }
        let Some(program) = &self.program else {
            return Some(StartupProblem::NoProgram);
        };
        std::iter::once(program.as_path())
            .chain(self.script())
            .find(|path| is_missing(path))
            .map(|path| StartupProblem::MissingProgram(path.to_owned()))
    }

    /// Returns the script that an interpreter runs.
    pub fn script(&self) -> Option<&Path> {
        let name = self.program.as_ref()?.file_name()?.to_str()?;
        let script = Path::new(self.arguments.first()?);
        (INTERPRETERS.contains(&name) && script.is_absolute()).then_some(script)
    }
}

/// Returns whether the file does not exist. A file that this user cannot see
/// counts as present.
fn is_missing(path: &Path) -> bool {
    matches!(path.try_exists(), Ok(false))
}

fn resolve_program(program: &str) -> PathBuf {
    let path = PathBuf::from(program);
    if path.is_absolute() {
        return path;
    }
    PROGRAM_FOLDERS
        .iter()
        .map(|folder| Path::new(folder).join(&path))
        .find(|candidate| candidate.is_file())
        .unwrap_or(path)
}

fn triggers(entries: &plist::Dictionary) -> Vec<Trigger> {
    let has = |key: &str| entries.contains_key(key);
    let mut triggers = Vec::new();
    // Conditions in a dictionary also start the program at the login.
    let keeps_alive = match entries.get("KeepAlive") {
        Some(Value::Boolean(is_on)) => *is_on,
        Some(Value::Dictionary(_)) => true,
        _ => false,
    };
    if entries.get("RunAtLoad").and_then(Value::as_boolean) == Some(true) {
        triggers.push(Trigger::Start);
    }
    if keeps_alive {
        triggers.push(Trigger::Always);
    }
    if let Some(seconds) = entries
        .get("StartInterval")
        .and_then(Value::as_unsigned_integer)
    {
        triggers.push(Trigger::Interval(Duration::from_secs(seconds)));
    }
    if has("StartCalendarInterval") {
        triggers.push(Trigger::Calendar);
    }
    if has("WatchPaths") || has("QueueDirectories") {
        triggers.push(Trigger::FileChange);
    }
    if has("MachServices") || has("Sockets") {
        triggers.push(Trigger::Demand);
    }
    triggers
}

/// The services of a launchd domain.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Domain {
    /// The process of each loaded service. A service that waits has none.
    pub services: HashMap<String, Option<u32>>,
    /// Whether macOS loads the service at the next login. launchd lists only the
    /// labels that the user or an app changed.
    pub changes: HashMap<String, bool>,
}

impl Domain {
    /// Reads the output of `launchctl print <domain>`.
    ///
    /// Apple does not guarantee this format. The function returns `None` for an
    /// output without a list of services.
    pub fn parse(output: &str) -> Option<Self> {
        let mut domain = Self::default();
        let mut lines = output.lines();
        lines.by_ref().find(|line| line.trim() == "services = {")?;
        for line in lines.by_ref().take_while(|line| line.trim() != "}") {
            let mut words = line.split_whitespace();
            let (Some(pid), Some(_status), Some(label)) =
                (words.next(), words.next(), words.next())
            else {
                continue;
            };
            let pid = pid.parse().ok().filter(|pid| *pid != 0);
            domain.services.insert(label.to_owned(), pid);
        }
        lines
            .by_ref()
            .find(|line| line.trim() == "disabled services = {");
        for line in lines.take_while(|line| line.trim() != "}") {
            if let Some((label, state)) = line.trim().split_once(" => ") {
                let label = label.trim_matches('"').to_owned();
                domain.changes.insert(label, state != "disabled");
            }
        }
        Some(domain)
    }

    /// Returns the state of a job.
    pub fn state(&self, job: &Job) -> StartupState {
        let Some(label) = &job.label else {
            return StartupState::NotLoaded;
        };
        match self.services.get(label) {
            Some(Some(pid)) => StartupState::Running { pid: *pid },
            Some(None) => StartupState::Waiting,
            None if self.is_enabled(job) => StartupState::NotLoaded,
            None => StartupState::Disabled,
        }
    }

    /// Returns whether macOS loads a job at the next login.
    pub fn is_enabled(&self, job: &Job) -> bool {
        job.label
            .as_ref()
            .and_then(|label| self.changes.get(label))
            .copied()
            .unwrap_or(!job.is_disabled)
    }
}

/// Reads the file of a service from the output of `launchctl print <service>`.
pub fn service_file(output: &str) -> Option<PathBuf> {
    output
        .lines()
        .find_map(|line| line.trim().strip_prefix("path = "))
        .map(PathBuf::from)
}

/// An app that macOS opens at login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginItem {
    /// The name of the app.
    pub name: String,
    /// The app.
    pub path: Option<PathBuf>,
    /// Whether macOS opens the app.
    pub is_on: bool,
}

/// The bits of the type of an item. The project DumpBTM documents them.
/// See <https://github.com/objective-see/DumpBTM>.
const TYPE_APP: i64 = 0x2;
const TYPE_LOGIN_ITEM: i64 = 0x4;
/// The bits of the state of an item, from the same project.
const STATE_ENABLED: i64 = 0x1;
const STATE_ALLOWED: i64 = 0x2;

/// Reads the login items of a user from the database of the background items.
///
/// The database is an archive of Objective-C objects without a documentation.
/// The function returns `None` for an unknown format.
pub fn parse_login_items(content: &[u8], user: &str) -> Option<Vec<LoginItem>> {
    let archive: Value = plist::from_bytes(content).ok()?;
    let archive = Archive {
        objects: archive.as_dictionary()?.get("$objects")?.as_array()?,
        root: archive.as_dictionary()?,
    };
    let top = archive.root.get("$top")?.as_dictionary()?;
    let store = archive.entry(top, "store")?.as_dictionary()?;
    let users = archive
        .entry(store, "itemsByUserIdentifier")?
        .as_dictionary()?;
    let keys = users.get("NS.keys")?.as_array()?;
    let position = keys.iter().position(|key| {
        archive
            .follow(key)
            .and_then(Value::as_string)
            .is_some_and(|key| key.eq_ignore_ascii_case(user))
    })?;
    let records = archive
        .follow(users.get("NS.objects")?.as_array()?.get(position)?)?
        .as_dictionary()?
        .get("NS.objects")?
        .as_array()?;
    Some(
        records
            .iter()
            .filter_map(|record| archive.login_item(archive.follow(record)?.as_dictionary()?))
            .collect(),
    )
}

/// The objects of an archive that refer to each other by their numbers.
struct Archive<'a> {
    objects: &'a [Value],
    root: &'a plist::Dictionary,
}

impl<'a> Archive<'a> {
    fn follow(&self, value: &'a Value) -> Option<&'a Value> {
        match value {
            Value::Uid(uid) => self.objects.get(usize::try_from(uid.get()).ok()?),
            other => Some(other),
        }
    }

    fn entry(&self, entries: &'a plist::Dictionary, key: &str) -> Option<&'a Value> {
        self.follow(entries.get(key)?)
    }

    fn login_item(&self, record: &'a plist::Dictionary) -> Option<LoginItem> {
        let number = |key| self.entry(record, key).and_then(Value::as_signed_integer);
        let kind = number("type")?;
        let state = number("disposition")?;
        let is_enabled = state & STATE_ENABLED != 0;
        // The database also contains each app that owns another item.
        let is_login_item = kind & TYPE_LOGIN_ITEM != 0 || (kind & TYPE_APP != 0 && is_enabled);
        if !is_login_item {
            return None;
        }
        Some(LoginItem {
            name: self.entry(record, "name")?.as_string()?.to_owned(),
            path: self
                .entry(record, "url")
                .and_then(|url| self.url(url.as_dictionary()?))
                .and_then(|url| file_path(&url)),
            is_on: is_enabled && state & STATE_ALLOWED != 0,
        })
    }

    /// Joins the parts of a relative address.
    fn url(&self, url: &'a plist::Dictionary) -> Option<String> {
        let relative = self.entry(url, "NS.relative")?.as_string()?;
        let base = self
            .entry(url, "NS.base")
            .and_then(Value::as_dictionary)
            // A base has no base of its own.
            .and_then(|base| self.entry(base, "NS.relative")?.as_string());
        Some(format!("{}{relative}", base.unwrap_or_default()))
    }
}

/// Returns the path of a `file:` address.
fn file_path(url: &str) -> Option<PathBuf> {
    let encoded = url.strip_prefix("file://")?.trim_end_matches('/');
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut rest = encoded.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let code = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|code| u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok());
        bytes.push(code.unwrap_or(byte));
        rest = if code.is_some() { &tail[2..] } else { tail };
    }
    let path = PathBuf::from(String::from_utf8(bytes).ok()?);
    path.is_absolute().then_some(path)
}

#[cfg(test)]
mod tests {
    use plist::{Dictionary, Uid};

    use super::*;

    fn job(content: &str) -> Job {
        let document = format!("<plist version=\"1.0\"><dict>{content}</dict></plist>");
        Job::parse(document.as_bytes()).unwrap()
    }

    #[test]
    fn reads_the_program_and_its_triggers() {
        let job = job("<key>Label</key><string>com.example.sync</string>
            <key>ProgramArguments</key><array><string>open</string><string>-b</string></array>
            <key>RunAtLoad</key><true/><key>KeepAlive</key><false/>
            <key>StartInterval</key><integer>3600</integer>
            <key>ExitTimeOut</key><integer>45</integer>");
        assert_eq!(job.label.as_deref(), Some("com.example.sync"));
        assert_eq!(job.exit_timeout, Some(45));
        assert_eq!(job.program.as_deref(), Some(Path::new("/usr/bin/open")));
        assert_eq!(job.arguments, ["-b"]);
        assert_eq!(
            job.triggers,
            [Trigger::Start, Trigger::Interval(Duration::from_secs(3600))]
        );
        assert_eq!(job.problem(), None);
    }

    #[test]
    fn a_missing_program_and_a_missing_script_are_problems() {
        let missing = Path::new("/Applications/Gone.app/Contents/MacOS/Gone");
        let program = job(&format!(
            "<key>Label</key><string>a</string><key>Program</key><string>{}</string>",
            missing.display()
        ));
        let script = job(&format!(
            "<key>Label</key><string>a</string><key>ProgramArguments</key>
             <array><string>/bin/sh</string><string>{}</string></array>",
            missing.display()
        ));
        let expected = Some(StartupProblem::MissingProgram(missing.to_owned()));
        assert_eq!(program.problem(), expected);
        assert_eq!(script.problem(), expected);
    }

    #[test]
    fn an_inline_script_is_not_a_missing_file() {
        let job = job(
            "<key>Label</key><string>a</string><key>ProgramArguments</key>
             <array><string>/bin/sh</string><string>-c</string><string>true</string></array>",
        );
        assert_eq!(job.problem(), None);
    }

    #[test]
    fn an_empty_dictionary_has_no_label() {
        // The updater of Google leaves such files behind.
        assert_eq!(job("").problem(), Some(StartupProblem::NoLabel));
        assert!(Job::parse(b"not a list {").is_err());
        assert!(Job::parse(b"").is_err());
    }

    const PRINTED: &str = "gui/501 = {\n\ttype = login\n\tservices = {\n\
        \t\t     980      - \tcom.example.runs\n\
        \t\t       0     78 \tcom.example.waits\n\
        \t}\n\n\tdisabled services = {\n\
        \t\t\"com.example.off\" => disabled\n\
        \t\t\"com.example.waits\" => enabled\n\t}\n}\n";

    #[test]
    fn the_state_comes_from_the_domain() {
        let domain = Domain::parse(PRINTED).unwrap();
        let state = |label: &str| {
            domain.state(&Job {
                label: Some(label.to_owned()),
                ..Job::default()
            })
        };
        assert_eq!(
            state("com.example.runs"),
            StartupState::Running { pid: 980 }
        );
        assert_eq!(state("com.example.waits"), StartupState::Waiting);
        assert_eq!(state("com.example.off"), StartupState::Disabled);
        assert_eq!(state("com.example.other"), StartupState::NotLoaded);
        assert_eq!(Domain::parse("Bad request."), None);
    }

    #[test]
    fn a_loaded_item_can_be_off_for_the_next_login() {
        let output = PRINTED.replace(
            "\"com.example.waits\" => enabled",
            "\"com.example.runs\" => disabled\n\t\t\"com.example.file\" => enabled",
        );
        let domain = Domain::parse(&output).unwrap();
        let job = |label: &str, is_disabled| Job {
            label: Some(label.to_owned()),
            is_disabled,
            ..Job::default()
        };
        let runs = job("com.example.runs", false);
        assert_eq!(domain.state(&runs), StartupState::Running { pid: 980 });
        assert!(!domain.is_enabled(&runs));
        // The choice of the user counts more than the file.
        assert!(domain.is_enabled(&job("com.example.file", true)));
        assert!(!domain.is_enabled(&job("com.example.other", true)));
        assert!(domain.is_enabled(&job("com.example.other", false)));
    }

    #[test]
    fn a_label_of_another_item_is_not_changeable() {
        let item = |label: &str, problem| StartupItem {
            kind: StartupKind::Agent,
            owner: Owner::User,
            title: label.to_owned(),
            label: Some(label.to_owned()),
            file: None,
            program: None,
            arguments: Vec::new(),
            signer: Signer::Unknown,
            triggers: Vec::new(),
            state: StartupState::NotLoaded,
            is_enabled: true,
            problem,
        };
        assert!(item("com.example.sync", None).can_change());
        assert!(item("com.applesauce.sync", None).can_change());
        for label in ["com.apple.Finder", "COM.APPLE.Finder"] {
            assert!(!item(label, None).can_change());
        }
        let shared = StartupProblem::SharedLabel("/Library/LaunchAgents/a.plist".into());
        assert!(!item("com.example.sync", Some(shared)).can_change());
        let gone = StartupProblem::MissingProgram("/gone".into());
        assert!(item("com.example.sync", Some(gone)).can_change());
    }

    #[test]
    fn the_file_of_a_service_is_in_the_answer() {
        let output = "gui/501/com.example.sync = {\n\tactive count = 1\n\
            \tpath = /Users/mina/Library/LaunchAgents/com.example sync.plist\n\
            \tdefault environment = {\n\t\tPATH => /usr/bin\n\t}\n}\n";
        assert_eq!(
            service_file(output),
            Some("/Users/mina/Library/LaunchAgents/com.example sync.plist".into())
        );
        assert_eq!(service_file("Could not find service"), None);
    }

    /// Builds an archive in the format of the database.
    fn archive(records: &[(i64, i64, &str, &str, &str)]) -> Vec<u8> {
        let mut objects: Vec<Value> = vec!["$null".into()];
        let mut add = |value: Value| {
            objects.push(value);
            Value::Uid(Uid::new(objects.len() as u64 - 1))
        };
        let dictionary = |entries: Vec<(&str, Value)>| {
            Value::Dictionary(
                entries
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value))
                    .collect::<Dictionary>(),
            )
        };
        let mut items = Vec::new();
        for (kind, state, name, base, relative) in records {
            let base = if base.is_empty() {
                Value::Uid(Uid::new(0))
            } else {
                let base = add((*base).into());
                add(dictionary(vec![("NS.relative", base)]))
            };
            let relative = add((*relative).into());
            let url = add(dictionary(vec![
                ("NS.base", base),
                ("NS.relative", relative),
            ]));
            let name = add((*name).into());
            items.push(add(dictionary(vec![
                ("type", (*kind).into()),
                ("disposition", (*state).into()),
                ("name", name),
                ("url", url),
            ])));
        }
        let items = add(dictionary(vec![("NS.objects", Value::Array(items))]));
        let user = add("86483C8D-0000".into());
        let users = add(dictionary(vec![
            ("NS.keys", Value::Array(vec![user])),
            ("NS.objects", Value::Array(vec![items])),
        ]));
        let store = add(dictionary(vec![("itemsByUserIdentifier", users)]));
        let root = dictionary(vec![
            ("$top", dictionary(vec![("store", store)])),
            ("$objects", Value::Array(objects)),
        ]);
        let mut content = Vec::new();
        root.to_writer_binary(&mut content).unwrap();
        content
    }

    #[test]
    fn reads_the_login_items_of_a_user() {
        let content = archive(&[
            (
                0x2,
                0b1011,
                "Runs",
                "",
                "file:///Applications/My%20App.app/",
            ),
            (0x2, 0b1010, "Owner", "", "file:///Applications/Owner.app/"),
            (
                0x4,
                0b1010,
                "Helper",
                "file:///Applications/Owner.app/",
                "Contents/Library/LoginItems/Helper.app",
            ),
            (
                0x2,
                0b1001,
                "Refused",
                "",
                "file:///Applications/Refused.app/",
            ),
            (
                0x10008,
                0b1011,
                "Agent",
                "",
                "file:///Library/LaunchAgents/a.plist",
            ),
        ]);
        let items = parse_login_items(&content, "86483c8d-0000").unwrap();
        let item = |name: &str, path: &str, is_on| LoginItem {
            name: name.to_owned(),
            path: Some(path.into()),
            is_on,
        };
        assert_eq!(
            items,
            [
                item("Runs", "/Applications/My App.app", true),
                item(
                    "Helper",
                    "/Applications/Owner.app/Contents/Library/LoginItems/Helper.app",
                    false
                ),
                item("Refused", "/Applications/Refused.app", false),
            ]
        );
        assert_eq!(parse_login_items(&content, "another user"), None);
        assert_eq!(parse_login_items(b"bplist00", "86483c8d-0000"), None);
    }

    #[test]
    fn an_address_with_a_broken_code_stays_readable() {
        assert_eq!(file_path("file:///a%2"), Some("/a%2".into()));
        assert_eq!(file_path("file:///100%25/x/"), Some("/100%/x".into()));
        assert_eq!(file_path("https://example.com"), None);
    }
}
