//! Changes the hidden settings, and returns them to their earlier values.

use std::{thread, time::Duration};

use pumice_core::{Kind, Reload, SETTINGS, Setting, Value};
use pumice_macos::Engine;

use crate::{
    Effect, Finding, TemporaryMac,
    process::{processes, run, wait_for_start},
    tasks,
};

/// The app that represents all apps that read a setting when they open.
const EXAMPLE_APP: &str = "TextEdit";
/// The service that keeps the values in the memory. macOS starts it at the next use.
const SETTINGS_SERVICE: &str = "cfprefsd";
/// macOS writes a changed domain to the disk after this time at the latest.
const WRITE_DELAY: Duration = Duration::from_secs(2);
const KILLALL: &str = "/usr/bin/killall";

/// Changes and restores each setting of the catalog.
pub fn check(mac: &TemporaryMac, engine: &Engine, report: &mut dyn FnMut(Finding)) {
    for setting in SETTINGS {
        report(change(mac, engine, setting));
    }
}

/// Returns all values that the app offers. The last one differs from the standard,
/// so the restart checks a change.
fn values(setting: &Setting) -> Vec<Value> {
    let mut values: Vec<Value> = match setting.kind {
        Kind::Switch => vec![Value::Boolean(false), Value::Boolean(true)],
        Kind::Choices(choices) => choices.iter().map(|choice| choice.value.into()).collect(),
    };
    let standard = setting.default_value.map(Value::from);
    values.sort_by_key(|value| Some(value) != standard.as_ref());
    values
}

fn change(mac: &TemporaryMac, engine: &Engine, setting: &'static Setting) -> Finding {
    let original = read(engine, setting);
    let values = values(setting);
    let result = values
        .iter()
        .try_for_each(|value| write(engine, setting, value));
    let effect = match &result {
        Ok(()) => survival(mac, engine, setting, values.last()),
        Err(_) => Effect::Unclear("The change failed".to_owned()),
    };
    // The restoration also runs after a failure. The first failure is the reason.
    let restored = restore(engine, setting, &original);
    let result = result.and(restored).map(|()| {
        let values: Vec<String> = values.iter().map(|value| format!("{value}")).collect();
        format!("Written, read, and restored: {}", values.join(", "))
    });
    Finding {
        title: setting.title,
        result,
        effect,
        exception: None,
    }
}

fn read(engine: &Engine, setting: &Setting) -> Result<Option<Value>, String> {
    let states = engine.read_settings().map_err(|error| error.to_string())?;
    let state = states.into_iter().find(|state| state.setting == setting);
    state
        .map(|state| state.value)
        .ok_or_else(|| "The engine does not know the setting".to_owned())
}

/// Writes a value with the function of the app, and reads the value again.
fn write(engine: &Engine, setting: &Setting, value: &Value) -> Result<(), String> {
    engine
        .change_setting(setting.id, Some(value.clone()))
        .map_err(|error| error.to_string())?;
    expect(engine, setting, Some(value))
}

fn restore(
    engine: &Engine,
    setting: &Setting,
    original: &Result<Option<Value>, String>,
) -> Result<(), String> {
    let original = original.as_ref().map_err(Clone::clone)?;
    engine
        .restore_setting(setting.id)
        .map_err(|error| error.to_string())?;
    expect(engine, setting, original.as_ref())
}

/// Checks that macOS has the value.
fn expect(engine: &Engine, setting: &Setting, value: Option<&Value>) -> Result<(), String> {
    let present = read(engine, setting)?;
    let is_same = match (&present, value) {
        (Some(present), Some(value)) => present.is_equivalent(value),
        (present, value) => present.as_ref() == value,
    };
    if is_same {
        Ok(())
    } else {
        Err(format!("macOS has {present:?} instead of {value:?}"))
    }
}

/// Restarts the reader of the setting, and checks that the value stays.
fn survival(
    mac: &TemporaryMac,
    engine: &Engine,
    setting: &Setting,
    value: Option<&Value>,
) -> Effect {
    let restarted = match setting.reload {
        Reload::Task(id) => match restarted(tasks::perform(mac, engine, id.task())) {
            Ok(title) => title,
            Err(effect) => return effect,
        },
        Reload::ReopenApps => match reopen_app() {
            Ok(()) => EXAMPLE_APP,
            Err(reason) => return Effect::Missing(reason),
        },
        // A program cannot log out. The next step has the effect of a new login on
        // the stored value.
        Reload::LogOut | Reload::Nothing => "The settings service only",
    };
    if let Err(reason) = restart_service() {
        return Effect::Missing(reason);
    }
    match expect(engine, setting, value) {
        Ok(()) => Effect::Confirmed(format!("The value stays. Restarted: {restarted}")),
        Err(reason) => Effect::Missing(reason),
    }
}

/// Returns the name of the task that restarted the reader, or the effect without a
/// proof.
fn restarted(finding: Finding) -> Result<&'static str, Effect> {
    match (finding.result, finding.effect) {
        (Err(reason), _) => Err(Effect::Missing(reason)),
        (Ok(_), Effect::Confirmed(_)) => Ok(finding.title),
        (Ok(_), effect) => Err(effect),
    }
}

/// Opens the example app, and quits it.
fn reopen_app() -> Result<(), String> {
    let before = processes(EXAMPLE_APP);
    run("/usr/bin/open", &["-g", "-a", EXAMPLE_APP])?;
    wait_for_start(EXAMPLE_APP, &before).ok_or_else(|| format!("{EXAMPLE_APP} did not start"))?;
    run(KILLALL, &[EXAMPLE_APP]).map(drop)
}

/// Ends the settings service of the user. The next reader gets the value from the
/// disk.
fn restart_service() -> Result<(), String> {
    thread::sleep(WRITE_DELAY);
    let user = run("/usr/bin/id", &["-un"])?;
    run(KILLALL, &["-u", user.trim(), SETTINGS_SERVICE]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_uses_each_value_of_the_app() {
        for setting in SETTINGS {
            let values = values(setting);
            assert!(values.len() > 1, "{}", setting.title);
            assert!(values.iter().all(|value| setting.accepts(value)));
            let standard = setting.default_value.map(Value::from);
            assert_ne!(values.last(), standard.as_ref(), "{}", setting.title);
        }
    }

    #[test]
    fn a_failed_restart_is_a_failure_of_the_setting() {
        let has_failed = |result: Result<String, String>, effect| {
            let finding = |result, effect| Finding {
                title: "Test",
                result,
                effect,
                exception: None,
            };
            let effect = match restarted(finding(result, effect)) {
                Ok(title) => Effect::Confirmed(title.to_owned()),
                Err(effect) => effect,
            };
            finding(Ok(String::new()), effect).has_failed()
        };
        let text = String::new;
        assert!(!has_failed(Ok(text()), Effect::Confirmed(text())));
        assert!(has_failed(Err(text()), Effect::Confirmed(text())));
        assert!(has_failed(Ok(text()), Effect::Missing(text())));
        assert!(has_failed(Ok(text()), Effect::Unclear(text())));
    }
}
