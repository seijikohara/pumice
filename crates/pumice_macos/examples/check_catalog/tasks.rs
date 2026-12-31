//! Performs the maintenance tasks, and reads their effects.

use std::{fs, os::unix::fs::MetadataExt as _, path::Path, time::Duration};

use pumice_core::{Afterwards, TASKS, Task, TaskId};
use pumice_macos::Engine;

use crate::{
    Effect, Finding, TemporaryMac,
    process::{
        control, processes, run, run_as_administrator, run_within, wait_for_start, wait_until,
    },
};

/// The printer of the test job. It accepts jobs, but it never prints them.
const PRINTER: &str = "PumiceCheck";
/// No program answers at the address, so the job stays in the queue.
const PRINTER_ADDRESS: &str = "socket://127.0.0.1:9";
/// The generic printer that macOS contains. macOS 26 refuses a queue without a model.
const PRINTER_MODEL: &str = "drv:///sample.drv/generic.ppd";
/// A file that each Mac has.
const PRINTED_FILE: &str = "/etc/hosts";
/// The part of the name of each local snapshot.
const SNAPSHOT: &str = "com.apple.TimeMachine.";
const SPOTLIGHT: &str = "/usr/bin/mdutil";
/// The volumes of the task that rebuilds the index, and the folders of their indexes.
/// The strings of `mdutil` on macOS 26.7 contain both folders.
const INDEXES: [(&str, &str); 2] = [
    ("/", "/private/var/db/Spotlight-V100/BootVolume"),
    (
        "/System/Volumes/Data",
        "/System/Volumes/Data/.Spotlight-V100",
    ),
];
/// The main file of an index. A new index has a new file.
const INDEX_FILE: &str = "store.db";
/// The state that `mdutil` shows for a volume with an index.
const IS_INDEXED: &str = "Indexing enabled";
const TIME_MACHINE: &str = "/usr/bin/tmutil";
const FONTS: &str = "/usr/bin/atsutil";
const KILLALL: &str = "/usr/bin/killall";
/// The service of Launch Services. macOS starts it at the next use.
const APP_SERVICE: &str = "lsd";
/// The end of the name of the Launch Services database.
const APP_DATABASE: &str = ".csstore";
/// The time in which macOS finds all apps again. The Mac of GitHub needed 102 seconds in
/// one run, and more than 120 seconds in another one.
const APP_SEARCH_TIMEOUT: Duration = Duration::from_secs(600);

/// The tasks that can stay without a proof on the Mac of GitHub, and the reasons.
/// Every other task without a proof is a failure.
const EXCEPTIONS: [(TaskId, &str); 2] = [
    (TaskId::ListSnapshots, NO_TIME_MACHINE),
    (TaskId::DeleteSnapshots, NO_TIME_MACHINE),
];
/// The script `configure-system.sh` of the images turns Time Machine off.
const NO_TIME_MACHINE: &str =
    "The images of GitHub stop Time Machine, so `tmutil localsnapshot` can fail";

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
    let reading = prepare(mac, task);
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
    finding(task, output, reading)
}

/// Reads the effect of a task after its commands.
fn finding(task: &'static Task, output: Result<String, String>, reading: Reading) -> Finding {
    let output = output.and_then(|output| checked(task, output));
    let effect = match &output {
        Ok(output) => reading(output),
        Err(_) => Effect::Unclear("The commands failed".to_owned()),
    };
    Finding {
        title: task.title,
        result: output.map(|output| format!("Exit code 0\n{output}")),
        effect,
        exception: exception(task.id),
    }
}

fn exception(id: TaskId) -> Option<&'static str> {
    let exception = EXCEPTIONS.iter().find(|(task, _)| *task == id);
    exception.map(|(_, reason)| *reason)
}

/// Returns the output of the tool of a task, or the failure that the output explains.
fn checked(task: &Task, output: String) -> Result<String, String> {
    match task.reported_failure(&output) {
        Some(_) => Err(output),
        None => Ok(output),
    }
}

/// Creates the state that a task changes, and returns the function that reads the
/// effect.
fn prepare(_: &TemporaryMac, task: &'static Task) -> Reading {
    let id = task.id;
    match id {
        TaskId::ResetLaunchServices => launch_services(id),
        TaskId::ResetFontDatabases => font_database(),
        TaskId::ResetQuickLook => Box::new(|_| thumbnail()),
        TaskId::FlushDnsCache => Box::new(|_| host_name()),
        TaskId::ShowSpotlightStatus => Box::new(spotlight_status),
        TaskId::RebuildSpotlightIndex => new_index(task),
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

/// Looks for the database, and lets macOS create it again. No program can read the
/// folder of the database, but the service shows which file it uses.
fn launch_services(id: TaskId) -> Reading {
    let tool = id.task().commands[0].program;
    let before = database_files();
    Box::new(move |_| {
        // A restart of the service has the effect of a restart of the Mac. The option
        // `-seed` asks the new service for the apps.
        let user = run("/usr/bin/id", &["-un"]);
        let after = user
            .and_then(|user| run(KILLALL, &["-u", user.trim(), APP_SERVICE]))
            .and_then(|_| run_within(APP_SEARCH_TIMEOUT, tool, &["-seed"]))
            .and_then(|_| wait_until(database_files, |files| !files.is_empty()));
        let apps = run(tool, &["-dump"]).map(|content| registered_apps(&content));
        database_effect(before, after, apps)
    })
}

/// Returns the numbers of the databases that the service of the user has open. APFS
/// gives a number only once.
fn database_files() -> Result<Vec<String>, String> {
    // `lsof` reports a failure if one of the selected services has no such file.
    let user = run("/usr/bin/id", &["-un"])?;
    let arguments = ["-a", "-c", APP_SERVICE, "-u", user.trim(), "-F", "in"];
    run("/usr/sbin/lsof", &arguments).map(|output| numbers_of_databases(&output))
}

/// Reads the output of `lsof -F in`. The line `i` with the number of a file comes
/// before the line `n` with its name.
fn numbers_of_databases(output: &str) -> Vec<String> {
    let mut number = None;
    let mut numbers = Vec::new();
    for line in output.lines() {
        match line.split_at_checked(1) {
            Some(("f" | "p", _)) => number = None,
            Some(("i", text)) => number = Some(text.to_owned()),
            Some(("n", name)) if name.ends_with(APP_DATABASE) => numbers.extend(number.take()),
            _ => {}
        }
    }
    numbers.sort();
    numbers.dedup();
    numbers
}

/// Counts the apps in the content of the database.
fn registered_apps(content: &str) -> usize {
    let paths = content.lines().filter(|line| line.starts_with("path:"));
    paths.count()
}

/// Compares the databases before and after the task.
fn database_effect(
    before: Result<Vec<String>, String>,
    after: Result<Vec<String>, String>,
    apps: Result<usize, String>,
) -> Effect {
    match (before, after, apps) {
        (Err(reason), _, _) | (_, Err(reason), _) | (_, _, Err(reason)) => Effect::Unclear(reason),
        (Ok(before), _, _) if before.is_empty() => {
            Effect::Unclear("The service had no database before the task".to_owned())
        }
        (Ok(before), Ok(after), Ok(apps)) if is_new(&before, &after) && apps > 0 => {
            Effect::Confirmed(format!(
                "macOS created the database again with {apps} paths. It has the file {} instead of {}",
                after.join(", "),
                before.join(", ")
            ))
        }
        (Ok(before), Ok(after), Ok(apps)) => Effect::Unclear(format!(
            "The service has the files {after:?} and had {before:?}. The database has {apps} paths"
        )),
    }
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
        let fonts = run(KILLALL, &["fontd"]).and_then(|_| run(FONTS, &["fonts", "-list"]));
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

/// Checks that the output contains the state of a volume. The state can be off, because
/// the task only shows it.
fn spotlight_status(output: &str) -> Effect {
    if [IS_INDEXED, "Indexing disabled"]
        .iter()
        .any(|state| output.contains(state))
    {
        Effect::Confirmed("The output contains the state of the index".to_owned())
    } else {
        Effect::Unclear(format!("The output contains no known state. {output}"))
    }
}

/// Checks that macOS indexes all volumes of the task.
fn is_indexed(status: Result<String, String>) -> Effect {
    match status {
        Err(reason) => Effect::Unclear(reason),
        Ok(status) if status.matches(IS_INDEXED).count() == INDEXES.len() => {
            Effect::Confirmed("macOS indexes both volumes".to_owned())
        }
        Ok(status) => Effect::Unclear(format!("macOS does not index both volumes. {status}")),
    }
}

/// Compares the indexes of both volumes before and after the task. The check does not
/// wait for the end of the new index, because it can take hours.
fn new_index(task: &'static Task) -> Reading {
    let volumes = INDEXES.map(|(volume, _)| volume);
    // The images of GitHub can turn the index off.
    let on = run_as_administrator(SPOTLIGHT, &[&["-i", "on"], &volumes[..]].concat())
        .and_then(|output| checked(task, output));
    let before = INDEXES.map(|(_, folder)| {
        let read = || index_files(folder);
        on.clone()
            .and_then(|_| wait_until(read, |files| !files.is_empty()))
    });
    Box::new(move |_| {
        let mut effects = Vec::new();
        for ((volume, folder), before) in INDEXES.into_iter().zip(before) {
            let after = before.as_ref().map_err(Clone::clone).and_then(|before| {
                wait_until(|| index_files(folder), |after| is_new(before, after))
            });
            effects.push(index_effect(volume, before, after));
        }
        let status = run(SPOTLIGHT, &[&["-s"], &volumes[..]].concat())
            .and_then(|output| checked(task, output));
        effects.push(is_indexed(status));
        all(effects)
    })
}

/// Returns the numbers of the main files of an index. APFS gives a number only once.
fn index_files(folder: &str) -> Result<Vec<String>, String> {
    let numbers = ["-exec", "/usr/bin/stat", "-f", "%i", "{}", "+"];
    let arguments = [&[folder, "-name", INDEX_FILE], &numbers[..]].concat();
    let output = run_as_administrator("/usr/bin/find", &arguments)?;
    Ok(output.lines().map(str::to_owned).collect())
}

/// Returns whether an index exists, and all its files are new.
fn is_new(before: &[String], after: &[String]) -> bool {
    !after.is_empty() && after.iter().all(|file| !before.contains(file))
}

/// Compares the files of an index before and after the task.
fn index_effect(
    volume: &str,
    before: Result<Vec<String>, String>,
    after: Result<Vec<String>, String>,
) -> Effect {
    match (before, after) {
        (Err(reason), _) | (_, Err(reason)) => Effect::Unclear(reason),
        (Ok(before), _) if before.is_empty() => {
            Effect::Unclear(format!("{volume} had no index before the task"))
        }
        (Ok(before), Ok(after)) if is_new(&before, &after) => Effect::Confirmed(format!(
            "The index of {volume} has the file {} instead of {}",
            after.join(", "),
            before.join(", ")
        )),
        (_, Ok(after)) if after.is_empty() => Effect::Unclear(format!(
            "The index of {volume} disappeared, and macOS did not create it in time"
        )),
        _ => Effect::Unclear(format!("The index of {volume} is the same as before")),
    }
}

/// Joins the effects of the parts of a task. The first one without a proof counts.
fn all(effects: Vec<Effect>) -> Effect {
    let mut texts = Vec::new();
    for effect in effects {
        match effect {
            Effect::Confirmed(text) => texts.push(text),
            other => return other,
        }
    }
    Effect::Confirmed(texts.join(". "))
}

/// Adds a job to a printer that does not exist.
fn add_print_job() -> Result<(), String> {
    let options = ["-p", PRINTER, "-v", PRINTER_ADDRESS, "-m", PRINTER_MODEL];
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
    fn the_service_shows_the_number_of_its_database() {
        let output = "p734\nftxt\ni101\nn/usr/lib/dyld\nftxt\ni664\nn/private/var/a-v2.csstore\nf3\ni26\nn/private/var/trusted.db\nf4\nn/private/var/b-v2.csstore\n";
        assert_eq!(numbers_of_databases(output), ["664"]);
        assert!(numbers_of_databases("").is_empty());
    }

    #[test]
    fn only_a_new_database_with_apps_proves_the_reset() {
        let files = |numbers: &[&str]| -> Result<Vec<String>, String> {
            Ok(numbers.iter().map(|number| (*number).to_owned()).collect())
        };
        let is_confirmed = |before, after, apps| {
            matches!(database_effect(before, after, apps), Effect::Confirmed(_))
        };
        let failed = || Err("closed".to_owned());
        assert!(is_confirmed(files(&["1"]), files(&["2"]), Ok(3)));
        assert!(!is_confirmed(files(&["1"]), files(&["2"]), Ok(0)));
        assert!(!is_confirmed(files(&["1"]), files(&["1"]), Ok(3)));
        assert!(!is_confirmed(files(&["1"]), files(&[]), Ok(3)));
        assert!(!is_confirmed(files(&[]), files(&["2"]), Ok(3)));
        assert!(!is_confirmed(failed(), files(&["2"]), Ok(3)));
        assert!(!is_confirmed(files(&["1"]), failed(), Ok(3)));
        assert!(!is_confirmed(
            files(&["1"]),
            files(&["2"]),
            Err("closed".to_owned())
        ));
        assert_eq!(
            registered_apps("path: /a (0x1)\nname: A\npath: /b (0x2)\n"),
            2
        );
    }

    #[test]
    fn the_check_performs_each_task_once() {
        let tasks = ordered();
        assert_eq!(tasks.len(), TASKS.len());
        assert!(TASKS.iter().all(|task| tasks.contains(&task)));
        assert_eq!(tasks.last().unwrap().id, TaskId::ResetLaunchServices);
    }

    fn confirmed(_: &str) -> Effect {
        Effect::Confirmed(String::new())
    }

    #[test]
    fn a_failure_in_the_output_of_mdutil_is_a_failure_of_the_task() {
        let result = |output: &str| {
            let task = TaskId::RebuildSpotlightIndex.task();
            finding(task, Ok(output.to_owned()), Box::new(confirmed))
        };
        let finding = result("/:\n\tError: unable to perform operation. erase (-405)\n");
        assert!(finding.has_failed());
        assert!(finding.result.unwrap_err().contains("-405"));
        assert!(!result("/:\n\tIndexing enabled. \n").has_failed());
    }

    #[test]
    fn only_a_listed_task_can_stay_without_a_proof() {
        for task in TASKS {
            let unclear = |_: &str| Effect::Unclear("reason".to_owned());
            let result = finding(task, Ok(String::new()), Box::new(unclear));
            let is_listed = matches!(task.id, TaskId::ListSnapshots | TaskId::DeleteSnapshots);
            assert_eq!(result.has_failed(), !is_listed, "{}", task.title);
            // An exception does not hide a contradiction or a failure.
            let missing = |_: &str| Effect::Missing("reason".to_owned());
            assert!(finding(task, Ok(String::new()), Box::new(missing)).has_failed());
            assert!(finding(task, Err(String::new()), Box::new(confirmed)).has_failed());
        }
    }

    #[test]
    fn only_a_new_file_proves_a_new_index() {
        let files = |numbers: &[&str]| -> Result<Vec<String>, String> {
            Ok(numbers.iter().map(|number| (*number).to_owned()).collect())
        };
        let is_confirmed =
            |before, after| matches!(index_effect("/", before, after), Effect::Confirmed(_));
        assert!(is_confirmed(files(&["1"]), files(&["2"])));
        // `mdutil` did nothing.
        assert!(!is_confirmed(files(&["1"]), files(&["1"])));
        assert!(!is_confirmed(files(&["1", "2"]), files(&["2", "3"])));
        assert!(!is_confirmed(files(&["1"]), files(&[])));
        assert!(!is_confirmed(files(&[]), files(&["2"])));
        assert!(!is_confirmed(Err("closed".to_owned()), files(&["2"])));
        assert!(!is_confirmed(files(&["1"]), Err("closed".to_owned())));
    }

    #[test]
    fn both_volumes_need_an_index() {
        let task = TaskId::RebuildSpotlightIndex.task();
        assert_eq!(
            task.commands[0].arguments[1..],
            INDEXES.map(|(volume, _)| volume)
        );
        let on = "\tIndexing enabled. \n";
        let off = "\tIndexing disabled.\n";
        let status = |first: &str, second: &str| {
            is_indexed(Ok(format!("/:\n{first}/System/Volumes/Data:\n{second}")))
        };
        assert!(matches!(status(on, on), Effect::Confirmed(_)));
        assert!(matches!(status(on, off), Effect::Unclear(_)));
        assert!(matches!(status(off, on), Effect::Unclear(_)));
        assert!(matches!(
            all(vec![status(on, on), status(on, off), status(on, on)]),
            Effect::Unclear(_)
        ));
        assert!(matches!(
            all(vec![status(on, on), status(on, on)]),
            Effect::Confirmed(_)
        ));
    }

    #[test]
    fn the_status_shows_also_a_disabled_index() {
        for (output, is_known) in [
            ("/:\n\tIndexing enabled. \n", true),
            ("/:\n\tIndexing disabled.\n", true),
            ("", false),
        ] {
            let effect = spotlight_status(output);
            assert_eq!(matches!(effect, Effect::Confirmed(_)), is_known, "{output}");
        }
    }
}
