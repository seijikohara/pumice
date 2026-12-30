//! Reads the values for the health of the Mac.

use std::{fs, path::Path, thread, time::SystemTime};

use objc2::{rc::autoreleasepool, runtime::AnyObject};
use objc2_foundation::{
    NSArray, NSNumber, NSURL, NSURLVolumeAvailableCapacityForImportantUsageKey,
    NSURLVolumeAvailableCapacityKey, NSURLVolumeTotalCapacityKey,
};
use plist::Value;
use pumice_core::{
    Backup, Battery, DiskSpace, Error, FileVault, MemoryPressure, Power, Readings, Updates,
};

use crate::{command::Invocation, system};

/// The volume with the files of the user.
const DATA_VOLUME: &str = "/System/Volumes/Data";
const SYSTEM_PROFILER: &str = "/usr/sbin/system_profiler";
/// The name of the section that `system_profiler` shows for a Mac with a battery.
const BATTERY_SECTION: &str = "spbattery_information";
const UPDATE_FILE: &str = "/Library/Preferences/com.apple.SoftwareUpdate.plist";
const BACKUP_FILE: &str = "/Library/Preferences/com.apple.TimeMachine.plist";

/// Reads all values. A value that macOS does not give is `None`.
pub(crate) fn read() -> Readings {
    thread::scope(|scope| {
        let power = scope.spawn(|| logged(read_power()));
        let disk_status = scope.spawn(|| logged(read_disk_status()).flatten());
        let file_vault = scope.spawn(|| logged(read_file_vault()).flatten());
        Readings {
            disk_space: read_disk_space(),
            backup: logged(read_file(BACKUP_FILE)).map(|content| parse_backup(&content)),
            started_at: system::started_at(),
            memory_pressure: system::memory_pressure().and_then(|level| match level {
                1 => Some(MemoryPressure::Normal),
                2 => Some(MemoryPressure::Warning),
                4 => Some(MemoryPressure::Critical),
                _ => None,
            }),
            swap_used: system::swap_used(),
            memory: system::memory(),
            updates: logged(read_file(UPDATE_FILE)).map(|content| parse_updates(&content)),
            power: power.join().expect("no panic"),
            disk_status: disk_status.join().expect("no panic"),
            file_vault: file_vault.join().expect("no panic"),
        }
    })
}

fn logged<T>(result: Result<T, Error>) -> Option<T> {
    result
        .inspect_err(|error| log::warn!("A value of the health is missing: {error}"))
        .ok()
}

fn read_file(file: &str) -> Result<Value, Error> {
    let content = fs::read(file).map_err(Error::at(file))?;
    plist::from_bytes(&content).map_err(|_| Error::UnknownOutput(file.to_owned()))
}

fn read_disk_space() -> Option<DiskSpace> {
    autoreleasepool(|_| {
        let url = NSURL::from_directory_path(DATA_VOLUME)?;
        // SAFETY: The constants exist since macOS 10.13.
        let [total, free, available] = unsafe {
            [
                NSURLVolumeTotalCapacityKey,
                NSURLVolumeAvailableCapacityKey,
                NSURLVolumeAvailableCapacityForImportantUsageKey,
            ]
        };
        let values = url
            .resourceValuesForKeys_error(&NSArray::from_slice(&[total, free, available]))
            .inspect_err(|error| log::warn!("Cannot read the free space: {error}"))
            .ok()?;
        let number = |key| -> Option<u64> {
            let value: objc2::rc::Retained<AnyObject> = values.objectForKey(key)?;
            let number = value.downcast_ref::<NSNumber>()?.as_i64();
            u64::try_from(number).ok()
        };
        let free = number(free)?;
        Some(DiskSpace {
            total: number(total)?,
            free,
            purgeable: number(available)?.saturating_sub(free),
        })
    })
}

fn read_disk_status() -> Result<Option<String>, Error> {
    let command = Invocation::new("/usr/sbin/diskutil", &["info", "-plist", "/"]);
    let content: Value = plist::from_bytes(&command.read()?)
        .map_err(|_| Error::UnknownOutput(command.shown().to_owned()))?;
    Ok(text(&content, "SMARTStatus").map(str::to_owned))
}

fn read_file_vault() -> Result<Option<FileVault>, Error> {
    let (_, output) = Invocation::new("/usr/bin/fdesetup", &["status"]).answer()?;
    Ok(parse_file_vault(&output))
}

/// Reads the output of `fdesetup status`.
fn parse_file_vault(output: &str) -> Option<FileVault> {
    if output.contains("Encryption in progress") || output.contains("Decryption in progress") {
        Some(FileVault::Converting)
    } else if output.contains("FileVault is On") {
        Some(FileVault::On)
    } else if output.contains("FileVault is Off") {
        Some(FileVault::Off)
    } else {
        None
    }
}

fn read_power() -> Result<Power, Error> {
    let command = Invocation::new(SYSTEM_PROFILER, &["SPPowerDataType", "-json"]);
    serde_json::from_slice(&command.read()?)
        .ok()
        .and_then(|content| parse_power(&content))
        .ok_or_else(|| Error::UnknownOutput(command.shown().to_owned()))
}

/// Reads the output of `system_profiler SPPowerDataType -json`. An output without
/// the expected values does not prove that the Mac has no battery.
fn parse_power(content: &serde_json::Value) -> Option<Power> {
    let sections = content["SPPowerDataType"].as_array()?;
    let Some(battery) = sections
        .iter()
        .find(|section| section["_name"] == BATTERY_SECTION)
    else {
        return (!sections.is_empty()).then_some(Power::NoBattery);
    };
    let health = &battery["sppower_battery_health_info"];
    Some(Power::Battery(Battery {
        cycles: health["sppower_battery_cycle_count"]
            .as_u64()?
            .try_into()
            .ok()?,
        capacity_percent: health["sppower_battery_health_maximum_capacity"]
            .as_str()
            .and_then(|capacity| capacity.trim_end_matches('%').parse().ok()),
        condition: health["sppower_battery_health"].as_str()?.to_owned(),
    }))
}

fn text<'a>(entries: &'a Value, key: &str) -> Option<&'a str> {
    entries.as_dictionary()?.get(key)?.as_string()
}

/// Returns the elements of an array in a property list.
fn list<'a>(entries: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    entries
        .as_dictionary()
        .and_then(|entries| entries.get(key)?.as_array())
        .into_iter()
        .flatten()
}

fn parse_updates(content: &Value) -> Updates {
    let time = |key: &str| {
        content
            .as_dictionary()
            .and_then(|entries| entries.get(key)?.as_date())
            .map(SystemTime::from)
    };
    Updates {
        offered: list(content, "RecommendedUpdates")
            .filter_map(|update| {
                let name = text(update, "Display Name")?;
                // The name of an update of macOS already contains the version.
                Some(match text(update, "Display Version") {
                    Some(version) if !name.contains(version) => format!("{name} {version}"),
                    _ => name.to_owned(),
                })
            })
            .collect(),
        checked_at: time("LastSuccessfulDate").max(time("LastFullSuccessfulDate")),
    }
}

fn parse_backup(content: &Value) -> Backup {
    let mut destinations = list(content, "Destinations").peekable();
    if destinations.peek().is_none() {
        return Backup::NoDisk;
    }
    destinations
        .flat_map(|destination| list(destination, "SnapshotDates"))
        .filter_map(Value::as_date)
        .map(SystemTime::from)
        .max()
        .map_or(Backup::NoBackup, Backup::Last)
}

/// The Mac and its system.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Machine {
    /// The name of the product, such as "MacBook Pro".
    pub model: Option<String>,
    /// The name of the processor, such as "Apple M4".
    pub chip: Option<String>,
    /// The version of macOS.
    pub system: Option<String>,
}

/// Reads the names of the Mac and its system.
pub(crate) fn machine() -> Machine {
    let hardware = logged(read_hardware()).unwrap_or_default();
    let text = |key: &str| hardware[key].as_str().map(str::to_owned);
    Machine {
        model: text("machine_name"),
        chip: text("chip_type"),
        system: system_version(),
    }
}

fn read_hardware() -> Result<serde_json::Value, Error> {
    let command = Invocation::new(SYSTEM_PROFILER, &["SPHardwareDataType", "-json"]);
    let content: serde_json::Value = serde_json::from_slice(&command.read()?)
        .map_err(|_| Error::UnknownOutput(command.shown().to_owned()))?;
    Ok(content["SPHardwareDataType"][0].clone())
}

/// Returns the version of macOS.
pub(crate) fn system_version() -> Option<String> {
    let file = "/System/Library/CoreServices/SystemVersion.plist";
    debug_assert!(Path::new(file).exists());
    let content = logged(read_file(file))?;
    text(&content, "ProductVersion").map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;

    #[test]
    fn this_mac_has_a_name() {
        let machine = machine();
        assert!(machine.model.is_some_and(|model| model.contains("Mac")));
        assert!(machine.chip.is_some_and(|chip| chip.starts_with("Apple")));
        assert!(machine.system.is_some());
    }

    /// The test reads the values of this Mac and changes nothing.
    #[test]
    fn this_mac_gives_its_values() {
        let readings = read();
        let space = readings.disk_space.unwrap();
        assert!(space.free > 0 && space.free + space.purgeable < space.total);
        assert!(readings.disk_status.is_some());
        assert!(readings.file_vault.is_some());
        assert!(readings.started_at.is_some());
        assert!(readings.memory.is_some());
        assert!(readings.checks(SystemTime::now()).len() >= 8);
    }

    #[test]
    fn a_battery_has_cycles_and_a_capacity() {
        let content = serde_json::json!({"SPPowerDataType": [
            {"_name": "spbattery_information", "sppower_battery_health_info": {
                "sppower_battery_cycle_count": 128,
                "sppower_battery_health": "Good",
                "sppower_battery_health_maximum_capacity": "89%",
            }},
            {"_name": "sppower_information"},
        ]});
        assert_eq!(
            parse_power(&content),
            Some(Power::Battery(Battery {
                cycles: 128,
                capacity_percent: Some(89),
                condition: "Good".to_owned(),
            }))
        );
        let desktop = serde_json::json!({"SPPowerDataType": [{"_name": "sppower_information"}]});
        assert_eq!(parse_power(&desktop), Some(Power::NoBattery));
        // An unknown format is not the same as a desktop Mac.
        for unknown in [
            serde_json::json!({"SPPowerDataType": [{"_name": BATTERY_SECTION}]}),
            serde_json::json!({"SPPowerDataType": []}),
            serde_json::json!({}),
        ] {
            assert_eq!(parse_power(&unknown), None, "{unknown}");
        }
    }

    #[test]
    fn the_state_of_filevault_is_known() {
        for (output, state) in [
            ("FileVault is On.\n", Some(FileVault::On)),
            ("FileVault is Off.\n", Some(FileVault::Off)),
            (
                "FileVault is On.\nEncryption in progress: Percent completed = 12\n",
                Some(FileVault::Converting),
            ),
            ("Error\n", None),
        ] {
            assert_eq!(parse_file_vault(output), state);
        }
    }

    fn property_list(content: &str) -> Value {
        let text = format!("<plist version=\"1.0\"><dict>{content}</dict></plist>");
        plist::from_bytes(text.as_bytes()).unwrap()
    }

    #[test]
    fn the_newest_backup_counts() {
        assert_eq!(parse_backup(&property_list("")), Backup::NoDisk);
        let disk = |dates: &str| {
            property_list(&format!(
                "<key>Destinations</key><array><dict><key>SnapshotDates</key>\
                 <array>{dates}</array></dict></array>"
            ))
        };
        assert_eq!(parse_backup(&disk("")), Backup::NoBackup);
        let dates = "<date>1970-01-03T00:00:00Z</date><date>1970-01-02T00:00:00Z</date>";
        assert_eq!(
            parse_backup(&disk(dates)),
            Backup::Last(UNIX_EPOCH + Duration::from_secs(2 * 24 * 60 * 60))
        );
    }

    #[test]
    fn an_update_has_a_name_and_a_version() {
        let updates = parse_updates(&property_list(
            "<key>RecommendedUpdates</key><array>\
             <dict><key>Display Name</key><string>Safari</string>\
             <key>Display Version</key><string>26.8</string></dict>\
             <dict><key>Display Name</key><string>macOS Tahoe 26.8</string>\
             <key>Display Version</key><string>26.8</string></dict></array>\
             <key>LastSuccessfulDate</key><date>1970-01-02T00:00:00Z</date>",
        ));
        assert_eq!(updates.offered, ["Safari 26.8", "macOS Tahoe 26.8"]);
        assert!(updates.checked_at.is_some());
    }
}
