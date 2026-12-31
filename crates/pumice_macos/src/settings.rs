//! Reads and changes the hidden settings with the tool `defaults`.

use std::collections::HashMap;

use objc2_core_foundation::{CFPreferencesAppValueIsForced, CFString};
use pumice_core::{Error, SETTINGS, Setting, Value};

use crate::command::Invocation;

const DEFAULTS: &str = "/usr/bin/defaults";
/// The domain that all apps read.
const GLOBAL_DOMAIN: &str = "NSGlobalDomain";
/// macOS looks up a global setting through the domain of an app.
const OWN_DOMAIN: &str = "io.github.seijikohara.pumice";

/// A hidden setting with its present value.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingState {
    /// The setting.
    pub setting: &'static Setting,
    /// The present value. `None` means that macOS uses its standard.
    pub value: Option<Value>,
    /// Whether Pumice changed the setting. A restoration returns to
    /// [`Self::original`].
    pub is_changed: bool,
    /// The value before the first change of Pumice. `None` is also the standard of
    /// macOS.
    pub original: Option<Value>,
    /// Whether a profile of an organization controls the setting. A change has no
    /// effect then.
    pub is_managed: bool,
}

type Values = HashMap<String, Value>;

/// Reads all settings. Each domain needs one command.
pub(crate) fn read_all() -> Result<Vec<(&'static Setting, Option<Value>)>, Error> {
    let mut domains: HashMap<Vec<String>, Values> = HashMap::new();
    SETTINGS
        .iter()
        .map(|setting| {
            let arguments = setting.read_arguments();
            if !domains.contains_key(&arguments) {
                domains.insert(arguments.clone(), read_domain(&arguments)?);
            }
            Ok((setting, domains[&arguments].get(setting.key).cloned()))
        })
        .collect()
}

/// Reads one setting.
pub(crate) fn read(setting: &Setting) -> Result<Option<Value>, Error> {
    Ok(read_domain(&setting.read_arguments())?.remove(setting.key))
}

fn read_domain(arguments: &[String]) -> Result<Values, Error> {
    let command = Invocation::new(DEFAULTS, arguments);
    let content: plist::Dictionary = plist::from_bytes(&command.read()?)
        .map_err(|_| Error::UnknownOutput(command.shown().to_owned()))?;
    Ok(content
        .iter()
        .map(|(key, value)| (key.clone(), Value::from(value)))
        .collect())
}

/// Returns the command that stores a value, or that removes it for `None`.
pub(crate) fn command(setting: &Setting, value: Option<&Value>) -> Invocation {
    Invocation::new(DEFAULTS, &setting.write_arguments(value))
}

/// Stores a value, or removes it for `None`. The function reads the value again,
/// because `defaults` reports success also if macOS keeps another value.
pub(crate) fn write(setting: &Setting, value: Option<&Value>) -> Result<(), Error> {
    // `defaults delete` fails if there is nothing to remove.
    if value.is_none() && read(setting)?.is_none() {
        return Ok(());
    }
    command(setting, value).read()?;
    if is_same(read(setting)?.as_ref(), value) {
        Ok(())
    } else {
        Err(Error::ValueNotKept(setting.title.to_owned()))
    }
}

/// Returns whether two states of a setting have the same effect.
pub(crate) fn is_same(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.is_equivalent(b),
        (None, None) => true,
        _ => false,
    }
}

/// Returns whether a profile of an organization controls the setting.
pub(crate) fn is_managed(setting: &Setting) -> bool {
    let domain = if setting.domain == GLOBAL_DOMAIN {
        OWN_DOMAIN
    } else {
        setting.domain
    };
    CFPreferencesAppValueIsForced(
        &CFString::from_str(setting.key),
        &CFString::from_str(domain),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{env, fs, ops::Deref, path::PathBuf, thread, time::Duration};

    use pumice_core::{Host, SettingId};

    use super::*;

    /// All test domains start with this text.
    const TEST_DOMAINS: &str = "io.github.seijikohara.pumice.tests.";
    /// macOS writes a changed domain to the disk after this time at the latest.
    const WRITE_DELAY: Duration = Duration::from_secs(1);

    /// A setting in a domain that no program reads. Each test has its own domain,
    /// because the tests run at the same time.
    ///
    /// macOS keeps an empty file for a domain without values. The end of the test
    /// removes this file.
    pub(crate) struct TestSetting(Setting);

    impl TestSetting {
        /// The domain must start with [`TEST_DOMAINS`].
        pub fn new(domain: &'static str, host: Host) -> Self {
            assert!(domain.len() > TEST_DOMAINS.len() && domain.starts_with(TEST_DOMAINS));
            Self(Setting {
                domain,
                key: "value",
                host,
                ..SETTINGS[0]
            })
        }

        /// Returns the files in which macOS keeps the domain.
        fn files(&self) -> Vec<PathBuf> {
            let home = env::home_dir().expect("the user has a home folder");
            let folder = home.join("Library/Preferences");
            let folder = match self.host {
                Host::Any => folder,
                Host::Current => folder.join("ByHost"),
            };
            let start = format!("{}.", self.domain);
            let entries = fs::read_dir(folder).expect("the folder is readable");
            entries
                .filter_map(|entry| Some(entry.ok()?.path()))
                .filter(|file| {
                    let name = file.file_name().and_then(|name| name.to_str());
                    name.is_some_and(|name| name.starts_with(&start) && name.ends_with(".plist"))
                })
                .collect()
        }
    }

    impl Deref for TestSetting {
        type Target = Setting;

        fn deref(&self) -> &Setting {
            &self.0
        }
    }

    impl Drop for TestSetting {
        fn drop(&mut self) {
            // A second panic would hide the reason of the first one.
            if let Err(error) = write(self, None) {
                eprintln!("{} keeps its value: {error}", self.domain);
            }
            thread::sleep(WRITE_DELAY);
            for file in self.files() {
                if let Err(error) = fs::remove_file(&file) {
                    eprintln!("{} stays: {error}", file.display());
                }
            }
        }
    }

    #[test]
    #[ignore = "the test changes the real settings"]
    fn a_test_leaves_no_file() {
        for host in [Host::Any, Host::Current] {
            let setting = TestSetting::new("io.github.seijikohara.pumice.tests.files", host);
            write(&setting, Some(&Value::Boolean(true))).unwrap();
            thread::sleep(WRITE_DELAY);
            assert_eq!(setting.files().len(), 1);
            drop(setting);
            let setting = TestSetting::new("io.github.seijikohara.pumice.tests.files", host);
            assert!(setting.files().is_empty());
        }
    }

    #[test]
    #[ignore = "the test changes the real settings"]
    fn a_value_returns_to_the_state_before() {
        for host in [Host::Any, Host::Current] {
            let setting = TestSetting::new("io.github.seijikohara.pumice.tests.return", host);
            assert_eq!(read(&setting).unwrap(), None);
            for value in [
                Value::Boolean(true),
                Value::Integer(-3),
                Value::Real(0.25),
                Value::Text("a \"b\" $HOME 値".to_owned()),
            ] {
                write(&setting, Some(&value)).unwrap();
                assert_eq!(read(&setting).unwrap(), Some(value));
            }
            write(&setting, None).unwrap();
            assert_eq!(read(&setting).unwrap(), None);
        }
    }

    #[test]
    #[ignore = "the test changes the real settings"]
    fn a_structured_value_survives() {
        let setting = TestSetting::new("io.github.seijikohara.pumice.tests.structure", Host::Any);
        let list = plist::Value::Array(vec!["a".into(), 2.into()]);
        let value = Value::from(&list);
        write(&setting, Some(&value)).unwrap();
        assert_eq!(read(&setting).unwrap(), Some(value));
    }

    #[test]
    #[ignore = "the test reads the real settings"]
    fn all_settings_are_readable() {
        let states = read_all().unwrap();
        assert_eq!(states.len(), SETTINGS.len());
        assert_eq!(
            read(SettingId::KeyRepeat.setting()).unwrap(),
            states
                .iter()
                .find(|(setting, _)| setting.id == SettingId::KeyRepeat)
                .unwrap()
                .1
        );
    }

    #[test]
    #[ignore = "the test changes the real settings"]
    fn no_profile_controls_the_test_domain() {
        let setting = TestSetting::new("io.github.seijikohara.pumice.tests.profile", Host::Any);
        assert!(!is_managed(&setting));
    }
}
