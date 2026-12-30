//! The values of the hidden settings, and their names in the window.

use pumice_core::{Kind, Setting, Value, display_command};
use pumice_macos::SettingState;

/// The program that changes the settings.
const DEFAULTS: &str = "/usr/bin/defaults";

/// A value that the user can select.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub label: &'static str,
    /// `None` removes the value, so macOS uses its standard.
    pub value: Option<Value>,
}

/// Returns the values that a setting offers.
///
/// The catalog knows the standard value of most settings. For the others, the
/// list starts with the removal of the value.
pub fn choices(setting: &Setting) -> Vec<Choice> {
    let choice = |label, value| Choice { label, value };
    let mut choices = Vec::new();
    if setting.default_value.is_none() {
        choices.push(choice("Standard", None));
    }
    match setting.kind {
        Kind::Switch => choices.extend([
            choice("On", Some(Value::Boolean(true))),
            choice("Off", Some(Value::Boolean(false))),
        ]),
        Kind::Choices(values) => {
            choices.extend(
                values
                    .iter()
                    .map(|value| choice(value.label, Some(value.value.into()))),
            );
        }
    }
    choices
}

/// Returns whether a stored value has the effect of a choice.
pub fn is_choice(setting: &Setting, stored: Option<&Value>, choice: &Choice) -> bool {
    match (stored, &choice.value) {
        (Some(stored), Some(value)) if setting.kind == Kind::Switch => {
            stored.as_switch() == value.as_switch()
        }
        (Some(stored), Some(value)) => stored.is_equivalent(value),
        (None, Some(value)) => is_standard(setting, value),
        (None, None) => true,
        (Some(_), None) => false,
    }
}

/// Returns whether macOS behaves the same without this value.
fn is_standard(setting: &Setting, value: &Value) -> bool {
    setting
        .default_value
        .is_some_and(|standard| Value::from(standard).is_equivalent(value))
}

/// Returns the name of a stored value. Another program can store a value that the
/// catalog does not contain.
pub fn label(setting: &Setting, stored: Option<&Value>) -> String {
    choices(setting)
        .iter()
        .find(|choice| is_choice(setting, stored, choice))
        .map_or_else(
            || stored.map_or_else(|| setting.default.to_owned(), Value::to_string),
            |choice| choice.label.to_owned(),
        )
}

/// Returns what Pumice stores for a choice.
///
/// The standard needs no value. The exception is a value that existed before the
/// first change, because it must return as it was.
pub fn stored(state: &SettingState, choice: &Choice) -> Option<Value> {
    let had_value = state.is_changed && state.original.is_some();
    choice
        .value
        .clone()
        .filter(|value| had_value || !is_standard(state.setting, value))
}

/// Returns the command that stores a value.
pub fn command(setting: &Setting, value: Option<&Value>) -> String {
    display_command(DEFAULTS, &setting.write_arguments(value))
}

/// Returns whether another program, or the user, changed the setting.
pub fn is_foreign(state: &SettingState) -> bool {
    let value = state.value.as_ref();
    !state.is_changed && value.is_some_and(|value| !is_standard(state.setting, value))
}

#[cfg(test)]
mod tests {
    use pumice_core::SettingId;

    use super::*;

    fn state(id: SettingId, value: Option<Value>) -> SettingState {
        SettingState {
            setting: id.setting(),
            value,
            is_changed: false,
            original: None,
            is_managed: false,
        }
    }

    fn find(setting: &Setting, label: &str) -> Choice {
        let choices = choices(setting);
        let choice = choices.into_iter().find(|choice| choice.label == label);
        choice.unwrap()
    }

    #[test]
    fn the_standard_needs_no_value() {
        let state = state(SettingId::ShowHiddenFiles, None);
        let off = find(state.setting, "Off");
        assert!(is_choice(state.setting, None, &off));
        assert_eq!(stored(&state, &off), None);
        let on = find(state.setting, "On");
        assert_eq!(stored(&state, &on), Some(Value::Boolean(true)));
    }

    #[test]
    fn an_earlier_value_returns_as_it_was() {
        let state = SettingState {
            is_changed: true,
            original: Some(Value::Boolean(false)),
            ..state(SettingId::ShowHiddenFiles, Some(Value::Boolean(true)))
        };
        let off = find(state.setting, "Off");
        assert_eq!(stored(&state, &off), Some(Value::Boolean(false)));
    }

    #[test]
    fn a_setting_without_a_known_standard_offers_the_removal() {
        let setting = SettingId::DockDelay.setting();
        let standard = find(setting, "Standard");
        assert_eq!(standard.value, None);
        assert_eq!(label(setting, None), "Standard");
        assert_eq!(label(setting, Some(&Value::Integer(0))), "None");
        assert_eq!(label(setting, Some(&Value::Real(3.5))), "3.5");
    }

    #[test]
    fn a_switch_reads_texts() {
        let setting = SettingId::ShowHiddenFiles.setting();
        assert_eq!(label(setting, Some(&Value::Text("YES".into()))), "On");
        assert!(is_foreign(&state(
            SettingId::ShowHiddenFiles,
            Some(Value::Text("YES".into()))
        )));
        assert!(!is_foreign(&state(
            SettingId::ShowHiddenFiles,
            Some(Value::Boolean(false))
        )));
    }
}
