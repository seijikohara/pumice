//! The problems that lead to a task.

use crate::task::TaskId;

/// A part of Pumice that helps with a problem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remedy {
    /// A maintenance task.
    Task(TaskId),
    /// The check of the signature of an app.
    CheckApp,
    /// The search for damaged preferences files.
    CheckPreferences,
    /// The disk space.
    DiskSpace,
    /// The startup items.
    StartupItems,
    /// The health of the Mac.
    Health,
}

/// A problem in the words of a user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Symptom {
    /// A stable name.
    pub id: &'static str,
    /// The problem.
    pub title: &'static str,
    /// The usual cause, and what to check first.
    pub advice: &'static str,
    /// The remedies. The first one has the smallest effect on the Mac.
    pub remedies: &'static [Remedy],
}

/// All problems.
pub const SYMPTOMS: &[Symptom] = &[
    Symptom {
        id: "open-with",
        title: "Open With shows an app twice, or shows an app that I removed",
        advice: "macOS lists every copy of an app, also the copies on external disks and in backups. Eject these disks and delete extra copies first. Reset the list if the wrong entry stays.",
        remedies: &[Remedy::Task(TaskId::ResetLaunchServices)],
    },
    Symptom {
        id: "spotlight",
        title: "Spotlight does not find a file",
        advice: "Look at the status first. An index that macOS still creates has gaps, so wait until it is complete. Also check the excluded folders under Search Privacy in the Spotlight settings.",
        remedies: &[
            Remedy::Task(TaskId::ShowSpotlightStatus),
            Remedy::Task(TaskId::RebuildSpotlightIndex),
        ],
    },
    Symptom {
        id: "preview",
        title: "A file has an old preview, or no preview",
        advice: "A preview of a special file type comes from its app. Open the app once, so that macOS finds its preview extension. Then reset Quick Look.",
        remedies: &[
            Remedy::Task(TaskId::ResetQuickLook),
            Remedy::Task(TaskId::RestartFinder),
        ],
    },
    Symptom {
        id: "icon",
        title: "An app or a file has the wrong icon",
        advice: "The Finder and the Dock can keep an old icon after an update. A restart of the program that shows the icon often solves this. A new installation of the app helps if only one app is affected.",
        remedies: &[
            Remedy::Task(TaskId::RestartFinder),
            Remedy::Task(TaskId::RestartDock),
            Remedy::Task(TaskId::ResetLaunchServices),
        ],
    },
    Symptom {
        id: "font",
        title: "Text has wrong characters, or a font is missing",
        advice: "Open Font Book first, and check that the font is active. Quit and open the app again. Reset the databases only if the problem occurs in several apps.",
        remedies: &[Remedy::Task(TaskId::ResetFontDatabases)],
    },
    Symptom {
        id: "website",
        title: "A website does not open on this Mac, but it opens on another device",
        advice: "The Mac can still use an old address of the website. If no website opens, check the network connection instead.",
        remedies: &[Remedy::Task(TaskId::FlushDnsCache)],
    },
    Symptom {
        id: "sound",
        title: "There is no sound, or a microphone is missing",
        advice: "Check the output device and the volume in the Sound settings first. Disconnect and connect an external device again.",
        remedies: &[Remedy::Task(TaskId::RestartAudio)],
    },
    Symptom {
        id: "printer",
        title: "The printer does not print, and the jobs wait",
        advice: "Check that the printer is on, has paper, and is not paused. A damaged job at the top of the queue blocks all other jobs.",
        remedies: &[
            Remedy::Task(TaskId::ListPrintJobs),
            Remedy::Task(TaskId::CancelPrintJobs),
        ],
    },
    Symptom {
        id: "finder",
        title: "The Finder does not respond, or the desktop is empty",
        advice: "Wait until a running copy ends, because a restart of the Finder stops it.",
        remedies: &[Remedy::Task(TaskId::RestartFinder)],
    },
    Symptom {
        id: "dock",
        title: "The Dock, Mission Control, or the app switcher hangs",
        advice: "One program draws all three. Your windows and your apps stay open during its restart.",
        remedies: &[Remedy::Task(TaskId::RestartDock)],
    },
    Symptom {
        id: "menu-bar",
        title: "The clock or a status icon is missing in the menu bar",
        advice: "On a Mac with a notch, macOS hides icons that have no space. Quit some menu bar apps first. For the icon of another app, restart that app.",
        remedies: &[Remedy::Task(TaskId::RestartMenuBar)],
    },
    Symptom {
        id: "disk-full",
        title: "The disk is full, although I deleted files",
        advice: "Deleted files use space until you empty the Trash. After that, a local snapshot can still contain them.",
        remedies: &[
            Remedy::DiskSpace,
            Remedy::Task(TaskId::ListSnapshots),
            Remedy::Task(TaskId::DeleteSnapshots),
        ],
    },
    Symptom {
        id: "app-start",
        title: "An app does not open, or macOS says that it is damaged",
        advice: "The check compares the app with the signature of its developer. If the signature is not valid, delete the app and download it again from its developer.",
        remedies: &[Remedy::CheckApp, Remedy::CheckPreferences],
    },
    Symptom {
        id: "app-settings",
        title: "An app forgets its settings, or quits when it opens",
        advice: "An app cannot read a damaged preferences file, and starts with its standard settings. The search only reads the files.",
        remedies: &[Remedy::CheckPreferences],
    },
    Symptom {
        id: "slow",
        title: "The Mac is slow, or slow after the login",
        advice: "Look for a full disk, a high memory pressure, and programs that start at login. Cleaning caches does not make a Mac faster, because macOS must create them again.",
        remedies: &[Remedy::Health, Remedy::StartupItems, Remedy::DiskSpace],
    },
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::task::{Impact, TASKS};

    #[test]
    fn each_task_helps_with_a_problem() {
        let used: BTreeSet<TaskId> = SYMPTOMS
            .iter()
            .flat_map(|symptom| symptom.remedies)
            .filter_map(|remedy| match remedy {
                Remedy::Task(id) => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(used.len(), TASKS.len());
    }

    #[test]
    fn a_task_that_only_reads_comes_before_a_change() {
        for symptom in SYMPTOMS {
            let reads: Vec<bool> = symptom
                .remedies
                .iter()
                .filter_map(|remedy| match remedy {
                    Remedy::Task(id) => Some(id.task().impact == Impact::ReadsOnly),
                    _ => None,
                })
                .collect();
            assert!(reads.is_sorted_by(|a, b| a >= b), "{}", symptom.id);
        }
    }

    #[test]
    fn the_names_are_unique() {
        let ids: BTreeSet<&str> = SYMPTOMS.iter().map(|symptom| symptom.id).collect();
        assert_eq!(ids.len(), SYMPTOMS.len());
    }
}
