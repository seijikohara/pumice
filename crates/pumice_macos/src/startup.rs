//! Lists the programs that start by themselves, and stops the ones of the user.

use std::{
    collections::HashMap,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use pumice_core::{
    AgentStatus, Control, Domain, Error, Job, LoginItem, Owner, Signer, StartupItem, StartupKind,
    StartupProblem, StartupState, is_apple_label, parse_login_items, service_file,
};

use crate::{
    command::Invocation,
    parallel::{self, Deadline},
    signature::signer,
    system,
};

pub(crate) const LAUNCHCTL: &str = "/bin/launchctl";
/// The start of the answer of launchd for a service that it did not load.
const NO_SERVICE: &str = "Could not find service";
/// The time that launchd gets to start or to end a program. launchd itself ends a
/// program after 20 seconds.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 25 });
/// The time after the limit of the program itself, in which launchd ends it.
const EXIT_MARGIN: Duration = Duration::from_secs(5);
/// The longest time that Pumice waits for a program with its own limit.
const MAX_CHANGE_TIMEOUT: Duration = Duration::from_secs(120);
/// The answer of launchd while a program still ends.
const IN_PROGRESS: &str = "Operation now in progress";
/// The time between two questions about the state of a service.
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const USER_AGENTS: &str = "Library/LaunchAgents";
const SHARED_FOLDERS: [(&str, StartupKind); 2] = [
    ("/Library/LaunchAgents", StartupKind::Agent),
    ("/Library/LaunchDaemons", StartupKind::Daemon),
];
/// The database of the login items. Each version of macOS can use a new file.
const LOGIN_ITEM_FOLDER: &str = "/private/var/db/com.apple.backgroundtaskmanagement";
const LOGIN_ITEM_FILE: &str = "BackgroundItems-v";
const LOGIN_ITEM_EXTENSION: &str = ".btm";

/// The programs that start by themselves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupReport {
    /// The items, in the order of their names.
    pub items: Vec<StartupItem>,
    /// Whether [`Self::items`] contains the login items. macOS can deny the access
    /// to them without Full Disk Access. The System Settings show them always.
    pub has_login_items: bool,
}

/// Reads all items. The signatures take most of the time.
pub(crate) fn read(home: &Path, control: &Control) -> Result<StartupReport, Error> {
    let user_domain = format!("gui/{}", system::user_id());
    let (user, system_domain) = thread::scope(|scope| {
        let user = scope.spawn(|| read_domain(LAUNCHCTL, &user_domain));
        let system_domain = read_domain(LAUNCHCTL, "system");
        (user.join().expect("no panic"), system_domain)
    });
    let user_folder = home.join(USER_AGENTS);
    let mut items = read_folder(&user_folder, StartupKind::Agent, Owner::User, user.as_ref())?;
    for (folder, kind) in SHARED_FOLDERS {
        let domain = match kind {
            StartupKind::Daemon => &system_domain,
            _ => &user,
        };
        items.extend(read_folder(
            Path::new(folder),
            kind,
            Owner::AllUsers,
            domain.as_ref(),
        )?);
    }
    mark_shared_labels(&mut items);
    let login_items = read_login_items(Path::new(LOGIN_ITEM_FOLDER));
    let has_login_items = login_items.is_some();
    items.extend(login_items.into_iter().flatten().map(login_item));
    add_signers(&mut items, control)?;
    items.sort_by_cached_key(|item| (item.title.to_lowercase(), item.file.clone()));
    Ok(StartupReport {
        items,
        has_login_items,
    })
}

/// Asks launchd for its services. The state of the items is unknown without the
/// answer, so an error does not end the function.
fn read_domain(launchctl: &str, domain: &str) -> Option<Domain> {
    let command = Invocation::new(launchctl, &["print", domain]);
    match command.read() {
        Ok(output) => Domain::parse(&String::from_utf8_lossy(&output)),
        Err(error) => {
            log::warn!("Cannot read the services: {error}");
            None
        }
    }
}

/// Marks the agents whose label another file also has. launchd answers only for the
/// label, so the state can belong to the other file.
fn mark_shared_labels(items: &mut [StartupItem]) {
    let mut files: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for item in items.iter().filter(|item| item.kind == StartupKind::Agent) {
        if let (Some(label), Some(file)) = (&item.label, &item.file) {
            files.entry(label.clone()).or_default().push(file.clone());
        }
    }
    for item in items
        .iter_mut()
        .filter(|item| item.kind == StartupKind::Agent)
    {
        let others = item.label.as_ref().and_then(|label| files.get(label));
        let other = others
            .into_iter()
            .flatten()
            .find(|file| Some(*file) != item.file.as_ref());
        if let Some(other) = other {
            item.state = StartupState::Unknown;
            item.problem = Some(StartupProblem::SharedLabel(other.clone()));
        }
    }
}

fn read_folder(
    folder: &Path,
    kind: StartupKind,
    owner: Owner,
    domain: Option<&Domain>,
) -> Result<Vec<StartupItem>, Error> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(Error::at(folder)(error)),
    };
    let mut items = Vec::new();
    for entry in entries {
        let file = entry.map_err(Error::at(folder))?.path();
        if file.extension() == Some(OsStr::new("plist")) {
            items.push(read_file(file, kind, owner, domain));
        }
    }
    Ok(items)
}

fn read_file(
    file: PathBuf,
    kind: StartupKind,
    owner: Owner,
    domain: Option<&Domain>,
) -> StartupItem {
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let mut item = StartupItem {
        kind,
        owner,
        title: name.into_owned(),
        label: None,
        file: Some(file.clone()),
        program: None,
        arguments: Vec::new(),
        signer: Signer::Unknown,
        triggers: Vec::new(),
        state: StartupState::Unknown,
        is_enabled: true,
        problem: None,
    };
    let content = match fs::read(&file) {
        Ok(content) => content,
        // Only the administrator can read some files. They can work well.
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => return item,
        Err(error) => {
            item.problem = Some(StartupProblem::Unreadable(error.to_string()));
            return item;
        }
    };
    let job = match Job::parse(&content) {
        Ok(job) => job,
        Err(message) => {
            item.problem = Some(StartupProblem::Unreadable(message));
            item.state = StartupState::NotLoaded;
            return item;
        }
    };
    if let Some(domain) = domain {
        item.state = domain.state(&job);
        item.is_enabled = domain.is_enabled(&job);
    }
    item.problem = job.problem();
    if let Some(label) = &job.label {
        item.title.clone_from(label);
    }
    item.label = job.label;
    item.program = job.program;
    item.arguments = job.arguments;
    item.triggers = job.triggers;
    item
}

fn login_item(login_item: LoginItem) -> StartupItem {
    let missing = login_item
        .path
        .as_ref()
        .filter(|path| matches!(path.try_exists(), Ok(false)));
    StartupItem {
        kind: StartupKind::LoginItem,
        owner: Owner::User,
        title: login_item.name,
        label: None,
        file: None,
        problem: missing.cloned().map(StartupProblem::MissingProgram),
        program: login_item.path,
        arguments: Vec::new(),
        signer: Signer::Unknown,
        triggers: vec![pumice_core::Trigger::Start],
        state: if login_item.is_on {
            StartupState::Waiting
        } else {
            StartupState::Disabled
        },
        is_enabled: login_item.is_on,
    }
}

/// Reads the login items from the database with the highest version.
fn read_login_items(folder: &Path) -> Option<Vec<LoginItem>> {
    let version = |file: &Path| -> Option<u32> {
        let name = file.file_name()?.to_str()?;
        name.strip_prefix(LOGIN_ITEM_FILE)?
            .strip_suffix(LOGIN_ITEM_EXTENSION)?
            .parse()
            .ok()
    };
    let result = fs::read_dir(folder).and_then(|entries| {
        let files: Vec<PathBuf> = entries
            .map(|entry| Ok(entry?.path()))
            .collect::<io::Result<_>>()?;
        let file = files
            .into_iter()
            .filter(|file| version(file).is_some())
            .max_by_key(|file| version(file))
            .ok_or(io::ErrorKind::NotFound)?;
        fs::read(file)
    });
    match result {
        Ok(content) => {
            let items = parse_login_items(&content, &system::user_uuid()?);
            if items.is_none() {
                log::warn!("The database of the login items has an unknown format");
            }
            items
        }
        Err(error) => {
            log::info!("The login items are not readable: {error}");
            None
        }
    }
}

/// Reads the signature of each program once.
fn add_signers(items: &mut [StartupItem], control: &Control) -> Result<(), Error> {
    let mut programs: Vec<PathBuf> = items.iter().filter_map(signed_file).collect();
    programs.sort();
    programs.dedup();
    let signers: HashMap<PathBuf, Signer> = parallel::run(
        programs,
        control,
        &Deadline::default(),
        |program: &PathBuf, (): &mut ()| signer(program),
        |program, signer, signers: &mut Vec<(PathBuf, Signer)>, _| match signer {
            Ok(signer) => signers.push((program, signer)),
            Err(error) => log::warn!("Cannot read a signature: {error}"),
        },
    )?
    .states
    .into_iter()
    .flatten()
    .collect();
    for item in items {
        if let Some(signer) = signed_file(item).and_then(|file| signers.get(&file)) {
            item.signer = signer.clone();
        }
    }
    Ok(())
}

/// Returns the file whose signature tells who made the item. An interpreter of
/// macOS says nothing about its script.
fn signed_file(item: &StartupItem) -> Option<PathBuf> {
    let job = Job {
        program: item.program.clone(),
        arguments: item.arguments.clone(),
        ..Job::default()
    };
    job.script().map(Path::to_owned).or(job.program)
}

/// A launch agent of the user that Pumice can start and stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Agent {
    /// The path of `launchctl`. The tests replace it with a script.
    launchctl: String,
    label: String,
    file: PathBuf,
    job: Job,
}

/// One command that changes an agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Changes whether macOS loads the agent at the next login.
    Enable(bool),
    /// Loads or unloads the agent now.
    Load(bool),
}

/// Returns the steps from one state to another.
fn steps(from: AgentStatus, to: AgentStatus) -> Vec<Step> {
    let loads = to.is_loaded && !from.is_loaded;
    // launchd refuses to load a disabled agent.
    let is_enabled_first = to.is_enabled || loads;
    let mut steps = Vec::new();
    if from.is_enabled != is_enabled_first {
        steps.push(Step::Enable(is_enabled_first));
    }
    if from.is_loaded != to.is_loaded {
        steps.push(Step::Load(to.is_loaded));
    }
    if is_enabled_first != to.is_enabled {
        steps.push(Step::Enable(to.is_enabled));
    }
    steps
}

impl Agent {
    /// Checks that the file describes an agent of the user.
    ///
    /// The function reads the file again, because it can change after the list
    /// appeared. It accepts only a file that is a direct part of the folder of the
    /// user.
    pub fn new(home: &Path, launchctl: &str, label: &str, file: &Path) -> Result<Self, Error> {
        let metadata = fs::symlink_metadata(file).map_err(Error::at(file))?;
        let is_own = file.parent() == Some(&home.join(USER_AGENTS)) && metadata.is_file();
        if !is_own {
            return Err(Error::NotOwnAgent(label.to_owned()));
        }
        let content = fs::read(file).map_err(Error::at(file))?;
        let job = Job::parse(&content).map_err(|_| Error::NoLabel(file.to_owned()))?;
        if job.label.as_deref() != Some(label) {
            return Err(Error::ChangedSinceScan(file.to_owned()));
        }
        // launchd would read a slash as the end of the domain.
        if label.contains('/') {
            return Err(Error::NoLabel(file.to_owned()));
        }
        if is_apple_label(label) {
            return Err(Error::AppleAgent(label.to_owned()));
        }
        Ok(Self {
            launchctl: launchctl.to_owned(),
            label: label.to_owned(),
            file: file.to_owned(),
            job,
        })
    }

    fn domain() -> String {
        format!("gui/{}", system::user_id())
    }

    /// Returns the name of the agent in the words of launchd.
    fn service(&self) -> String {
        format!("{}/{}", Self::domain(), self.label)
    }

    fn command(&self, step: Step) -> Invocation {
        let arguments = match step {
            Step::Enable(true) => vec!["enable".to_owned(), self.service()],
            Step::Enable(false) => vec!["disable".to_owned(), self.service()],
            Step::Load(true) => vec![
                "bootstrap".to_owned(),
                Self::domain(),
                self.file.to_string_lossy().into_owned(),
            ],
            Step::Load(false) => vec!["bootout".to_owned(), self.service()],
        };
        Invocation::new(&self.launchctl, &arguments)
    }

    /// Returns the commands from one state to another as the user would write them in
    /// a terminal.
    pub fn shown(&self, from: AgentStatus, to: AgentStatus) -> Vec<String> {
        steps(from, to)
            .into_iter()
            .map(|step| self.command(step).shown().to_owned())
            .collect()
    }

    /// Asks launchd for the state of the agent.
    ///
    /// launchd identifies an agent by its label alone. The function returns
    /// [`Error::ForeignAgent`] if the label belongs to another file.
    pub fn status(&self) -> Result<AgentStatus, Error> {
        let answer = self.loaded_service()?;
        if let Some(answer) = &answer {
            let file = service_file(answer);
            // launchd keeps the path as the caller wrote it.
            let is_same = file.as_ref().is_some_and(|file| {
                *file == self.file || file.canonicalize().is_ok_and(|file| file == self.file)
            });
            if !is_same {
                return Err(Error::ForeignAgent {
                    label: self.label.clone(),
                    file: file.map_or_else(
                        || "without a path".to_owned(),
                        |file| file.display().to_string(),
                    ),
                });
            }
        }
        let domain = read_domain(&self.launchctl, &Self::domain())
            .ok_or_else(|| Error::UnknownOutput("launchctl print".to_owned()))?;
        Ok(AgentStatus {
            is_enabled: domain.is_enabled(&self.job),
            is_loaded: answer.is_some(),
        })
    }

    /// Returns the answer of launchd if it loaded the label.
    fn loaded_service(&self) -> Result<Option<String>, Error> {
        let command = Invocation::new(&self.launchctl, &["print", &self.service()]);
        let (is_loaded, answer) = command.answer()?;
        if is_loaded {
            Ok(Some(answer))
        } else if answer.contains(NO_SERVICE) {
            Ok(None)
        } else {
            Err(Error::Command {
                command: command.shown().to_owned(),
                message: answer.trim().to_owned(),
            })
        }
    }

    /// Changes the state of the agent.
    ///
    /// A failure after the first command would leave a state that nobody selected, so
    /// the function then returns to the state before.
    pub fn change(&self, from: AgentStatus, to: AgentStatus) -> Result<(), Error> {
        let Err(reason) = self.perform(from, to) else {
            return Ok(());
        };
        let restored = self.status().and_then(|now| self.perform(now, from));
        let label = self.label.clone();
        // The program can still end after the last question about its state.
        let is_open = matches!(reason, Error::AgentTimeout);
        let reason = Box::new(reason);
        Err(match restored {
            Ok(()) if is_open => Error::AgentUnclear { label, reason },
            Ok(()) => Error::AgentStays { label, reason },
            Err(error) => {
                log::error!("Cannot restore the state of {label}: {error}");
                Error::AgentUnclear { label, reason }
            }
        })
    }

    fn perform(&self, from: AgentStatus, to: AgentStatus) -> Result<(), Error> {
        for step in steps(from, to) {
            let result = self.command(step).read();
            match step {
                Step::Enable(_) => drop(result?),
                Step::Load(is_loaded) => self.wait_for(is_loaded, result.err())?,
            }
        }
        Ok(())
    }

    /// Returns the time that launchd gets for a change. The file of the agent can give
    /// the program more time than the standard.
    fn timeout(&self) -> Duration {
        match self.job.exit_timeout {
            None => CHANGE_TIMEOUT,
            Some(0) => MAX_CHANGE_TIMEOUT,
            Some(seconds) => Duration::from_secs(seconds)
                .saturating_add(EXIT_MARGIN)
                .clamp(CHANGE_TIMEOUT, MAX_CHANGE_TIMEOUT),
        }
    }

    /// Waits until launchd loaded or unloaded the agent. The command can report an
    /// error while the program still ends, so only the state counts.
    fn wait_for(&self, is_loaded: bool, failure: Option<Error>) -> Result<(), Error> {
        let failure = failure.filter(|error| {
            !matches!(error, Error::Command { message, .. } if message.contains(IN_PROGRESS))
        });
        let deadline = Instant::now() + self.timeout();
        // An agent that did not load does not load later.
        let is_final = is_loaded && failure.is_some();
        while self.loaded_service()?.is_some() != is_loaded {
            if is_final || Instant::now() > deadline {
                return Err(failure.unwrap_or(Error::AgentTimeout));
            }
            thread::sleep(POLL_INTERVAL);
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use super::*;

    pub(crate) const LABEL: &str = "io.github.seijikohara.pumice.tests.agent";

    /// A script in the place of `launchctl`. It keeps the state of one agent in files,
    /// so the tests change no agent of this Mac.
    pub(crate) struct Launchctl {
        folder: PathBuf,
    }

    impl Launchctl {
        pub(crate) fn new(folder: &Path) -> Self {
            let folder = folder.join("launchctl");
            fs::create_dir(&folder).unwrap();
            let script = r#"#!/bin/sh
folder=$(dirname "$0")
service=${2##*/}
[ "$1" = print ] || echo "$1" >> "$folder/log"
case "$1" in
print)
    if [ "$service" != LABEL ]; then
        printf 'domain = {\n\tservices = {\n'
        [ -e "$folder/loaded" ] && printf '\t\t0 0 \tLABEL\n'
        printf '\t}\n\tdisabled services = {\n'
        [ -e "$folder/disabled" ] && printf '\t\t"LABEL" => disabled\n'
        printf '\t}\n}\n'
    elif [ -e "$folder/loaded" ]; then
        printf '%s = {\n\tpath = %s\n}\n' "$2" "$(cat "$folder/loaded")"
    else
        echo 'Bad request.'
        echo "Could not find service \"$service\" in domain for user gui" >&2
        exit 113
    fi ;;
enable) rm -f "$folder/disabled" ;;
disable) touch "$folder/disabled" ;;
bootstrap)
    if [ -e "$folder/disabled" ]; then
        echo 'Bootstrap failed: 5: Input/output error' >&2
        exit 5
    fi
    printf %s "$3" > "$folder/loaded" ;;
bootout)
    if [ -e "$folder/stuck" ]; then
        echo 'Boot-out failed: 5: Input/output error' >&2
        exit 5
    elif [ -e "$folder/slow" ]; then
        (sleep 0.3; rm -f "$folder/loaded") > /dev/null 2>&1 &
        echo 'Boot-out failed: 36: Operation now in progress' >&2
        exit 36
    elif [ -e "$folder/slower" ]; then
        (sleep 1.5; rm -f "$folder/loaded") > /dev/null 2>&1 &
        echo 'Boot-out failed: 36: Operation now in progress' >&2
        exit 36
    fi
    rm -f "$folder/loaded" ;;
esac
exit 0
"#;
            let this = Self { folder };
            let program = this.folder.join("launchctl");
            fs::write(&program, script.replace("LABEL", LABEL)).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            this
        }

        pub(crate) fn program(&self) -> String {
            self.folder.join("launchctl").to_str().unwrap().to_owned()
        }

        /// Loads the file, as another program or a login does.
        pub(crate) fn load(&self, file: &Path) {
            fs::write(self.folder.join("loaded"), file.to_str().unwrap()).unwrap();
        }

        /// Creates a file that changes the behavior of the script.
        pub(crate) fn mark(&self, name: &str) {
            fs::write(self.folder.join(name), "").unwrap();
        }

        /// Returns whether the agent is enabled and loaded.
        pub(crate) fn status(&self) -> AgentStatus {
            AgentStatus {
                is_enabled: !self.folder.join("disabled").exists(),
                is_loaded: self.folder.join("loaded").exists(),
            }
        }

        /// Returns the commands that changed something.
        pub(crate) fn log(&self) -> Vec<String> {
            fs::read_to_string(self.folder.join("log"))
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        }
    }

    pub(crate) const ON: AgentStatus = AgentStatus {
        is_enabled: true,
        is_loaded: true,
    };
    pub(crate) const OFF: AgentStatus = AgentStatus {
        is_enabled: false,
        is_loaded: false,
    };
    /// An agent that macOS loads at the next login.
    pub(crate) const WAITING_FOR_LOGIN: AgentStatus = AgentStatus {
        is_enabled: true,
        is_loaded: false,
    };
    /// An agent that runs until the end of the session.
    const LAST_SESSION: AgentStatus = AgentStatus {
        is_enabled: false,
        is_loaded: true,
    };

    pub(crate) fn agent(program: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <plist version="1.0"><dict>
            <key>Label</key><string>{LABEL}</string>
            <key>ProgramArguments</key><array><string>{program}</string></array>
            <key>RunAtLoad</key><true/>
            </dict></plist>"#
        )
    }

    fn home() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().canonicalize().unwrap();
        let agents = home.join(USER_AGENTS);
        fs::create_dir_all(&agents).unwrap();
        (folder, home, agents)
    }

    /// The test reads the items of this Mac and changes nothing.
    #[test]
    fn the_list_contains_the_agents_of_the_user() {
        let (_folder, home, agents) = home();
        fs::write(agents.join("works.plist"), agent("/bin/ls")).unwrap();
        let broken = agent("/missing/program").replace(LABEL, "com.example.broken");
        fs::write(agents.join("broken.plist"), broken).unwrap();
        fs::write(agents.join("damaged.plist"), "<plist>").unwrap();
        fs::write(agents.join("notes.txt"), "x").unwrap();
        let report = read(&home, &Control::default()).unwrap();
        let item = |name: &str| {
            let file = Some(agents.join(name));
            report.items.iter().find(|item| item.file == file)
        };
        let works = item("works.plist").unwrap();
        assert_eq!(works.title, LABEL);
        assert_eq!(works.signer, Signer::Apple);
        // Nobody loads the file, so launchd does not know it.
        assert_eq!(works.state, StartupState::NotLoaded);
        assert_eq!(works.problem, None);
        assert!(works.is_enabled);
        assert!(works.can_change());
        assert_eq!(
            item("broken.plist").unwrap().problem,
            Some(StartupProblem::MissingProgram("/missing/program".into()))
        );
        assert!(matches!(
            item("damaged.plist").unwrap().problem,
            Some(StartupProblem::Unreadable(_))
        ));
        assert_eq!(item("notes.txt"), None);
    }

    /// Creates an agent, and the script that answers for it.
    fn own_agent(home: &Path, agents: &Path) -> (Agent, Launchctl) {
        let file = agents.join("agent.plist");
        fs::write(&file, agent("/bin/ls")).unwrap();
        let launchctl = Launchctl::new(home);
        let agent = Agent::new(home, &launchctl.program(), LABEL, &file).unwrap();
        (agent, launchctl)
    }

    #[test]
    fn the_steps_connect_all_states() {
        use Step::{Enable, Load};

        assert_eq!(steps(ON, OFF), [Enable(false), Load(false)]);
        assert_eq!(steps(OFF, ON), [Enable(true), Load(true)]);
        assert_eq!(steps(WAITING_FOR_LOGIN, OFF), [Enable(false)]);
        assert_eq!(steps(OFF, WAITING_FOR_LOGIN), [Enable(true)]);
        assert_eq!(steps(LAST_SESSION, ON), [Enable(true)]);
        // launchd does not load a disabled agent.
        assert_eq!(
            steps(OFF, LAST_SESSION),
            [Enable(true), Load(true), Enable(false)]
        );
        assert!(steps(ON, ON).is_empty());
    }

    #[test]
    fn the_commands_name_the_own_agent() {
        let (_folder, home, agents) = home();
        let file = agents.join("agent.plist");
        fs::write(&file, agent("/bin/ls")).unwrap();
        let user = system::user_id();
        // The test only compares the commands. It does not run them.
        let agent = Agent::new(&home, LAUNCHCTL, LABEL, &file).unwrap();
        assert_eq!(
            agent.shown(ON, OFF),
            [
                format!("/bin/launchctl disable gui/{user}/{LABEL}"),
                format!("/bin/launchctl bootout gui/{user}/{LABEL}"),
            ]
        );
        assert_eq!(
            agent.shown(OFF, ON),
            [
                format!("/bin/launchctl enable gui/{user}/{LABEL}"),
                format!("/bin/launchctl bootstrap gui/{user} {}", file.display()),
            ]
        );
        assert!(matches!(
            Agent::new(&home, LAUNCHCTL, "com.example.other", &file),
            Err(Error::ChangedSinceScan(_))
        ));
    }

    #[test]
    fn an_agent_changes_its_state() {
        let (_folder, home, agents) = home();
        let (agent, launchctl) = own_agent(&home, &agents);
        assert_eq!(agent.status().unwrap(), WAITING_FOR_LOGIN);
        agent.change(WAITING_FOR_LOGIN, ON).unwrap();
        assert_eq!(agent.status().unwrap(), ON);
        agent.change(ON, OFF).unwrap();
        assert_eq!(agent.status().unwrap(), OFF);
        assert_eq!(launchctl.log(), ["bootstrap", "disable", "bootout"]);
    }

    #[test]
    fn a_label_of_another_file_stays_untouched() {
        let (_folder, home, agents) = home();
        let (agent, launchctl) = own_agent(&home, &agents);
        launchctl.load(Path::new("/Library/LaunchAgents/other.plist"));
        assert!(matches!(
            agent.status(),
            Err(Error::ForeignAgent { file, .. }) if file == "/Library/LaunchAgents/other.plist"
        ));
        let file = agents.join("apple.plist");
        let content = super::tests::agent("/bin/ls").replace(LABEL, "com.apple.Finder");
        fs::write(&file, content).unwrap();
        assert!(matches!(
            Agent::new(&home, &launchctl.program(), "com.apple.Finder", &file),
            Err(Error::AppleAgent(_))
        ));
        assert!(launchctl.log().is_empty());
    }

    #[test]
    fn a_program_that_ends_slowly_is_not_a_failure() {
        let (_folder, home, agents) = home();
        let (agent, launchctl) = own_agent(&home, &agents);
        launchctl.load(&agents.join("agent.plist"));
        launchctl.mark("slow");
        agent.change(ON, OFF).unwrap();
        assert_eq!(launchctl.status(), OFF);
    }

    #[test]
    fn an_agent_can_give_its_program_more_time() {
        let (_folder, home, agents) = home();
        let (_, launchctl) = own_agent(&home, &agents);
        let file = agents.join("agent.plist");
        let more_time = "<key>ExitTimeOut</key><integer>2</integer><key>RunAtLoad</key>";
        let content = agent("/bin/ls").replace("<key>RunAtLoad</key>", more_time);
        fs::write(&file, content).unwrap();
        let agent = Agent::new(&home, &launchctl.program(), LABEL, &file).unwrap();
        launchctl.load(&file);
        launchctl.mark("slower");
        agent.change(ON, OFF).unwrap();
        assert_eq!(launchctl.status(), OFF);
    }

    #[test]
    fn a_program_that_still_ends_is_not_in_its_earlier_state() {
        let (_folder, home, agents) = home();
        let (agent, launchctl) = own_agent(&home, &agents);
        launchctl.load(&agents.join("agent.plist"));
        launchctl.mark("slower");
        let error = agent.change(ON, OFF).unwrap_err();
        assert!(matches!(&error, Error::AgentUnclear { .. }), "{error}");
    }

    #[test]
    fn an_agent_that_does_not_stop_keeps_its_state() {
        let (_folder, home, agents) = home();
        let (agent, launchctl) = own_agent(&home, &agents);
        launchctl.load(&agents.join("agent.plist"));
        launchctl.mark("stuck");
        let error = agent.change(ON, OFF).unwrap_err();
        assert!(matches!(&error, Error::AgentStays { .. }));
        assert!(error.to_string().contains("Boot-out failed: 5"));
        // The agent also starts at the next login, as before.
        assert_eq!(launchctl.status(), ON);
        assert_eq!(launchctl.log(), ["disable", "bootout", "enable"]);
    }

    #[test]
    fn two_files_with_the_same_label_are_not_changeable() {
        let (_folder, home, agents) = home();
        for name in ["a.plist", "b.plist"] {
            fs::write(agents.join(name), agent("/bin/ls")).unwrap();
        }
        let report = read(&home, &Control::default()).unwrap();
        let own: Vec<_> = report
            .items
            .iter()
            .filter(|item| item.label.as_deref() == Some(LABEL))
            .collect();
        assert_eq!(own.len(), 2);
        for item in own {
            assert_eq!(item.state, StartupState::Unknown);
            assert!(matches!(item.problem, Some(StartupProblem::SharedLabel(_))));
            assert!(!item.can_change());
        }
    }

    #[test]
    fn a_foreign_file_stays_untouched() {
        let (_folder, home, agents) = home();
        let outside = home.join("agent.plist");
        fs::write(&outside, agent("/bin/ls")).unwrap();
        let link = agents.join("link.plist");
        symlink(&outside, &link).unwrap();
        fs::create_dir(agents.join("inner")).unwrap();
        let inner = agents.join("inner/agent.plist");
        fs::write(&inner, agent("/bin/ls")).unwrap();
        for file in [
            outside,
            link,
            inner,
            agents.join("../LaunchAgents/link.plist"),
        ] {
            assert!(
                matches!(
                    Agent::new(&home, LAUNCHCTL, LABEL, &file),
                    Err(Error::NotOwnAgent(_))
                ),
                "{}",
                file.display()
            );
        }
    }

    #[test]
    fn a_missing_database_means_no_login_items() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(read_login_items(folder.path()), None);
        fs::write(folder.path().join("BackgroundItems-v9.btm"), "x").unwrap();
        assert_eq!(read_login_items(folder.path()), None);
    }
}
