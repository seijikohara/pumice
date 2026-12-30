//! The maintenance that macOS performs without the user.

use crate::source::{Source, local};

/// Why the catalog has no task for the scripts of `periodic`.
pub const PERIODIC_EXPLANATION: &str = "Older versions of macOS ran daily, weekly, and monthly scripts with the command periodic, and many guides recommend to run them by hand. macOS 26 does not contain this command. The jobs below do the same work on a schedule. If the Mac sleeps at the planned time, macOS runs a missed job after it wakes. You do not have to start anything.";

/// A maintenance job of macOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackgroundJob {
    /// The name of the program.
    pub name: &'static str,
    /// What the job does.
    pub purpose: &'static str,
    /// When macOS starts the job.
    pub schedule: &'static str,
    /// The documents that describe the job.
    pub sources: &'static [Source],
}

/// The jobs that replace the scripts of `periodic`.
pub const BACKGROUND_JOBS: &[BackgroundJob] = &[
    BackgroundJob {
        name: "newsyslog",
        purpose: "Closes system logs that are too large or too old, starts new ones, and deletes the oldest copies.",
        schedule: "Every hour, 30 minutes after the full hour",
        sources: &[
            local("man newsyslog"),
            local("/System/Library/LaunchDaemons/com.apple.newsyslog.plist"),
        ],
    },
    BackgroundJob {
        name: "tmp_cleaner",
        purpose: "Deletes files in /tmp that no program changed recently. Its manual asks users not to start it by hand.",
        schedule: "Every night after midnight",
        sources: &[
            local("man tmp_cleaner"),
            local("/System/Library/LaunchDaemons/com.apple.tmp_cleaner.plist"),
        ],
    },
    BackgroundJob {
        name: "aslmanager",
        purpose: "Deletes old files of the Apple System Log, which some older programs still use.",
        schedule: "When the logging system requests it",
        sources: &[
            local("man aslmanager"),
            local("/System/Library/LaunchDaemons/com.apple.aslmanager.plist"),
        ],
    },
];

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// The explanation is wrong as soon as macOS changes one of these files.
    #[test]
    fn this_macos_has_the_jobs_and_no_periodic() {
        assert!(!Path::new("/usr/sbin/periodic").exists());
        for job in BACKGROUND_JOBS {
            let file = format!("/System/Library/LaunchDaemons/com.apple.{}.plist", job.name);
            assert!(Path::new(&file).exists(), "{file}");
            assert!(job.sources.iter().any(|source| source.title == file));
        }
    }
}
