//! The health of the Mac.
//!
//! `pumice_macos` reads the values. This module decides what they mean.

use std::time::{Duration, SystemTime};

use crate::size::format_size;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// A large update of macOS and the swap files of a busy Mac need about this
/// space together.
const LOW_SPACE: u64 = 25_000_000_000;
/// Below this space, macOS shows warnings and apps cannot save files.
const CRITICAL_SPACE: u64 = 10_000_000_000;
/// Apple states that a battery keeps 80 percent of its capacity until its maximum
/// cycle count. See <https://support.apple.com/en-us/102888>.
const WORN_BATTERY_PERCENT: u8 = 80;
/// The maximum cycle count of all Mac laptops with Apple silicon, from the same
/// document.
const MAXIMUM_CYCLES: u32 = 1000;
/// The condition of a battery that needs no service.
const GOOD_BATTERY: &str = "Good";
/// The status of a disk without predicted failures.
const VERIFIED_DISK: &str = "Verified";
const FAILING_DISK: &str = "Failing";
/// A week of lost work is the usual limit that people accept.
const OLD_BACKUP: Duration = DAY.saturating_mul(7);
const VERY_OLD_BACKUP: Duration = DAY.saturating_mul(30);
/// Updates of macOS appear about once a month, and most need a restart.
const LONG_UPTIME: Duration = DAY.saturating_mul(30);
/// macOS searches for updates every day.
const OLD_UPDATE_CHECK: Duration = DAY.saturating_mul(14);
/// A swap file above this share of the memory shows that the open apps do not
/// fit.
const LARGE_SWAP_SHARE: f64 = 0.5;

/// How urgent the result of a check is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    /// Everything is as expected.
    Good,
    /// macOS did not give the value.
    Unknown,
    /// The user should plan a step.
    Attention,
    /// The user should act now.
    Problem,
}

impl Level {
    /// Returns whether the user should do something.
    pub fn is_urgent(self) -> bool {
        self >= Self::Attention
    }
}

/// The subject of a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    /// The free space of the startup disk.
    DiskSpace,
    /// The condition of the disk.
    Disk,
    /// The wear of the battery.
    Battery,
    /// The last backup of Time Machine.
    Backup,
    /// The time since the last start.
    Uptime,
    /// The memory pressure.
    Memory,
    /// The swap files.
    Swap,
    /// The updates of macOS.
    Updates,
    /// The encryption of the disk.
    FileVault,
}

/// The result of a check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// The subject.
    pub subject: Subject,
    /// The name of the subject.
    pub title: &'static str,
    /// The urgency.
    pub level: Level,
    /// The value in a few words, such as "57 GB free".
    pub value: String,
    /// The reason for the level, and the next step.
    pub reason: String,
}

/// The space on the startup disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskSpace {
    /// The size of the disk in bytes.
    pub total: u64,
    /// The unused bytes.
    pub free: u64,
    /// The bytes that macOS deletes when an app needs space. They contain local
    /// snapshots and caches.
    pub purgeable: u64,
}

/// The state of the battery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Battery {
    /// The complete charge cycles.
    pub cycles: u32,
    /// The capacity in percent of a new battery.
    pub capacity_percent: Option<u8>,
    /// The condition in the words of macOS.
    pub condition: String,
}

/// The power supply of the Mac.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Power {
    /// A desktop Mac has no battery.
    NoBattery,
    /// A laptop has a battery.
    Battery(Battery),
}

/// The state of Time Machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backup {
    /// Time Machine has no backup disk.
    NoDisk,
    /// Time Machine has a disk, but no complete backup.
    NoBackup,
    /// The time of the last backup.
    Last(SystemTime),
}

/// The memory pressure that the kernel reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryPressure {
    /// The memory is sufficient.
    Normal,
    /// macOS compresses memory and asks apps to release it.
    Warning,
    /// macOS can end apps to get memory.
    Critical,
}

/// The state of the software update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Updates {
    /// The names of the updates that macOS offers.
    pub offered: Vec<String>,
    /// The time of the last successful search.
    pub checked_at: Option<SystemTime>,
}

/// The state of FileVault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileVault {
    /// The disk is encrypted.
    On,
    /// The disk is readable without a password.
    Off,
    /// macOS encrypts or decrypts the disk at this moment.
    Converting,
}

/// The values that the checks need. `None` means that macOS gave no value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Readings {
    /// The space on the startup disk.
    pub disk_space: Option<DiskSpace>,
    /// The SMART status of the disk.
    pub disk_status: Option<String>,
    /// The battery, or the fact that the Mac has none.
    pub power: Option<Power>,
    /// The state of Time Machine.
    pub backup: Option<Backup>,
    /// The time of the last start.
    pub started_at: Option<SystemTime>,
    /// The memory pressure.
    pub memory_pressure: Option<MemoryPressure>,
    /// The bytes in the swap files.
    pub swap_used: Option<u64>,
    /// The bytes of memory.
    pub memory: Option<u64>,
    /// The software update.
    pub updates: Option<Updates>,
    /// The encryption.
    pub file_vault: Option<FileVault>,
}

impl Readings {
    /// Returns the result of each check. A desktop Mac has no result for the
    /// battery.
    pub fn checks(&self, now: SystemTime) -> Vec<Check> {
        let mut checks = vec![self.check_disk_space(), self.check_disk()];
        checks.extend(self.check_power());
        checks.extend([
            self.check_backup(now),
            self.check_file_vault(),
            self.check_updates(now),
            self.check_memory(),
            self.check_swap(),
            self.check_uptime(now),
        ]);
        checks
    }

    /// Returns no check if the Mac has no battery.
    fn check_power(&self) -> Option<Check> {
        match &self.power {
            Some(Power::Battery(battery)) => Some(check_battery(battery)),
            Some(Power::NoBattery) => None,
            None => Some(Check {
                subject: Subject::Battery,
                title: "Battery",
                level: Level::Unknown,
                value: "Not available".to_owned(),
                reason: NO_VALUE.to_owned(),
            }),
        }
    }

    fn check_disk_space(&self) -> Check {
        let check = |level, value: String, reason: String| Check {
            subject: Subject::DiskSpace,
            title: "Disk space",
            level,
            value,
            reason,
        };
        let Some(space) = self.disk_space else {
            return check(Level::Unknown, "Not available".into(), NO_VALUE.into());
        };
        let available = space.free + space.purgeable;
        let value = format!("{} available", format_size(available));
        let purgeable = if space.purgeable > 0 {
            format!(
                " macOS can delete {} of it by itself when an app needs the space.",
                format_size(space.purgeable)
            )
        } else {
            String::new()
        };
        if available < CRITICAL_SPACE {
            check(
                Level::Problem,
                value,
                format!(
                    "Apps can fail to save files, and macOS cannot install updates. Free some space now.{purgeable}"
                ),
            )
        } else if available < LOW_SPACE {
            check(
                Level::Attention,
                value,
                format!(
                    "Large updates of macOS and swap files need more space. Free some space soon.{purgeable}"
                ),
            )
        } else {
            check(
                Level::Good,
                value,
                format!(
                    "The disk has {} in total.{purgeable}",
                    format_size(space.total)
                ),
            )
        }
    }

    fn check_disk(&self) -> Check {
        let (level, value, reason) = match self.disk_status.as_deref() {
            Some(VERIFIED_DISK) => (
                Level::Good,
                "Verified".to_owned(),
                "The disk reports no failure.".to_owned(),
            ),
            Some(FAILING_DISK) => (
                Level::Problem,
                "Failing".to_owned(),
                "The disk reports that it will fail. Back up your files now, then contact Apple Support."
                    .to_owned(),
            ),
            Some(status) => (
                Level::Unknown,
                status.to_owned(),
                "The disk does not report its condition.".to_owned(),
            ),
            None => (Level::Unknown, "Not available".into(), NO_VALUE.into()),
        };
        Check {
            subject: Subject::Disk,
            title: "Disk condition",
            level,
            value,
            reason,
        }
    }

    fn check_backup(&self, now: SystemTime) -> Check {
        let (level, value, reason) = match self.backup {
            None => (
                Level::Unknown,
                "Not available".to_owned(),
                "macOS shows the backups only to apps with Full Disk Access. You can give it to Pumice in the Privacy & Security settings.".to_owned(),
            ),
            Some(Backup::NoDisk) => (
                Level::Attention,
                "No backup disk".to_owned(),
                "Time Machine has no disk. If this Mac or its disk fails, you lose all files that exist only here. Ignore this if you use another backup app.".to_owned(),
            ),
            Some(Backup::NoBackup) => (
                Level::Problem,
                "No complete backup".to_owned(),
                "Time Machine has a disk but no complete backup. Connect the disk and start a backup.".to_owned(),
            ),
            Some(Backup::Last(time)) => {
                let age = now.duration_since(time).unwrap_or_default();
                let value = format_age(age);
                if age > VERY_OLD_BACKUP {
                    (
                        Level::Problem,
                        value,
                        "The last backup is more than 30 days old. You would lose all later changes. Connect the backup disk now.".to_owned(),
                    )
                } else if age > OLD_BACKUP {
                    (
                        Level::Attention,
                        value,
                        "The last backup is more than 7 days old. Connect the backup disk soon.".to_owned(),
                    )
                } else {
                    (
                        Level::Good,
                        value,
                        "Time Machine made a backup in the last 7 days.".to_owned(),
                    )
                }
            }
        };
        Check {
            subject: Subject::Backup,
            title: "Last backup",
            level,
            value,
            reason,
        }
    }

    fn check_file_vault(&self) -> Check {
        let (level, value, reason) = match self.file_vault {
            Some(FileVault::On) => (
                Level::Good,
                "On",
                "Nobody can read the disk without your password.",
            ),
            Some(FileVault::Off) => (
                Level::Attention,
                "Off",
                "A person who has this Mac can read its files. Turn on FileVault in the Privacy & Security settings, and keep the recovery key.",
            ),
            Some(FileVault::Converting) => (
                Level::Good,
                "In progress",
                "macOS changes the encryption in the background. You can continue to work.",
            ),
            None => (Level::Unknown, "Not available", NO_VALUE),
        };
        Check {
            subject: Subject::FileVault,
            title: "Disk encryption",
            level,
            value: value.to_owned(),
            reason: reason.to_owned(),
        }
    }

    fn check_updates(&self, now: SystemTime) -> Check {
        let check = |level, value: String, reason: String| Check {
            subject: Subject::Updates,
            title: "Software update",
            level,
            value,
            reason,
        };
        let Some(updates) = &self.updates else {
            return check(Level::Unknown, "Not available".into(), NO_VALUE.into());
        };
        if !updates.offered.is_empty() {
            return check(
                Level::Attention,
                format!("{} available", updates.offered.len()),
                format!(
                    "macOS offers {}. Updates close security gaps. Install them in the Software Update settings.",
                    updates.offered.join(", ")
                ),
            );
        }
        let age = updates
            .checked_at
            .map(|time| now.duration_since(time).unwrap_or_default());
        match age {
            Some(age) if age <= OLD_UPDATE_CHECK => check(
                Level::Good,
                "Up to date".into(),
                format!("macOS found no update. Last search: {}.", format_age(age)),
            ),
            _ => check(
                Level::Attention,
                "No recent search".into(),
                "macOS did not search for updates in the last 14 days. Open the Software Update settings to search now.".into(),
            ),
        }
    }

    fn check_memory(&self) -> Check {
        let (level, value, reason) = match self.memory_pressure {
            Some(MemoryPressure::Normal) => (
                Level::Good,
                "Normal",
                "The memory is sufficient for the open apps. macOS uses free memory for files on purpose, so little free memory is not a problem.",
            ),
            Some(MemoryPressure::Warning) => (
                Level::Attention,
                "High",
                "The open apps need more memory than the Mac has. Quit apps that you do not use. Activity Monitor shows the largest ones.",
            ),
            Some(MemoryPressure::Critical) => (
                Level::Problem,
                "Critical",
                "The memory is full, and macOS can end apps. Save your work, then quit the largest apps in Activity Monitor.",
            ),
            None => (Level::Unknown, "Not available", NO_VALUE),
        };
        Check {
            subject: Subject::Memory,
            title: "Memory pressure",
            level,
            value: value.to_owned(),
            reason: reason.to_owned(),
        }
    }

    fn check_swap(&self) -> Check {
        let check = |level, value: String, reason: &str| Check {
            subject: Subject::Swap,
            title: "Swap files",
            level,
            value,
            reason: reason.to_owned(),
        };
        let (Some(used), Some(memory)) = (self.swap_used, self.memory) else {
            return check(Level::Unknown, "Not available".into(), NO_VALUE);
        };
        let value = format!("{} used", format_size(used));
        if used as f64 > memory as f64 * LARGE_SWAP_SHARE {
            check(
                Level::Attention,
                value,
                "macOS moved much memory to the disk, which makes apps slow. Quit large apps. A restart deletes the swap files.",
            )
        } else {
            check(
                Level::Good,
                value,
                "macOS moves unused memory to the disk. This amount does not slow down the Mac.",
            )
        }
    }

    fn check_uptime(&self, now: SystemTime) -> Check {
        let check = |level, value: String, reason: &str| Check {
            subject: Subject::Uptime,
            title: "Time since the last start",
            level,
            value,
            reason: reason.to_owned(),
        };
        let Some(started_at) = self.started_at else {
            return check(Level::Unknown, "Not available".into(), NO_VALUE);
        };
        let uptime = now.duration_since(started_at).unwrap_or_default();
        let value = format_duration(uptime);
        if uptime > LONG_UPTIME {
            check(
                Level::Attention,
                value,
                "The Mac runs for more than 30 days. A restart completes waiting updates and deletes temporary files.",
            )
        } else {
            check(
                Level::Good,
                value,
                "A regular restart is not necessary. Restart if an update asks for it, or if a problem occurs.",
            )
        }
    }
}

const NO_VALUE: &str = "macOS did not give this value to Pumice.";

fn check_battery(battery: &Battery) -> Check {
    let value = match battery.capacity_percent {
        Some(percent) => format!("{percent}% capacity, {} cycles", battery.cycles),
        None => format!("{} cycles", battery.cycles),
    };
    let is_worn = battery
        .capacity_percent
        .is_some_and(|percent| percent < WORN_BATTERY_PERCENT);
    let (level, reason) = if battery.condition != GOOD_BATTERY {
        (
            Level::Problem,
            format!(
                "macOS reports the condition \"{}\". Ask Apple or a service provider to check the battery.",
                battery.condition
            ),
        )
    } else if is_worn || battery.cycles >= MAXIMUM_CYCLES {
        (
            Level::Attention,
            "The battery is worn, so the Mac runs for a shorter time without power. Plan a replacement.".to_owned(),
        )
    } else {
        (
            Level::Good,
            format!(
                "Apple designs the battery for {MAXIMUM_CYCLES} cycles. It keeps at least {WORN_BATTERY_PERCENT}% of its capacity until then."
            ),
        )
    };
    Check {
        subject: Subject::Battery,
        title: "Battery",
        level,
        value,
        reason,
    }
}

fn format_age(age: Duration) -> String {
    if age < Duration::from_secs(60) {
        "just now".to_owned()
    } else {
        format!("{} ago", format_duration(age))
    }
}

/// Returns the largest unit of a time.
fn format_duration(duration: Duration) -> String {
    const UNITS: [(u64, &str); 3] = [(24 * 60 * 60, "day"), (60 * 60, "hour"), (60, "minute")];
    let seconds = duration.as_secs();
    let (count, unit) = UNITS
        .iter()
        .find(|(size, _)| seconds >= *size)
        .map_or((0, "minute"), |(size, unit)| (seconds / size, *unit));
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: SystemTime = SystemTime::UNIX_EPOCH;

    fn now() -> SystemTime {
        NOW + DAY * 20_000
    }

    fn level(readings: &Readings, subject: Subject) -> Level {
        readings
            .checks(now())
            .into_iter()
            .find(|check| check.subject == subject)
            .unwrap()
            .level
    }

    #[test]
    fn missing_values_are_unknown_and_not_good() {
        let checks = Readings::default().checks(now());
        assert!(checks.iter().all(|check| check.level == Level::Unknown));
        assert!(checks.iter().any(|check| check.subject == Subject::Battery));
        let desktop = Readings {
            power: Some(Power::NoBattery),
            ..Readings::default()
        };
        let mut checks = desktop.checks(now()).into_iter();
        assert!(checks.all(|check| check.subject != Subject::Battery));
    }

    #[test]
    fn purgeable_space_counts_as_available() {
        let space = |free, purgeable| Readings {
            disk_space: Some(DiskSpace {
                total: 500_000_000_000,
                free,
                purgeable,
            }),
            ..Readings::default()
        };
        let level = |readings| level(&readings, Subject::DiskSpace);
        assert_eq!(level(space(5_000_000_000, 0)), Level::Problem);
        assert_eq!(level(space(5_000_000_000, 5_000_000_000)), Level::Attention);
        assert_eq!(level(space(5_000_000_000, 20_000_000_000)), Level::Good);
    }

    #[test]
    fn the_age_of_the_backup_decides() {
        let backup = |age| {
            let readings = Readings {
                backup: Some(Backup::Last(now() - age)),
                ..Readings::default()
            };
            level(&readings, Subject::Backup)
        };
        assert_eq!(backup(DAY * 7), Level::Good);
        assert_eq!(backup(DAY * 8), Level::Attention);
        assert_eq!(backup(DAY * 31), Level::Problem);
        // A clock that moved back must not cause an alarm.
        let readings = Readings {
            backup: Some(Backup::Last(now() + DAY)),
            ..Readings::default()
        };
        assert_eq!(level(&readings, Subject::Backup), Level::Good);
    }

    #[test]
    fn a_battery_is_worn_by_capacity_or_by_cycles() {
        let battery = |cycles, percent, condition: &str| {
            check_battery(&Battery {
                cycles,
                capacity_percent: percent,
                condition: condition.to_owned(),
            })
            .level
        };
        assert_eq!(battery(100, Some(80), "Good"), Level::Good);
        assert_eq!(battery(100, Some(79), "Good"), Level::Attention);
        assert_eq!(battery(1000, None, "Good"), Level::Attention);
        assert_eq!(battery(10, Some(99), "Check Battery"), Level::Problem);
    }

    #[test]
    fn an_old_search_for_updates_does_not_prove_an_updated_mac() {
        let updates = |offered: &[&str], days| {
            let readings = Readings {
                updates: Some(Updates {
                    offered: offered.iter().map(|&name| name.to_owned()).collect(),
                    checked_at: Some(now() - DAY * days),
                }),
                ..Readings::default()
            };
            level(&readings, Subject::Updates)
        };
        assert_eq!(updates(&[], 1), Level::Good);
        assert_eq!(updates(&[], 15), Level::Attention);
        assert_eq!(updates(&["Safari 27"], 1), Level::Attention);
    }

    #[test]
    fn a_time_uses_its_largest_unit() {
        assert_eq!(format_duration(Duration::from_secs(59)), "0 minutes");
        assert_eq!(format_duration(Duration::from_secs(3600)), "1 hour");
        assert_eq!(format_duration(DAY * 2 + DAY / 2), "2 days");
    }
}
