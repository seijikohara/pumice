//! Performs the maintenance tasks, and reads their effects.

use std::{fs, os::unix::fs::MetadataExt as _, path::Path};

use pumice_core::{Afterwards, TASKS, Task, TaskId};
use pumice_macos::Engine;

use crate::{
    Effect, Finding, TemporaryMac,
    process::{control, processes, run, run_as_administrator, wait_for_start},
};

/// The printer of the test job. It accepts jobs, but it never prints them.
const PRINTER: &str = "PumiceCheck";
/// No program answers at the address, so the job stays in the queue.
const PRINTER_ADDRESS: &str = "socket://127.0.0.1:9";
/// A file that each Mac has.
const PRINTED_FILE: &str = "/etc/hosts";
/// The part of the name of each local snapshot.
const SNAPSHOT: &str = "com.apple.TimeMachine.";
const SPOTLIGHT: &str = "/usr/bin/mdutil";
const TIME_MACHINE: &str = "/usr/bin/tmutil";
const FONTS: &str = "/usr/bin/atsutil";

/// Reads the effect of a task from the output of the task and from the Mac.
type Reading = Box<dyn FnOnce(&str) -> Effect>;

/// Performs all tasks.
pub fn check(mac: &TemporaryMac, engine: &Engine, report: &mut dyn FnMut(Finding)) {
    for task in ordered() {
        report(perform(mac, engine, task));
    }
}

/// Returns the tasks of the catalog. The ones that need a new login or a restart are
/// at the end, because macOS works with an incomplete state after them.
fn ordered() -> Vec<&'static Task> {
    let mut tasks: Vec<&'static Task> = TASKS.iter().collect();
    tasks.sort_by_key(|task| match task.afterwards {
        Afterwards::Nothing => 0,
        Afterwards::LogOut => 1,
        Afterwards::RestartMac => 2,
    });
    tasks
}

/// Performs a task as the app does. A task of the administrator uses `sudo` instead
/// of the password window, with the same programs and arguments.
pub fn perform(mac: &TemporaryMac, engine: &Engine, task: &'static Task) -> Finding {
    let reading = prepare(mac, task.id);
    let output = if task.needs_administrator {
        task.commands
            .iter()
            .try_fold(String::new(), |output, command| {
                Ok(output + &run_as_administrator(command.program, command.arguments)?)
            })
    } else {
        engine
            .run_task(task.id, &control(), &mut |_| {})
            .map(|entry| entry.output)
            .map_err(|error| error.to_string())
    };
    let effect = match &output {
        Ok(output) => reading(output),
        Err(_) => Effect::Unclear("The commands failed".to_owned()),
    };
    Finding {
        title: task.title,
        result: output.map(|output| format!("Exit code 0\n{output}")),
        effect,
    }
}

/// Creates the state that a task changes, and returns the function that reads the
/// effect.
fn prepare(_: &TemporaryMac, id: TaskId) -> Reading {
    match id {
        TaskId::ResetLaunchServices => launch_services(id),
        TaskId::ResetFontDatabases => font_database(),
        TaskId::ResetQuickLook => Box::new(|_| thumbnail()),
        TaskId::FlushDnsCache => Box::new(|_| host_name()),
        TaskId::ShowSpotlightStatus => Box::new(spotlight_status),
        TaskId::RebuildSpotlightIndex => {
            // The images of GitHub can turn the index off.
            let result = run_as_administrator(SPOTLIGHT, &["-i", "on", "/"]);
            Box::new(move |_| match (result, run(SPOTLIGHT, &["-s", "/"])) {
                (Err(reason), _) | (_, Err(reason)) => Effect::Unclear(reason),
                (_, Ok(status)) => spotlight_status(&status),
            })
        }
        TaskId::RestartFinder => restart(&["Finder"]),
        TaskId::RestartDock => restart(&["Dock"]),
        TaskId::RestartMenuBar => restart(&["SystemUIServer", "ControlCenter"]),
        TaskId::RestartAudio => restart(&["coreaudiod"]),
        TaskId::ListPrintJobs => {
            let job = add_print_job();
            Box::new(move |output| listed(job, output, PRINTER))
        }
        TaskId::CancelPrintJobs => {
            let job = add_print_job();
            Box::new(move |_| {
                let effect = removed(job, run("/usr/bin/lpstat", &["-o"]), PRINTER);
                // The next step must not find the printer.
                match run_as_administrator("/usr/sbin/lpadmin", &["-x", PRINTER]) {
                    Ok(_) => effect,
                    Err(reason) => Effect::Unclear(reason),
                }
            })
        }
        TaskId::ListSnapshots => {
            let snapshot = add_snapshot();
            Box::new(move |output| listed(snapshot, output, SNAPSHOT))
        }
        TaskId::DeleteSnapshots => {
            let snapshot = add_snapshot();
            Box::new(move |_| {
                let rest = run(TIME_MACHINE, &["listlocalsnapshots", "/"]);
                removed(snapshot, rest, SNAPSHOT)
            })
        }
    }
}

/// Compares the running programs before and after a restart.
fn restart(names: &'static [&'static str]) -> Reading {
    let before: Vec<_> = names.iter().map(|name| (*name, processes(name))).collect();
    Box::new(move |_| {
        let mut texts = Vec::new();
        for (name, ids) in before {
            if ids.is_empty() {
                return Effect::Unclear(format!("{name} did not run before the task"));
            }
            match wait_for_start(name, &ids) {
                Some(id) => texts.push(format!(
                    "{name} has the number {id} instead of {}",
                    ids.join(", ")
                )),
                None => return Effect::Missing(format!("{name} did not start again")),
            }
        }
        Effect::Confirmed(texts.join(", "))
    })
}

/// Counts the entries of the database. The task uses the same tool.
fn launch_services(id: TaskId) -> Reading {
    let tool = id.task().commands[0].program;
    let count = move || {
        let content = run(tool, &["-dump"])?;
        let paths = content.lines().filter(|line| line.starts_with("path:"));
        Ok::<_, String>(paths.count())
    };
    let before = count();
    Box::new(move |_| match (before, count()) {
        (Ok(before), Ok(after)) if after < before => Effect::Confirmed(format!(
            "The database has {after} paths instead of {before}"
        )),
        (Ok(before), Ok(after)) => Effect::Unclear(format!(
            "The database had {before} paths before and {after} paths after the task"
        )),
        (Err(reason), _) | (_, Err(reason)) => Effect::Unclear(reason),
    })
}

/// Looks for the font database, and lets macOS create it again.
fn font_database() -> Reading {
    let file = run("/usr/bin/getconf", &["DARWIN_USER_CACHE_DIR"])
        .map(|folder| format!("{}/com.apple.FontRegistry/fontregistry.user", folder.trim()));
    let number = |file: &str| fs::metadata(file).map(|metadata| metadata.ino()).ok();
    let before = file.as_deref().ok().and_then(number);
    Box::new(move |_| {
        let (Ok(file), Some(before)) = (file, before) else {
            return Effect::Unclear("The font database did not exist before the task".to_owned());
        };
        if number(&file) == Some(before) {
            return Effect::Unclear("The file of the font database is the same".to_owned());
        }
        // A restart of the font service has the effect of a login.
        let fonts =
            run("/usr/bin/killall", &["fontd"]).and_then(|_| run(FONTS, &["fonts", "-list"]));
        match (fonts, number(&file)) {
            (Ok(fonts), Some(_)) => Effect::Confirmed(format!(
                "macOS created the database again with {} lines of fonts",
                fonts.lines().count()
            )),
            (Ok(_), None) => {
                Effect::Unclear("The database disappeared, and macOS did not create it".to_owned())
            }
            (Err(reason), _) => Effect::Unclear(reason),
        }
    })
}

/// Lets Quick Look draw a thumbnail with its empty cache.
fn thumbnail() -> Effect {
    let folder = match tempfile::tempdir() {
        Ok(folder) => folder,
        Err(error) => return Effect::Unclear(error.to_string()),
    };
    let text = folder.path().join("text.txt");
    let (Some(file), Some(target)) = (text.to_str(), folder.path().to_str()) else {
        return Effect::Unclear("The temporary folder has no readable name".to_owned());
    };
    if let Err(error) = fs::write(&text, "Pumice") {
        return Effect::Unclear(error.to_string());
    }
    let result = run("/usr/bin/qlmanage", &["-t", "-s", "64", "-o", target, file]);
    if Path::new(&format!("{file}.png")).is_file() {
        Effect::Confirmed("Quick Look draws a thumbnail again".to_owned())
    } else {
        Effect::Unclear(format!("Quick Look drew no thumbnail. {result:?}"))
    }
}

/// Lets macOS find the address of a server with its empty cache.
fn host_name() -> Effect {
    let arguments = ["-q", "host", "-a", "name", "github.com"];
    match run("/usr/bin/dscacheutil", &arguments) {
        Ok(answer) if answer.contains("ip_address") => {
            Effect::Confirmed("macOS finds the address of a server again".to_owned())
        }
        answer => Effect::Unclear(format!("macOS found no address. {answer:?}")),
    }
}

fn spotlight_status(output: &str) -> Effect {
    if output.contains("Indexing enabled") {
        Effect::Confirmed("macOS indexes the disk".to_owned())
    } else {
        Effect::Unclear(format!("macOS does not index the disk. {output}"))
    }
}

/// Adds a job to a printer that does not exist.
fn add_print_job() -> Result<(), String> {
    let options = ["-p", PRINTER, "-v", PRINTER_ADDRESS, "-m", "raw"];
    run_as_administrator("/usr/sbin/lpadmin", &options)?;
    // Without the option `-E`, the printer is stopped, so the job waits.
    run_as_administrator("/usr/sbin/cupsaccept", &[PRINTER])?;
    run("/usr/bin/lp", &["-d", PRINTER, PRINTED_FILE]).map(drop)
}

fn add_snapshot() -> Result<(), String> {
    run(TIME_MACHINE, &["localsnapshot"]).map(drop)
}

/// Checks that the output of a task contains the prepared object.
fn listed(prepared: Result<(), String>, output: &str, name: &str) -> Effect {
    match prepared {
        Err(reason) => Effect::Unclear(format!("The check could not prepare the task. {reason}")),
        Ok(()) if output.contains(name) => {
            Effect::Confirmed("The output contains the test object".to_owned())
        }
        Ok(()) => Effect::Missing("The output does not contain the test object".to_owned()),
    }
}

/// Checks that the prepared object is gone.
fn removed(prepared: Result<(), String>, rest: Result<String, String>, name: &str) -> Effect {
    match (prepared, rest) {
        (Err(reason), _) | (_, Err(reason)) => Effect::Unclear(reason),
        (_, Ok(rest)) if rest.contains(name) => {
            Effect::Missing(format!("The test object is still there. {rest}"))
        }
        _ => Effect::Confirmed("The test object is gone".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prepared_object_proves_the_effect() {
        let output = "PumiceCheck-1  runner  1024";
        assert!(matches!(
            listed(Ok(()), output, PRINTER),
            Effect::Confirmed(_)
        ));
        assert!(matches!(listed(Ok(()), "", PRINTER), Effect::Missing(_)));
        let failed = || Err("reason".to_owned());
        assert!(matches!(
            listed(failed(), output, PRINTER),
            Effect::Unclear(_)
        ));
        let rest = |text: &str| Ok(text.to_owned());
        assert!(matches!(
            removed(Ok(()), rest(""), PRINTER),
            Effect::Confirmed(_)
        ));
        assert!(matches!(
            removed(Ok(()), rest(output), PRINTER),
            Effect::Missing(_)
        ));
        assert!(matches!(
            removed(failed(), rest(""), PRINTER),
            Effect::Unclear(_)
        ));
    }

    #[test]
    fn the_check_performs_each_task_once() {
        let tasks = ordered();
        assert_eq!(tasks.len(), TASKS.len());
        assert!(TASKS.iter().all(|task| tasks.contains(&task)));
        assert_eq!(tasks.last().unwrap().id, TaskId::ResetLaunchServices);
    }

    #[test]
    fn a_disabled_index_is_unclear() {
        assert!(matches!(
            spotlight_status("/:\n\tIndexing enabled. \n"),
            Effect::Confirmed(_)
        ));
        assert!(matches!(
            spotlight_status("/:\n\tIndexing disabled.\n"),
            Effect::Unclear(_)
        ));
    }
}
