//! Performs all tasks and changes all hidden settings of the catalogs.
//!
//! The check deletes caches, print jobs, and snapshots, and it restarts parts of
//! macOS. It runs only on a temporary Mac of GitHub, in the workflow
//! `.github/workflows/catalog.yml`. On every other Mac, it changes nothing and
//! fails.
//!
//! The output is a table in Markdown. Each row contains the result of the commands,
//! and the effect that a program can read afterwards. The check fails if a command
//! fails, if an effect contradicts the catalog, or if an effect has no proof. The list
//! of exceptions in `tasks.rs` names the tasks that can stay without a proof.

mod process;
mod settings;
mod tasks;

use std::{env, process::ExitCode};

use pumice_macos::Engine;

/// The variables that permit the changes. GitHub sets the first one, and only the
/// workflow sets the second one.
const CONDITIONS: [&str; 2] = ["GITHUB_ACTIONS", "PUMICE_CHANGES_THE_MAC"];
const PERMITTED: &str = "true";

/// The permission to change this Mac. Each function that changes something needs a
/// reference to it.
struct TemporaryMac(());

impl TemporaryMac {
    /// Returns the permission if both variables have the value [`PERMITTED`].
    fn new(read: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let missing: Vec<&str> = CONDITIONS
            .into_iter()
            .filter(|name| read(name).as_deref() != Some(PERMITTED))
            .collect();
        if missing.is_empty() {
            Ok(Self(()))
        } else {
            Err(format!(
                "The check did nothing, because it changes the Mac. It needs the value `{PERMITTED}` in {}. Start the workflow catalog.yml on GitHub instead",
                missing.join(" and ")
            ))
        }
    }
}

/// What a program can read after a step.
#[derive(Debug, PartialEq, Eq)]
enum Effect {
    /// The Mac is in the state that the catalog describes.
    Confirmed(String),
    /// The state is not readable, or this Mac cannot show it.
    Unclear(String),
    /// The state contradicts the catalog, or a step before the check of the state
    /// failed.
    Missing(String),
}

/// The result for one entry of a catalog.
#[derive(Debug)]
struct Finding {
    title: &'static str,
    /// The end of the commands, or the reason of a failure.
    result: Result<String, String>,
    effect: Effect,
    /// The reason why the temporary Mac can leave the effect without a proof. `None`
    /// means that a missing proof is a failure.
    exception: Option<&'static str>,
}

impl Finding {
    fn has_failed(&self) -> bool {
        let is_proven = match self.effect {
            Effect::Confirmed(_) => true,
            Effect::Unclear(_) => self.exception.is_some(),
            Effect::Missing(_) => false,
        };
        self.result.is_err() || !is_proven
    }

    /// Returns the row of the table.
    fn row(&self) -> String {
        let result = match &self.result {
            Ok(text) => text.clone(),
            Err(reason) => format!("**Failed:** {reason}"),
        };
        let effect = match &self.effect {
            Effect::Confirmed(text) => format!("Confirmed: {text}"),
            Effect::Unclear(text) => match self.exception {
                Some(reason) => format!("Not confirmed: {text}\nPermitted: {reason}"),
                None => format!("**Not confirmed:** {text}"),
            },
            Effect::Missing(text) => format!("**Missing:** {text}"),
        };
        let cells = [self.title, &result, &effect].map(cell);
        format!("| {} |", cells.join(" | "))
    }
}

/// Returns a text that stays in one cell of a table.
fn cell(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let lines = lines.into_iter().filter(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join("<br>").replace('|', "\\|")
}

fn main() -> ExitCode {
    let mac = match TemporaryMac::new(|name| env::var(name).ok()) {
        Ok(mac) => mac,
        Err(reason) => {
            eprintln!("{reason}.");
            return ExitCode::FAILURE;
        }
    };
    match check(&mac) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(failures) => {
            eprintln!("{failures} entries failed.");
            ExitCode::FAILURE
        }
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}

/// Checks both catalogs, and returns the number of failures.
fn check(mac: &TemporaryMac) -> Result<usize, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let engine = Engine::new(folder.path()).map_err(|error| error.to_string())?;
    let mut failures = 0;
    let mut report = |finding: Finding| {
        println!("{}", finding.row());
        failures += usize::from(finding.has_failed());
    };
    // Some tasks delete databases that the apps need, so the settings come first.
    println!("## Hidden settings\n\n| Setting | Values | After a restart |\n| --- | --- | --- |");
    settings::check(mac, &engine, &mut report);
    println!("\n## Tasks\n\n| Task | Commands | Effect |\n| --- | --- | --- |");
    tasks::check(mac, &engine, &mut report);
    Ok(failures)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_without_both_variables_stays_unchanged() {
        let result = |set: &[(&str, &str)]| {
            TemporaryMac::new(|name| {
                let value = set.iter().find(|(other, _)| *other == name);
                value.map(|(_, value)| (*value).to_owned())
            })
        };
        let github = ("GITHUB_ACTIONS", "true");
        let own = ("PUMICE_CHANGES_THE_MAC", "true");
        for set in [
            &[][..],
            &[github],
            &[own],
            &[github, ("PUMICE_CHANGES_THE_MAC", "false")],
            &[github, ("PUMICE_CHANGES_THE_MAC", "")],
            &[("GITHUB_ACTIONS", "false"), own],
        ] {
            let reason = result(set).err().expect("the Mac is not temporary");
            assert!(reason.starts_with("The check did nothing"), "{reason}");
        }
        assert!(result(&[github, own]).is_ok());
    }

    fn finding(effect: Effect, exception: Option<&'static str>) -> Finding {
        Finding {
            title: "Test",
            result: Ok("Exit code 0".to_owned()),
            effect,
            exception,
        }
    }

    #[test]
    fn a_row_has_three_cells() {
        let unclear = || Effect::Unclear("The commands failed".to_owned());
        let failed = Finding {
            result: Err("one | two\n\n  three".to_owned()),
            ..finding(unclear(), None)
        };
        assert!(failed.has_failed());
        assert_eq!(
            failed.row(),
            "| Test | **Failed:** one \\| two<br>three | **Not confirmed:** The commands failed |"
        );
        assert_eq!(
            finding(unclear(), Some("reason")).row(),
            "| Test | Exit code 0 | Not confirmed: The commands failed<br>Permitted: reason |"
        );
    }

    #[test]
    fn an_effect_without_a_proof_is_a_failure() {
        let has_failed = |effect, exception| finding(effect, exception).has_failed();
        assert!(!has_failed(Effect::Confirmed(String::new()), None));
        assert!(has_failed(Effect::Unclear(String::new()), None));
        assert!(has_failed(Effect::Missing(String::new()), None));
        assert!(!has_failed(Effect::Unclear(String::new()), Some("reason")));
        assert!(has_failed(Effect::Missing(String::new()), Some("reason")));
    }
}
