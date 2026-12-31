//! Runs the commands that prepare and read the state of the temporary Mac.

use std::{
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use pumice_core::{Control, display_command};

const SUDO: &str = "/usr/bin/sudo";
/// The time that a command can take. A program without an answer must not use the
/// whole time of the job.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
/// The time that macOS can need to start a program again.
const START_TIMEOUT: Duration = Duration::from_secs(30);
/// The time between two checks of the running programs.
const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// Runs a command, and returns both of its outputs.
pub fn run(program: &str, arguments: &[&str]) -> Result<String, String> {
    run_within(COMMAND_TIMEOUT, program, arguments)
}

/// Runs a command that can need another time than [`COMMAND_TIMEOUT`].
pub fn run_within(limit: Duration, program: &str, arguments: &[&str]) -> Result<String, String> {
    let shown = display_command(program, arguments);
    let child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("`{shown}` did not start. {error}"))?;
    let id = child.id().to_string();
    let (sender, output) = mpsc::channel();
    thread::spawn(move || sender.send(child.wait_with_output()));
    let output = match output.recv_timeout(limit) {
        Ok(output) => output.map_err(|error| format!("`{shown}` has no output. {error}"))?,
        Err(_) => {
            let seconds = limit.as_secs();
            // The command of an administrator refuses the signal. The job ends it.
            let ended = Command::new("/bin/kill").args(["-KILL", &id]).status();
            return Err(format!(
                "`{shown}` did not end in {seconds} seconds. Its end: {ended:?}"
            ));
        }
    };
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    if output.status.success() {
        Ok(text)
    } else {
        Err(format!("`{shown}` ended with {}. {text}", output.status))
    }
}

/// Runs a command as an administrator. The command fails if it needs a password.
pub fn run_as_administrator(program: &str, arguments: &[&str]) -> Result<String, String> {
    run(SUDO, &administrator_arguments(program, arguments))
}

pub fn administrator_arguments<'a>(program: &'a str, arguments: &[&'a str]) -> Vec<&'a str> {
    [&["-n", program], arguments].concat()
}

/// Returns a control that cancels a function of the engine after the time limit.
pub fn control() -> Control {
    let control = Control::default();
    let late = control.clone();
    thread::spawn(move || {
        thread::sleep(COMMAND_TIMEOUT);
        late.cancel();
    });
    control
}

/// Returns the numbers of the running programs with the name.
pub fn processes(name: &str) -> Vec<String> {
    // `pgrep` fails if no program has the name.
    let output = run("/usr/bin/pgrep", &["-x", name]).unwrap_or_default();
    output.lines().map(str::to_owned).collect()
}

/// Reads a state until it is the expected one, or until the time ends. Returns the last
/// state.
pub fn wait_until<T>(
    read: impl Fn() -> Result<T, String>,
    is_expected: impl Fn(&T) -> bool,
) -> Result<T, String> {
    let end = Instant::now() + START_TIMEOUT;
    loop {
        let state = read();
        if state.as_ref().is_ok_and(&is_expected) || Instant::now() > end {
            return state;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Waits until a program runs that did not run before. Returns its number.
pub fn wait_for_start(name: &str, before: &[String]) -> Option<String> {
    let end = Instant::now() + START_TIMEOUT;
    loop {
        let started = processes(name).into_iter().find(|id| !before.contains(id));
        if started.is_some() || Instant::now() > end {
            return started;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

#[cfg(test)]
mod tests {
    use pumice_core::TASKS;

    use super::*;

    #[test]
    fn the_administrator_runs_the_commands_that_the_app_shows() {
        for task in TASKS.iter().filter(|task| task.needs_administrator) {
            let commands: Vec<String> = task
                .commands
                .iter()
                .map(|command| {
                    let arguments = administrator_arguments(command.program, command.arguments);
                    // The option prevents a question for the password.
                    assert_eq!(arguments[0], "-n");
                    display_command("sudo", &arguments[1..])
                })
                .collect();
            assert_eq!(commands, task.shown_commands());
        }
    }

    #[test]
    fn a_failed_command_has_its_code_and_its_output() {
        assert_eq!(run("/bin/echo", &["one"]).unwrap(), "one\n");
        let error = run("/bin/sh", &["-c", "echo reason >&2; exit 3"]).unwrap_err();
        assert!(error.contains("exit status: 3. reason"), "{error}");
        assert!(run("/usr/bin/missing", &[]).is_err());
    }

    #[test]
    fn a_running_program_has_a_number() {
        assert!(!processes("mDNSResponder").is_empty());
        assert!(processes("pumice-has-no-such-program").is_empty());
    }
}
