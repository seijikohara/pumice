//! Runs commands, also with the rights of an administrator.

use std::{
    env,
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, Read as _},
    mem,
    os::{
        fd::OwnedFd,
        unix::process::{CommandExt as _, ExitStatusExt as _},
    },
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use pumice_core::{Control, Error, FixedCommand, Task, display_command};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::retry_on_intr,
};

const OSASCRIPT: &str = "/usr/bin/osascript";
/// The number that AppleScript reports if the user closes the password window.
const USER_CANCELED: &str = "(-128)";
/// The time between two checks of a running command.
const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// The time that a command gets to end after the cancellation.
const END_TIMEOUT: Duration = Duration::from_secs(3);
/// The time that a helper can keep the output open after the command ended.
const OUTPUT_TIMEOUT: Duration = Duration::from_secs(2);
/// The number of bytes that one reading accepts. A pipe of macOS contains no more.
const PART_LENGTH: usize = 64 * 1024;

/// The search path if the login shell reports none.
const DEFAULT_SEARCH_PATH: &str = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";
const DEFAULT_SHELL: &str = "/bin/zsh";
/// Encloses the search path in the output of the login shell. The configuration
/// files of the shell can print other texts.
const MARKER: &str = "__PUMICE_PATH__";
/// The time that the configuration files of the login shell can take.
const SHELL_TIMEOUT: Duration = Duration::from_secs(5);

/// One run of a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Invocation {
    program: PathBuf,
    arguments: Vec<String>,
    /// The command as the user would write it in a terminal.
    shown: String,
    search_path: Option<OsString>,
    /// The task that the command performs. The output of some tasks contains a failure
    /// that the exit code does not show.
    task: Option<&'static Task>,
    /// The time that a helper can keep the output open after the command ended.
    output_timeout: Duration,
}

impl Invocation {
    pub fn new<S: AsRef<str>>(program: &str, arguments: &[S]) -> Self {
        Self {
            program: program.into(),
            arguments: arguments
                .iter()
                .map(|argument| argument.as_ref().to_owned())
                .collect(),
            shown: display_command(program, arguments),
            search_path: None,
            task: None,
            output_timeout: OUTPUT_TIMEOUT,
        }
    }

    /// Finds a developer tool in the search path. The tool gets the same path,
    /// because many tools start others.
    pub fn tool(command: &FixedCommand, search_path: &OsStr) -> Result<Self, Error> {
        let program = env::split_paths(search_path)
            .filter(|folder| folder.is_absolute())
            .map(|folder| folder.join(command.program))
            .find(|program| program.is_file())
            .ok_or_else(|| Error::NoTool(command.program.to_owned()))?;
        Ok(Self {
            program,
            search_path: Some(search_path.to_owned()),
            ..Self::new(command.program, command.arguments)
        })
    }

    /// Asks macOS for the password of an administrator, and runs all commands of
    /// a task with one question.
    ///
    /// The function accepts only a task, so the text of the script consists of
    /// constants.
    fn as_administrator(task: &'static Task) -> Self {
        Self {
            shown: task.shown_commands().join(" && "),
            task: Some(task),
            ..Self::new(OSASCRIPT, &["-e".to_owned(), administrator_script(task)])
        }
    }

    /// Returns the runs that perform a task.
    pub fn for_task(task: &'static Task) -> Vec<Self> {
        if task.needs_administrator {
            vec![Self::as_administrator(task)]
        } else {
            task.commands
                .iter()
                .map(|command| Self {
                    task: Some(task),
                    ..Self::new(command.program, command.arguments)
                })
                .collect()
        }
    }

    /// Returns the command as the user would write it in a terminal.
    pub fn shown(&self) -> &str {
        &self.shown
    }

    /// Runs the command, and reports each line of its output. Returns the whole
    /// output.
    pub fn run(&self, control: &Control, on_line: &mut dyn FnMut(&str)) -> Result<String, Error> {
        if control.is_canceled() {
            return Err(Error::Canceled);
        }
        log::info!("{}", self.shown);
        let mut child = self.command().spawn().map_err(Error::at(&self.program))?;
        let mut outputs = Outputs::new([
            child.stdout.take().expect("piped").into(),
            child.stderr.take().expect("piped").into(),
        ]);
        let mut output = String::new();
        // The status of the command, and the time at which the waiting for helpers ends.
        let mut ended: Option<(ExitStatus, Instant)> = None;
        while outputs.are_open() {
            // The check comes before the reading. After the end of the command, one reading
            // therefore returns its complete rest, even if the time is over.
            if ended.is_none() {
                ended = child
                    .try_wait()
                    .map_err(Error::at(&self.program))?
                    .map(|status| (status, Instant::now() + self.output_timeout));
            }
            let timeout = ended.map_or(POLL_INTERVAL, |(_, deadline)| {
                POLL_INTERVAL.min(deadline.saturating_duration_since(Instant::now()))
            });
            let mut lines = match outputs.read(timeout) {
                Ok(lines) => lines,
                Err(error) => {
                    // Without a reader, the command can wait forever to write its output.
                    drop(outputs);
                    end_group(&mut child);
                    return Err(Error::at(&self.program)(error));
                }
            };
            let is_over = ended.is_some_and(|(_, deadline)| Instant::now() >= deadline);
            if is_over {
                lines.extend(outputs.take_rest());
            }
            for line in lines {
                on_line(&line);
                output.push_str(&line);
                output.push('\n');
                if control.is_canceled() {
                    break;
                }
            }
            if control.is_canceled() {
                drop(outputs);
                end_group(&mut child);
                return Err(Error::Canceled);
            }
            if is_over {
                break;
            }
        }
        let status = match ended {
            Some((status, _)) => status,
            // The output ended, so the command ends at once or without output.
            None => wait(&mut child, control).map_err(Error::at(&self.program))?,
        };
        if control.is_canceled() {
            return Err(Error::Canceled);
        }
        self.check(status, &output)?;
        match self.task.and_then(|task| task.reported_failure(&output)) {
            Some(_) => Err(self.failure(output.trim().to_owned())),
            None => Ok(output),
        }
    }

    /// Runs a command that only reads, and returns its standard output.
    pub fn read(&self) -> Result<Vec<u8>, Error> {
        let output = self.command().output().map_err(Error::at(&self.program))?;
        self.check(output.status, &String::from_utf8_lossy(&output.stderr))?;
        Ok(output.stdout)
    }

    /// Runs a command that only reads. Returns whether it succeeded, and both of
    /// its outputs.
    pub fn answer(&self) -> Result<(bool, String), Error> {
        let output = self.command().output().map_err(Error::at(&self.program))?;
        let text = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        Ok((output.status.success(), text))
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command
            .args(&self.arguments)
            // This crate reads some messages, and the history keeps all of them.
            .env("LANG", "en_US.UTF-8")
            .env("LC_ALL", "en_US.UTF-8")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // A canceled command must end together with its helpers.
            .process_group(0);
        if let Some(search_path) = &self.search_path {
            command.env("PATH", search_path);
        }
        command
    }

    fn check(&self, status: ExitStatus, output: &str) -> Result<(), Error> {
        if status.success() {
            return Ok(());
        }
        if self.program == Path::new(OSASCRIPT) && output.contains(USER_CANCELED) {
            return Err(Error::NotAuthorized);
        }
        let message = match (output.trim(), status.code(), status.signal()) {
            ("", Some(code), _) => format!("It ended with the code {code} and no explanation"),
            ("", None, signal) => format!("The signal {} ended it", signal.unwrap_or(0)),
            (text, ..) => text.to_owned(),
        };
        Err(self.failure(message))
    }

    fn failure(&self, message: String) -> Error {
        Error::Command {
            command: self.shown.clone(),
            message,
        }
    }
}

/// Returns an AppleScript that runs the commands of a task as an administrator.
fn administrator_script(task: &'static Task) -> String {
    let commands: Vec<String> = task.commands.iter().map(FixedCommand::display).collect();
    format!(
        "do shell script {} with prompt {} with administrator privileges without altering line endings",
        script_text(&commands.join(" && ")),
        script_text(&format!(
            "Pumice wants to perform the task \"{}\".",
            task.title
        )),
    )
}

/// Returns a text literal of AppleScript.
fn script_text(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', r"\\").replace('"', "\\\""))
}

/// An output of a command.
struct Source {
    pipe: OwnedFd,
    /// The start of a line that has no end yet.
    line: Vec<u8>,
    is_open: bool,
}

impl Source {
    /// Adds a part of the output, and returns the lines that it completes.
    fn add(&mut self, part: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        for piece in part.split_inclusive(|byte| *byte == b'\n') {
            self.line.extend_from_slice(piece);
            if piece.ends_with(b"\n") {
                lines.extend(self.take_line());
            }
        }
        lines
    }

    /// Returns the collected bytes as text. A carriage return also ends a line, because
    /// tools use it for their progress.
    fn take_line(&mut self) -> Vec<String> {
        let line = mem::take(&mut self.line);
        if line.is_empty() {
            return Vec::new();
        }
        String::from_utf8_lossy(&line)
            .trim_end_matches(['\n', '\r'])
            .split('\r')
            .map(str::to_owned)
            .collect()
    }
}

/// The outputs of a command that have no end yet. A helper in the background can keep
/// them open for any time.
struct Outputs {
    sources: Vec<Source>,
    buffer: Vec<u8>,
}

impl Outputs {
    fn new(pipes: impl IntoIterator<Item = OwnedFd>) -> Self {
        let sources = pipes.into_iter().map(|pipe| Source {
            pipe,
            line: Vec::new(),
            is_open: true,
        });
        Self {
            sources: sources.collect(),
            buffer: vec![0; PART_LENGTH],
        }
    }

    fn are_open(&self) -> bool {
        !self.sources.is_empty()
    }

    /// Waits for a part or for the end of an output, and reads everything that the outputs
    /// contain. Returns the lines that are complete.
    fn read(&mut self, timeout: Duration) -> io::Result<Vec<String>> {
        let timeout = Timespec::try_from(timeout).map_err(io::Error::other)?;
        let sources = self.sources.iter();
        let mut states: Vec<_> = sources
            .map(|source| PollFd::new(&source.pipe, PollFlags::IN))
            .collect();
        retry_on_intr(|| poll(&mut states, Some(&timeout)))?;
        let states: Vec<_> = states.iter().map(PollFd::revents).collect();
        let mut lines = Vec::new();
        for (source, state) in self.sources.iter_mut().zip(states) {
            if state.is_empty() {
                continue;
            }
            match retry_on_intr(|| rustix::io::read(&source.pipe, &mut self.buffer[..]))? {
                0 => {
                    source.is_open = false;
                    lines.extend(source.take_line());
                }
                length => lines.extend(source.add(&self.buffer[..length])),
            }
        }
        self.sources.retain(|source| source.is_open);
        Ok(lines)
    }

    /// Returns the last lines of the open outputs, although the lines have no end.
    fn take_rest(&mut self) -> Vec<String> {
        self.sources
            .iter_mut()
            .flat_map(Source::take_line)
            .collect()
    }
}

impl Drop for Outputs {
    /// Reads the rest in the background, although nobody needs it. A process would end with
    /// an error if it writes to a closed pipe, and it would wait if the pipe is full.
    fn drop(&mut self) {
        for source in self.sources.drain(..) {
            thread::spawn(move || io::copy(&mut File::from(source.pipe), &mut io::sink()));
        }
    }
}

/// Waits for the end of a command. A cancellation ends the command.
fn wait(child: &mut Child, control: &Control) -> io::Result<ExitStatus> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if control.is_canceled() {
            end_group(child);
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Ends a command and the helpers that it started.
///
/// The processes can print until their end, and a full pipe would stop them. The caller
/// therefore drops the [`Outputs`] first.
fn end_group(child: &mut Child) {
    let group = format!("-{}", child.id());
    let send = |signal: &str| {
        // The standard library ends only the process itself.
        let result = Command::new("/bin/kill")
            .args([signal, "--", &group])
            .stderr(Stdio::null())
            .status();
        if let Err(error) = result {
            log::warn!("Cannot end a canceled command: {error}");
        }
    };
    send("-TERM");
    let deadline = Instant::now() + END_TIMEOUT;
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() > deadline {
            send("-KILL");
            if let Err(error) = child.wait() {
                log::warn!("Cannot wait for a canceled command: {error}");
            }
            return;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Returns the search path of a terminal. macOS starts an app with a shorter one.
pub(crate) fn terminal_search_path() -> OsString {
    let shell = env::var_os("SHELL").unwrap_or_else(|| DEFAULT_SHELL.into());
    login_search_path(&shell).unwrap_or_else(|| DEFAULT_SEARCH_PATH.into())
}

fn login_search_path(shell: &OsStr) -> Option<OsString> {
    let mut child = Command::new(shell)
        .args(["-l", "-i", "-c"])
        // The syntax also works in fish.
        .arg(format!("printf '%s%s%s' {MARKER} \"$PATH\" {MARKER}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    let mut source = child.stdout.take()?;
    let (sender, output) = mpsc::channel();
    thread::spawn(move || {
        let mut content = Vec::new();
        if let Err(error) = source.read_to_end(&mut content) {
            log::warn!("Cannot read the output of the login shell: {error}");
        }
        // The receiver is gone if the shell took too long.
        let _ = sender.send(content);
    });
    let output = output.recv_timeout(SHELL_TIMEOUT);
    end_group(&mut child);
    let output = output
        .inspect_err(|_| log::warn!("The login shell does not report its search path"))
        .ok()?;
    let text = String::from_utf8_lossy(&output);
    let search_path = text.split(MARKER).nth(1)?;
    (!search_path.is_empty()).then(|| search_path.into())
}

#[cfg(test)]
mod tests {
    use std::{fs, io::Write as _, net::Shutdown, os::unix::net::UnixStream};

    use pumice_core::{TASKS, TaskId};

    use super::*;

    fn run(program: &str, arguments: &[&str]) -> Result<String, Error> {
        Invocation::new(program, arguments).run(&Control::default(), &mut |_| {})
    }

    #[test]
    fn the_lines_arrive_in_order() {
        let mut lines = Vec::new();
        let output = Invocation::new("/bin/sh", &["-c", "echo one; printf 'a\\rb\\n'; echo two"])
            .run(&Control::default(), &mut |line| lines.push(line.to_owned()))
            .unwrap();
        assert_eq!(lines, ["one", "a", "b", "two"]);
        assert_eq!(output, "one\na\nb\ntwo\n");
    }

    #[test]
    fn a_slow_receiver_gets_all_lines() {
        let mut lines = Vec::new();
        let output = Invocation::new("/bin/sh", &["-c", "echo one; echo two; echo three"])
            .run(&Control::default(), &mut |line| {
                // The command ends during the first pause. The time for the helpers is
                // over after the second pause.
                if lines.len() < 2 {
                    thread::sleep(OUTPUT_TIMEOUT + POLL_INTERVAL);
                }
                lines.push(line.to_owned());
            })
            .unwrap();
        assert_eq!(lines, ["one", "two", "three"]);
        assert_eq!(output, "one\ntwo\nthree\n");
    }

    /// A busy Mac can have no time for the app until the command ends. Both pipes then
    /// contain as much as possible, and a helper hides the end of the outputs.
    #[test]
    fn the_output_is_complete_after_the_end_of_the_command() {
        let folder = tempfile::tempdir().unwrap();
        let [received, ended] = ["received", "ended"].map(|name| folder.path().join(name));
        let count = PART_LENGTH / "output\n".len();
        let script = format!(
            "cd '{}'; sleep 20 & echo start; \
             for i in $(seq 1000); do test -e received && break; sleep 0.01; done; \
             yes output | head -n {count}; yes errors | head -n {count} >&2; touch ended",
            folder.path().display()
        );
        let invocation = Invocation {
            output_timeout: Duration::ZERO,
            ..Invocation::new("/bin/sh", &["-c", &script])
        };
        let mut lines = Vec::new();
        let output = invocation
            .run(&Control::default(), &mut |line| {
                if lines.is_empty() {
                    fs::write(&received, "").unwrap();
                    let deadline = Instant::now() + Duration::from_secs(5);
                    while !ended.exists() && Instant::now() < deadline {
                        thread::sleep(POLL_INTERVAL);
                    }
                    // The command ends shortly after the file appears.
                    thread::sleep(Duration::from_secs(1));
                }
                lines.push(line.to_owned());
            })
            .unwrap();
        let count_of = |text: &str| lines.iter().filter(|line| *line == text).count();
        assert_eq!(
            [count_of("start"), count_of("output"), count_of("errors")],
            [1, count, count]
        );
        assert_eq!(lines.len(), 1 + 2 * count);
        assert_eq!(output.lines().count(), lines.len());
    }

    #[test]
    fn a_helper_does_not_hide_a_last_line_without_an_end() {
        let invocation = Invocation {
            output_timeout: Duration::ZERO,
            ..Invocation::new("/bin/sh", &["-c", "sleep 10 & echo one; printf two"])
        };
        let mut lines = Vec::new();
        let output = invocation
            .run(&Control::default(), &mut |line| lines.push(line.to_owned()))
            .unwrap();
        assert_eq!(lines, ["one", "two"]);
        assert_eq!(output, "one\ntwo\n");
    }

    #[test]
    fn a_failure_contains_the_explanation() {
        let error = run("/bin/sh", &["-c", "echo reason >&2; exit 3"]).unwrap_err();
        assert_eq!(
            error.to_string(),
            "`/bin/sh -c 'echo reason >&2; exit 3'` failed. reason"
        );
        let silent = run("/usr/bin/false", &[]).unwrap_err().to_string();
        assert!(silent.contains("the code 1"), "{silent}");
        assert!(matches!(
            run("/usr/bin/missing", &[]),
            Err(Error::File { .. })
        ));
    }

    #[test]
    fn a_failure_of_mdutil_has_the_code_of_a_success() {
        let run = |id: TaskId, output: &str| {
            let task = Invocation::for_task(id.task()).remove(0);
            let echo = Invocation {
                program: "/bin/echo".into(),
                arguments: vec![output.to_owned()],
                ..task
            };
            echo.run(&Control::default(), &mut |_| {})
        };
        let failure =
            "/:\n\tError: Index is already changing state.  Please try again in a moment.";
        for id in [TaskId::RebuildSpotlightIndex, TaskId::ShowSpotlightStatus] {
            let error = run(id, failure).unwrap_err().to_string();
            assert!(
                error.contains("mdutil") && error.contains("try again"),
                "{error}"
            );
            assert!(run(id, "/:\n\tIndexing enabled. ").is_ok());
            // The user can give a disk each name.
            assert!(run(id, "/Volumes/Error: disk:\n\tIndexing enabled. ").is_ok());
        }
        // The other tools report a failure with their exit code.
        assert!(run(TaskId::ListPrintJobs, failure).is_ok());
    }

    #[test]
    fn a_canceled_command_ends_with_its_helpers() {
        let control = Control::default();
        let folder = tempfile::tempdir().unwrap();
        let mark = folder.path().join("mark");
        let script = format!("(sleep 2; touch '{}') & echo started; wait", mark.display());
        let start = Instant::now();
        let result = Invocation::new("/bin/sh", &["-c", &script]).run(&control, &mut |_| {
            control.cancel();
        });
        assert!(matches!(result, Err(Error::Canceled)), "{result:?}");
        assert!(start.elapsed() < Duration::from_secs(2));
        thread::sleep(Duration::from_millis(2500));
        assert!(!mark.exists(), "the helper continued");
    }

    #[test]
    fn a_canceled_command_can_print_until_its_end() {
        let control = Control::default();
        let folder = tempfile::tempdir().unwrap();
        let cleaned = folder.path().join("cleaned");
        // The command prints more than a pipe contains after the signal to end.
        let script = format!(
            "trap 'head -c {} /dev/zero; touch \"{}\"; exit' TERM; \
             echo started; sleep 20 & wait",
            3 * PART_LENGTH,
            cleaned.display()
        );
        let result = Invocation::new("/bin/sh", &["-c", &script]).run(&control, &mut |_| {
            control.cancel();
        });
        assert!(matches!(result, Err(Error::Canceled)), "{result:?}");
        assert!(cleaned.exists(), "a full pipe stopped the command");
    }

    #[test]
    fn no_line_arrives_after_the_cancellation() {
        let control = Control::default();
        let mut lines = Vec::new();
        let result = Invocation::new("/bin/sh", &["-c", "printf 'one\\ntwo\\n'"]).run(
            &control,
            &mut |line| {
                lines.push(line.to_owned());
                control.cancel();
            },
        );
        assert!(matches!(result, Err(Error::Canceled)), "{result:?}");
        assert_eq!(lines, ["one"]);
    }

    #[test]
    fn a_process_can_write_after_nobody_needs_its_output() {
        let (pipe, mut writer) = io::pipe().unwrap();
        drop(Outputs::new([pipe.into()]));
        writer.write_all(&vec![0; 3 * PART_LENGTH]).unwrap();
    }

    #[test]
    fn a_reading_keeps_the_start_of_a_line() {
        // A command of another test can inherit a writer and keep it open. The shutdown of a
        // socket ends the output for all processes, and the end of a pipe would arrive later.
        let (output, mut output_writer) = UnixStream::pair().unwrap();
        let (errors, mut errors_writer) = UnixStream::pair().unwrap();
        let mut outputs = Outputs::new([output.into(), errors.into()]);
        let mut read = || outputs.read(Duration::ZERO).unwrap();
        assert!(read().is_empty());
        // The first part ends inside a character.
        let (start, end) = "one\ntwo é\n".as_bytes().split_at(9);
        output_writer.write_all(start).unwrap();
        errors_writer.write_all(b"reason").unwrap();
        assert_eq!(read(), ["one"]);
        output_writer.write_all(end).unwrap();
        errors_writer.write_all(b" of it\n").unwrap();
        assert_eq!(read(), ["two é", "reason of it"]);
        output_writer.write_all(b"10 %\r20 %").unwrap();
        assert!(read().is_empty());
        output_writer.write_all(b"\r\n\n").unwrap();
        assert_eq!(read(), ["10 %", "20 %", ""]);
        // The end of an output also ends its last line.
        output_writer.write_all(b"last").unwrap();
        output_writer.shutdown(Shutdown::Write).unwrap();
        assert!(read().is_empty());
        assert_eq!(read(), ["last"]);
        errors_writer.shutdown(Shutdown::Write).unwrap();
        assert!(read().is_empty());
        assert!(!outputs.are_open());
    }

    #[test]
    fn a_command_that_ignores_the_first_signal_ends() {
        let control = Control::default();
        let script = "trap '' TERM; echo started; while true; do sleep 0.1; done";
        let result = Invocation::new("/bin/sh", &["-c", script]).run(&control, &mut |_| {
            control.cancel();
        });
        assert!(matches!(result, Err(Error::Canceled)));
    }

    #[test]
    fn a_helper_in_the_background_does_not_block() {
        let start = Instant::now();
        let output = run("/bin/sh", &["-c", "sleep 10 & echo done"]).unwrap();
        assert_eq!(output, "done\n");
        assert!(start.elapsed() < Duration::from_secs(8));
    }

    #[test]
    fn a_script_of_an_administrator_contains_only_the_catalog() {
        for task in TASKS.iter().filter(|task| task.needs_administrator) {
            let runs = Invocation::for_task(task);
            let [run] = &runs[..] else {
                panic!("{} asks for the password more than once", task.title);
            };
            assert_eq!(run.program, Path::new(OSASCRIPT));
            let script = &run.arguments[1];
            for command in task.commands {
                assert!(script.contains(&command.display()));
            }
            // The compiler checks the syntax and does not run the script.
            let folder = tempfile::tempdir().unwrap();
            let status = Command::new("/usr/bin/osacompile")
                .args(["-e", script, "-o"])
                .arg(folder.path().join("task.scpt"))
                .status()
                .unwrap();
            assert!(status.success(), "{script}");
        }
    }

    #[test]
    fn a_text_of_applescript_reaches_the_shell_unchanged() {
        // This script needs no rights, so macOS shows no window.
        for text in ["a \"b\" \\ c", "\\\"", "$HOME `id`", "tab\there"] {
            let command = display_command("/usr/bin/printf", &["%s", text]);
            let script = format!("do shell script {}", script_text(&command));
            assert_eq!(
                run(OSASCRIPT, &["-e", &script]).unwrap(),
                format!("{text}\n")
            );
        }
    }

    #[test]
    fn a_closed_password_window_is_not_a_failure_of_the_command() {
        let error = run(OSASCRIPT, &["-e", "error number -128"]).unwrap_err();
        assert!(matches!(error, Error::NotAuthorized), "{error}");
    }

    #[test]
    fn a_missing_tool_is_an_error() {
        let command = FixedCommand {
            program: "brew",
            arguments: &["cleanup"],
        };
        let folder = tempfile::tempdir().unwrap();
        let error = Invocation::tool(&command, folder.path().as_os_str()).unwrap_err();
        assert!(matches!(error, Error::NoTool(name) if name == "brew"));
        // A relative folder in the search path can contain a program of a stranger.
        assert!(Invocation::tool(&command, OsStr::new(".")).is_err());
    }

    #[test]
    fn a_shell_reports_its_search_path() {
        let search_path = login_search_path(OsStr::new("/bin/sh")).unwrap();
        assert!(env::split_paths(&search_path).any(|folder| folder == Path::new("/usr/bin")));
        assert_eq!(login_search_path(OsStr::new("/usr/bin/true")), None);
    }
}
