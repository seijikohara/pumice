//! The texts for the properties of a startup item.

use std::time::Duration;

use pumice_core::{Owner, Signer, StartupItem, StartupKind, StartupProblem, StartupState, Trigger};

use crate::format;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// Returns the name of a group of items.
pub fn group(kind: StartupKind, owner: Owner) -> &'static str {
    match (kind, owner) {
        (StartupKind::LoginItem, _) => "Login items",
        (StartupKind::Agent, Owner::User) => "Your agents",
        (StartupKind::Agent, Owner::AllUsers) => "Agents of all users",
        (StartupKind::Daemon, _) => "Daemons",
    }
}

/// Returns a short name of the signer for a column.
pub fn signer(signer: &Signer) -> String {
    match signer {
        Signer::Apple => "Apple".to_owned(),
        Signer::Developer { name, .. } => name.clone(),
        Signer::AdHoc => "No identity".to_owned(),
        Signer::Unsigned => "Not signed".to_owned(),
        Signer::Unknown => "Not available".to_owned(),
    }
}

/// Returns the events that start the program. The first one starts a sentence.
pub fn triggers(item: &StartupItem) -> String {
    let texts: Vec<String> = item
        .triggers
        .iter()
        .map(|trigger| match trigger {
            Trigger::Start if item.kind == StartupKind::Daemon => {
                "at the start of the Mac".to_owned()
            }
            Trigger::Start => "at login".to_owned(),
            Trigger::Always => "again after each end".to_owned(),
            Trigger::Interval(time) => interval(*time),
            Trigger::Calendar => "at fixed times".to_owned(),
            Trigger::FileChange => "after a file change".to_owned(),
            Trigger::Demand => "on request".to_owned(),
        })
        .collect();
    let text = texts.join(", ");
    let mut letters = text.chars();
    letters.next().map_or_else(
        || "Never".to_owned(),
        |first| first.to_uppercase().chain(letters).collect(),
    )
}

fn interval(time: Duration) -> String {
    let seconds = time.as_secs();
    let (unit, noun) = [(DAY, "day"), (HOUR, "hour"), (MINUTE, "minute")]
        .into_iter()
        .find(|(unit, _)| seconds >= *unit && seconds.is_multiple_of(*unit))
        .unwrap_or((1, "second"));
    match seconds / unit {
        1 => format!("every {noun}"),
        number => format!("every {}", format::count(number as usize, noun)),
    }
}

/// Returns what the item does at the moment.
pub fn state(item: &StartupItem) -> &'static str {
    match (item.state, item.kind) {
        (StartupState::Running { .. }, _) => "Running",
        (StartupState::Waiting, StartupKind::LoginItem) => "On",
        (StartupState::Waiting, _) => "Waiting",
        (StartupState::Disabled, _) => "Off",
        (StartupState::NotLoaded, _) => "Not loaded",
        (StartupState::Unknown, _) => "Not available",
    }
}

/// Explains the state, and what happens at the next login. The switch shows only the
/// next login.
pub fn long_state(item: &StartupItem) -> String {
    let state = match item.state {
        StartupState::Running { pid } => format!("Running as process {pid}"),
        _ => state(item).to_owned(),
    };
    if item.kind != StartupKind::Agent {
        return state;
    }
    match (item.state, item.is_enabled) {
        (StartupState::NotLoaded, true) => {
            format!("{state}. macOS loads the agent at the next login.")
        }
        (StartupState::Running { .. } | StartupState::Waiting, false) => {
            format!("{state}. macOS does not load the agent at the next login.")
        }
        _ => state,
    }
}

/// Returns whether macOS starts the program at the next login.
pub fn is_on(item: &StartupItem) -> bool {
    item.is_enabled
}

/// Returns the short reason why an item cannot work.
pub fn short_problem(problem: &StartupProblem) -> &'static str {
    match problem {
        StartupProblem::MissingProgram(_) => "The program does not exist",
        StartupProblem::NoLabel => "The file has no label",
        StartupProblem::NoProgram => "The file names no program",
        StartupProblem::Unreadable(_) => "macOS cannot read the file",
        StartupProblem::SharedLabel(_) => "Another file has the same label",
    }
}

/// Explains why an item cannot work.
pub fn problem(problem: &StartupProblem) -> String {
    match problem {
        StartupProblem::MissingProgram(program) => {
            format!("{} does not exist", format::path(program))
        }
        StartupProblem::NoLabel => "The file has no label, so macOS ignores it".to_owned(),
        StartupProblem::NoProgram => "The file names no program".to_owned(),
        StartupProblem::Unreadable(reason) => {
            format!(
                "macOS cannot read the file: {}",
                reason.trim_end_matches('.')
            )
        }
        StartupProblem::SharedLabel(file) => format!(
            "{} has the same label, so macOS uses only one of the files",
            format::path(file)
        ),
    }
}

/// Explains why Pumice has no switch for an item, or returns `None`.
pub fn lock(item: &StartupItem) -> Option<&'static str> {
    if item.can_change() {
        // A start of a broken item always fails.
        return (item.problem.is_some() && !is_on(item)).then_some(
            "Pumice cannot start this item, because it is broken. You can move its file to the Trash in the Finder.",
        );
    }
    if let (StartupKind::Agent, Owner::User, Some(_)) = (item.kind, item.owner, &item.label) {
        return Some(
            if matches!(item.problem, Some(StartupProblem::SharedLabel(_))) {
                "Pumice cannot change this item, because the change would affect the other file, too."
            } else {
                "Pumice cannot change this item, because its label belongs to macOS."
            },
        );
    }
    Some(match (item.kind, item.owner) {
        (StartupKind::LoginItem, _) => {
            "macOS controls the login items. You can remove them in the Login Items settings."
        }
        (StartupKind::Agent, Owner::User) => {
            "The file has no label, so no command can start or stop it."
        }
        (StartupKind::Agent, Owner::AllUsers) | (StartupKind::Daemon, _) => {
            "The item belongs to all users. Turn it off in the Login Items settings, or in the app that installed it."
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(state: StartupState, is_enabled: bool) -> StartupItem {
        StartupItem {
            kind: StartupKind::Agent,
            owner: Owner::User,
            title: "sync".to_owned(),
            label: Some("com.example.sync".to_owned()),
            file: None,
            program: None,
            arguments: Vec::new(),
            signer: Signer::Unknown,
            triggers: Vec::new(),
            state,
            is_enabled,
            problem: None,
        }
    }

    #[test]
    fn the_switch_shows_the_next_login() {
        let not_loaded = agent(StartupState::NotLoaded, true);
        assert!(is_on(&not_loaded));
        assert_eq!(
            long_state(&not_loaded),
            "Not loaded. macOS loads the agent at the next login."
        );
        let running = agent(StartupState::Running { pid: 7 }, false);
        assert!(!is_on(&running));
        assert_eq!(
            long_state(&running),
            "Running as process 7. macOS does not load the agent at the next login."
        );
        assert_eq!(long_state(&agent(StartupState::Disabled, false)), "Off");
    }

    #[test]
    fn a_broken_agent_can_stop_but_not_start() {
        let broken = |is_enabled| StartupItem {
            problem: Some(StartupProblem::MissingProgram("/gone".into())),
            ..agent(StartupState::NotLoaded, is_enabled)
        };
        assert_eq!(lock(&broken(true)), None);
        assert!(lock(&broken(false)).unwrap().contains("broken"));
    }

    #[test]
    fn an_agent_with_the_label_of_another_file_has_a_reason() {
        let shared = StartupItem {
            problem: Some(StartupProblem::SharedLabel("/Library/a.plist".into())),
            ..agent(StartupState::Unknown, true)
        };
        assert!(lock(&shared).unwrap().contains("the other file"));
        let apple = StartupItem {
            label: Some("com.apple.Finder".to_owned()),
            ..agent(StartupState::Unknown, true)
        };
        assert!(lock(&apple).unwrap().contains("belongs to macOS"));
        assert_eq!(lock(&agent(StartupState::Waiting, true)), None);
    }

    #[test]
    fn an_interval_uses_the_largest_complete_unit() {
        let text = |seconds| interval(Duration::from_secs(seconds));
        assert_eq!(text(45), "every 45 seconds");
        assert_eq!(text(MINUTE), "every minute");
        assert_eq!(text(90 * MINUTE), "every 90 minutes");
        assert_eq!(text(6 * HOUR), "every 6 hours");
        assert_eq!(text(DAY), "every day");
    }
}
