//! The maintenance tasks.
//!
//! The catalog contains only commands that exist on macOS 26 and that a manual
//! page, Apple, or a reliable article describes. `docs/maintenance.md` lists the
//! old procedures that the catalog leaves out.

use serde::{Deserialize, Serialize};

use crate::{
    command::FixedCommand,
    source::{Source, local, web},
};

/// The tool that manages the database of Launch Services. macOS has no link to it
/// in the search path.
const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Versions/A/Frameworks/LaunchServices.framework/Versions/A/Support/lsregister";
const KILLALL: &str = "/usr/bin/killall";
/// The tool that manages the index of Spotlight.
const MDUTIL: &str = "/usr/bin/mdutil";
/// The start of a line in which [`MDUTIL`] explains a failure.
const MDUTIL_ERROR: &str = "Error:";

/// Identifies a task. The history stores the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskId {
    /// Deletes the database of the apps and their file types.
    ResetLaunchServices,
    /// Deletes the font databases of the user.
    ResetFontDatabases,
    /// Reloads the previews and deletes the thumbnails.
    ResetQuickLook,
    /// Forgets the addresses of the servers.
    FlushDnsCache,
    /// Shows whether Spotlight indexes the disks.
    ShowSpotlightStatus,
    /// Deletes the Spotlight index of the startup disk.
    RebuildSpotlightIndex,
    /// Restarts the Finder.
    RestartFinder,
    /// Restarts the Dock.
    RestartDock,
    /// Restarts the menu bar and Control Center.
    RestartMenuBar,
    /// Restarts the audio system.
    RestartAudio,
    /// Lists the print jobs.
    ListPrintJobs,
    /// Cancels all print jobs.
    CancelPrintJobs,
    /// Lists the local snapshots of Time Machine.
    ListSnapshots,
    /// Deletes the local snapshots of Time Machine.
    DeleteSnapshots,
}

/// What a task does to the Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impact {
    /// The task only reads.
    ReadsOnly,
    /// A part of macOS starts again. No data disappears.
    Restarts,
    /// macOS deletes data that it creates again.
    Rebuilds,
    /// Data disappears that nothing creates again.
    Deletes,
}

/// What the user must do after a task or a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Afterwards {
    /// The result is visible at once.
    Nothing,
    /// The user must log out and log in again.
    LogOut,
    /// The user must restart the Mac.
    RestartMac,
}

/// A maintenance task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Task {
    /// The identity.
    pub id: TaskId,
    /// The name, such as "Restart the Finder".
    pub title: &'static str,
    /// The problem that the task solves.
    pub purpose: &'static str,
    /// What changes on the Mac.
    pub changes: &'static str,
    /// What the user loses.
    pub loses: &'static str,
    /// How the user returns to the state before.
    pub undo: &'static str,
    /// How the user finds out whether an interrupted task did its work.
    pub check: &'static str,
    /// The usual time.
    pub duration: &'static str,
    /// The kind of the change.
    pub impact: Impact,
    /// The step that completes the task.
    pub afterwards: Afterwards,
    /// Whether macOS asks for the password of an administrator.
    pub needs_administrator: bool,
    /// The commands in the order of their execution. A failure ends the task.
    pub commands: &'static [FixedCommand],
    /// The documents that prove the effect.
    pub sources: &'static [Source],
}

impl Task {
    /// Returns the commands as the user would write them in a terminal.
    pub fn shown_commands(&self) -> Vec<String> {
        let prefix = if self.needs_administrator {
            "sudo "
        } else {
            ""
        };
        let commands = self.commands.iter();
        commands
            .map(|command| format!("{prefix}{}", command.display()))
            .collect()
    }

    /// Returns the line of the output that explains a failure. The tool `mdutil` ends
    /// with the code 0 also after a failure, so its exit code is not sufficient.
    pub fn reported_failure<'a>(&self, output: &'a str) -> Option<&'a str> {
        if self
            .commands
            .iter()
            .all(|command| command.program != MDUTIL)
        {
            return None;
        }
        let mut lines = output.lines().map(str::trim);
        lines.find(|line| line.starts_with(MDUTIL_ERROR))
    }
}

/// All tasks.
pub const TASKS: &[Task] = &[
    Task {
        id: TaskId::ResetLaunchServices,
        title: "Reset the list of apps and file types",
        purpose: "Launch Services stores which apps are on the Mac and which files they open. An outdated list shows an app twice in Open With, or shows an app that you removed.",
        changes: "Deletes the Launch Services database. After the restart, macOS searches for apps and creates the database again. If a second copy of an app exists, for example on a connected disk, both copies appear again. Delete the extra copy or eject the disk first.",
        loses: "No files and no apps. Your choices of default apps are in a separate file that stays. Until macOS finishes the new database, files can open slowly or show a generic icon.",
        undo: "Not possible, and not necessary. macOS creates the database again.",
        check: "Restart the Mac, and look at the menu Open With of a file. If the menu still shows the wrong apps, run the task again.",
        duration: "A few seconds, a restart, and some minutes until the list is complete",
        impact: Impact::Rebuilds,
        afterwards: Afterwards::RestartMac,
        needs_administrator: false,
        commands: &[FixedCommand {
            program: LSREGISTER,
            arguments: &["-delete"],
        }],
        sources: &[
            local("lsregister -h on macOS 26.7"),
            web(
                "Fix LaunchServices problems with command tools",
                "https://eclecticlight.co/2026/08/04/fix-launchservices-problems-with-command-tools/",
            ),
        ],
    },
    Task {
        id: TaskId::ResetFontDatabases,
        title: "Reset the font databases",
        purpose: "macOS stores the registered fonts and their glyphs in databases. A damaged database shows wrong characters, or hides an installed font.",
        changes: "Deletes the font databases and font caches of your account. macOS creates them from the fonts in the standard font folders when you log in again.",
        loses: "The state in Font Book: disabled fonts become active, your font libraries disappear, and fonts outside the standard folders become inactive. The font files stay.",
        undo: "Not possible. Disable the fonts and add the libraries again in Font Book.",
        check: "Log in again, and look at the text with the wrong characters. If the characters are still wrong, run the task again.",
        duration: "A few seconds, and a new login",
        impact: Impact::Deletes,
        afterwards: Afterwards::LogOut,
        needs_administrator: false,
        commands: &[FixedCommand {
            program: "/usr/bin/atsutil",
            arguments: &["databases", "-removeUser"],
        }],
        sources: &[local("man atsutil")],
    },
    Task {
        id: TaskId::ResetQuickLook,
        title: "Reset Quick Look",
        purpose: "Quick Look creates the previews and the thumbnails of files. Its cache can show an old thumbnail, or a generic icon instead of a preview.",
        changes: "Reloads the list of preview extensions, and deletes the stored thumbnails. Quick Look creates each thumbnail again when a window shows the file.",
        loses: "Nothing. Folders with many images show their thumbnails more slowly at the first visit.",
        undo: "Not necessary. Quick Look fills its cache again.",
        check: "Look at the file with the wrong preview in the Finder. If the preview is still wrong, run the task again.",
        duration: "A few seconds",
        impact: Impact::Rebuilds,
        afterwards: Afterwards::Nothing,
        needs_administrator: false,
        commands: &[
            FixedCommand {
                program: "/usr/bin/qlmanage",
                arguments: &["-r"],
            },
            FixedCommand {
                program: "/usr/bin/qlmanage",
                arguments: &["-r", "cache"],
            },
        ],
        sources: &[
            local("man qlmanage"),
            local("qlmanage -h on macOS 26.7"),
            web(
                "Tackle QuickLook problems",
                "https://eclecticlight.co/2026/05/20/tackle-quicklook-problems/",
            ),
        ],
    },
    Task {
        id: TaskId::FlushDnsCache,
        title: "Clear the DNS cache",
        purpose: "macOS remembers the network address of each website. After a website moves to another server, the Mac can still use the old address.",
        changes: "Clears the stored addresses. The Mac asks the DNS server again at the next connection.",
        loses: "Nothing. The first connection to each website takes slightly longer. Open connections continue. A browser can keep its own list until you quit it.",
        undo: "Not necessary. The cache fills again.",
        check: "Open the website that did not load. If the website still does not load, run the task again.",
        duration: "A second",
        impact: Impact::Rebuilds,
        afterwards: Afterwards::Nothing,
        needs_administrator: true,
        commands: &[
            FixedCommand {
                program: "/usr/bin/dscacheutil",
                arguments: &["-flushcache"],
            },
            FixedCommand {
                program: KILLALL,
                arguments: &["-HUP", "mDNSResponder"],
            },
        ],
        sources: &[
            web(
                "Reset the DNS cache in OS X",
                "https://support.apple.com/en-us/101481",
            ),
            local("man dscacheutil"),
        ],
    },
    Task {
        id: TaskId::ShowSpotlightStatus,
        title: "Show the Spotlight status",
        purpose: "Spotlight finds only the files on disks with an index. The status shows whether macOS indexes each disk.",
        changes: "Nothing. The task only reads.",
        loses: "Nothing.",
        undo: "Not necessary.",
        check: "The task only reads, so nothing changed. To see the status, run the task again.",
        duration: "A second",
        impact: Impact::ReadsOnly,
        afterwards: Afterwards::Nothing,
        needs_administrator: false,
        commands: &[FixedCommand {
            program: MDUTIL,
            arguments: &["-s", "-a"],
        }],
        sources: &[local("man mdutil")],
    },
    Task {
        id: TaskId::RebuildSpotlightIndex,
        title: "Rebuild the Spotlight index",
        purpose: "A damaged index hides files that exist. A search in the Finder, in Mail, and in Spotlight then has gaps.",
        changes: "Deletes the search index of the startup disk. macOS reads all files again and creates a new index in the background.",
        loses: "No files. Until the new index is complete, searches find only a part of the files. The Mac works harder, gets warmer, and uses more of the battery.",
        undo: "Not possible, and not necessary. macOS creates the index again.",
        check: "Search for a file that Spotlight did not find. If the file is still missing after some hours, run the task again.",
        duration: "A second to start. The new index takes hours, or days on a full disk",
        impact: Impact::Rebuilds,
        afterwards: Afterwards::Nothing,
        needs_administrator: true,
        // The files of the user are on the data volume. The article reports a Mac
        // on which the root folder alone was not sufficient.
        commands: &[FixedCommand {
            program: MDUTIL,
            arguments: &["-E", "/", "/System/Volumes/Data"],
        }],
        sources: &[
            local("man mdutil"),
            web(
                "When and how to rebuild Spotlight indexes",
                "https://eclecticlight.co/2024/11/19/when-and-how-to-rebuild-spotlight-indexes/",
            ),
            web(
                "Rebuild the Spotlight index on your Mac",
                "https://support.apple.com/en-us/102321",
            ),
        ],
    },
    Task {
        id: TaskId::RestartFinder,
        title: "Restart the Finder",
        purpose: "The Finder shows the desktop, the folders, and their icons. A new start helps if a window does not respond, or if an icon or a file list is outdated.",
        changes: "Ends the Finder. macOS starts it again at once. The desktop icons disappear for a moment.",
        loses: "A copy, a move, or a download to a server that the Finder performs at this moment stops. Wait until these operations end.",
        undo: "Not necessary. The Finder opens again.",
        check: "Open a folder in the Finder. If the Finder does not respond, run the task again.",
        duration: "A few seconds",
        impact: Impact::Restarts,
        afterwards: Afterwards::Nothing,
        needs_administrator: false,
        commands: &[FixedCommand {
            program: KILLALL,
            arguments: &["Finder"],
        }],
        sources: &[
            local("man killall"),
            local("/System/Library/LaunchAgents/com.apple.Finder.plist (KeepAlive)"),
        ],
    },
    Task {
        id: TaskId::RestartDock,
        title: "Restart the Dock",
        purpose: "The Dock also draws Mission Control, the desktops, and the app switcher. A new start helps if one of them hangs or shows an outdated icon.",
        changes: "Ends the Dock. macOS starts it again at once. The Dock disappears for a moment.",
        loses: "Nothing. The items in the Dock stay.",
        undo: "Not necessary. The Dock opens again.",
        check: "Look at the Dock. If the Dock is missing or does not respond, run the task again.",
        duration: "A few seconds",
        impact: Impact::Restarts,
        afterwards: Afterwards::Nothing,
        needs_administrator: false,
        commands: &[FixedCommand {
            program: KILLALL,
            arguments: &["Dock"],
        }],
        sources: &[
            local("man killall"),
            local("/System/Library/LaunchAgents/com.apple.Dock.plist (KeepAlive)"),
        ],
    },
    Task {
        id: TaskId::RestartMenuBar,
        title: "Restart the menu bar",
        purpose: "Control Center and SystemUIServer draw the clock and the status icons of macOS. A new start helps if an icon is missing or does not respond.",
        changes: "Ends both programs. macOS starts them again at once. The icons at the right of the menu bar disappear for a moment.",
        loses: "Nothing.",
        undo: "Not necessary. The icons return.",
        check: "Look at the icons at the right of the menu bar. If an icon is missing or does not respond, run the task again.",
        duration: "A few seconds",
        impact: Impact::Restarts,
        afterwards: Afterwards::Nothing,
        needs_administrator: false,
        commands: &[FixedCommand {
            program: KILLALL,
            arguments: &["SystemUIServer", "ControlCenter"],
        }],
        sources: &[
            local("man killall"),
            local("/System/Library/LaunchAgents/com.apple.controlcenter.plist (KeepAlive)"),
            local("/System/Library/LaunchAgents/com.apple.SystemUIServer.plist (KeepAlive)"),
        ],
    },
    Task {
        id: TaskId::RestartAudio,
        title: "Restart the audio system",
        purpose: "The program coreaudiod connects the apps with the speakers and the microphones. A new start helps if there is no sound, or if a device does not appear.",
        changes: "Ends coreaudiod. macOS starts it again at once.",
        loses: "All sound stops for a moment. A recording or a call can end, so finish it first. Some apps play sound again only after you restart them.",
        undo: "Not necessary. The audio system starts again.",
        check: "Play a sound. If you do not hear the sound, run the task again.",
        duration: "A few seconds",
        impact: Impact::Restarts,
        afterwards: Afterwards::Nothing,
        needs_administrator: true,
        commands: &[FixedCommand {
            program: KILLALL,
            arguments: &["coreaudiod"],
        }],
        sources: &[
            web(
                "No rights to relaunch coreaudiod with launchctl (killall works)",
                "https://developer.apple.com/forums/thread/748228",
            ),
            local("man killall"),
        ],
    },
    Task {
        id: TaskId::ListPrintJobs,
        title: "Show the print jobs",
        purpose: "A print job that never ends blocks the jobs behind it. The list shows all waiting jobs. An empty result means that no job waits.",
        changes: "Nothing. The task only reads.",
        loses: "Nothing.",
        undo: "Not necessary.",
        check: "The task only reads, so nothing changed. To see the list, run the task again.",
        duration: "A second",
        impact: Impact::ReadsOnly,
        afterwards: Afterwards::Nothing,
        needs_administrator: false,
        commands: &[FixedCommand {
            program: "/usr/bin/lpstat",
            arguments: &["-o"],
        }],
        sources: &[local("man lpstat")],
    },
    Task {
        id: TaskId::CancelPrintJobs,
        title: "Cancel all print jobs",
        purpose: "A damaged job stays at the top of the queue, and no other job prints. An empty queue lets the printer start again.",
        changes: "Cancels the jobs of all users on all printers, and deletes their data. The printers and their settings stay.",
        loses: "Every waiting document. The original files stay, but you must print them again.",
        undo: "Not possible. Print the documents again.",
        check: "Run the task \"Show the print jobs\". If the list contains a job, cancel all print jobs again.",
        duration: "A second",
        impact: Impact::Deletes,
        afterwards: Afterwards::Nothing,
        needs_administrator: true,
        commands: &[FixedCommand {
            program: "/usr/bin/cancel",
            arguments: &["-a", "-x"],
        }],
        sources: &[
            local("man cancel"),
            local("/etc/cups/cupsd.conf.default (Cancel-Jobs)"),
        ],
    },
    Task {
        id: TaskId::ListSnapshots,
        title: "Show the local snapshots",
        purpose: "Time Machine keeps hourly snapshots on the startup disk. A snapshot holds the space of files that you deleted since then.",
        changes: "Nothing. The task only reads.",
        loses: "Nothing.",
        undo: "Not necessary.",
        check: "The task only reads, so nothing changed. To see the list, run the task again.",
        duration: "A second",
        impact: Impact::ReadsOnly,
        afterwards: Afterwards::Nothing,
        needs_administrator: false,
        commands: &[FixedCommand {
            program: "/usr/bin/tmutil",
            arguments: &["listlocalsnapshots", "/"],
        }],
        sources: &[local("man tmutil")],
    },
    Task {
        id: TaskId::DeleteSnapshots,
        title: "Delete the local snapshots",
        purpose: "The disk stays full after you delete large files, because a snapshot still contains them. macOS removes snapshots after 24 hours or when it needs space, but this can fail.",
        changes: "Deletes all local Time Machine snapshots of the startup disk. The backups on your backup disk stay.",
        loses: "You can no longer restore earlier versions and deleted files from this Mac. Only the versions on the backup disk remain.",
        undo: "Not possible. Time Machine creates new snapshots of the present state.",
        check: "Run the task \"Show the local snapshots\". If the list contains an old snapshot, delete the local snapshots again.",
        duration: "Some seconds for each snapshot",
        impact: Impact::Deletes,
        afterwards: Afterwards::Nothing,
        needs_administrator: true,
        commands: &[FixedCommand {
            program: "/usr/bin/tmutil",
            arguments: &["deletelocalsnapshots", "/"],
        }],
        sources: &[
            local("man tmutil"),
            web(
                "About Time Machine local snapshots",
                "https://support.apple.com/en-us/102154",
            ),
            web(
                "Why can purging snapshots fail?",
                "https://eclecticlight.co/2026/08/27/why-can-purging-snapshots-fail/",
            ),
        ],
    },
];

impl TaskId {
    /// Returns the description of the task.
    pub fn task(self) -> &'static Task {
        TASKS
            .iter()
            .find(|task| task.id == self)
            .expect("the catalog contains every task")
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, path::Path};

    use super::*;

    /// The tools that the users of Pumice did not allow. Pumice never needs them.
    const FORBIDDEN: [&str; 7] = [
        "csrutil", "spctl", "tccutil", "bputil", "kmutil", "kextload", "kextutil",
    ];

    #[test]
    fn each_task_is_in_the_catalog_once() {
        let ids: BTreeSet<TaskId> = TASKS.iter().map(|task| task.id).collect();
        assert_eq!(ids.len(), TASKS.len());
        for task in TASKS {
            assert_eq!(task.id.task(), task);
        }
    }

    #[test]
    fn each_program_is_a_protected_part_of_macos() {
        for command in TASKS.iter().flat_map(|task| task.commands) {
            let program = Path::new(command.program);
            assert!(program.is_file(), "{} is missing", command.program);
            assert!(
                program.starts_with("/usr/bin") || program.starts_with("/System"),
                "another program can replace {}",
                command.program
            );
            let name = program.file_name().unwrap().to_str().unwrap();
            assert!(!FORBIDDEN.contains(&name));
        }
    }

    #[test]
    fn a_terminal_needs_sudo_for_the_tasks_of_an_administrator() {
        for task in TASKS {
            let commands = task.shown_commands();
            assert_eq!(commands.len(), task.commands.len());
            for command in commands {
                assert_eq!(command.starts_with("sudo /"), task.needs_administrator);
            }
        }
    }

    #[test]
    fn each_task_explains_itself() {
        for task in TASKS {
            assert!(!task.commands.is_empty(), "{}", task.title);
            assert!(!task.sources.is_empty(), "{}", task.title);
            for text in [
                task.purpose,
                task.changes,
                task.loses,
                task.undo,
                task.check,
            ] {
                assert!(text.ends_with('.'), "{}: {text}", task.title);
            }
            assert!(task.check.contains(" again."), "{}", task.title);
            if task.impact == Impact::ReadsOnly {
                assert!(!task.needs_administrator);
                assert!(task.check.contains("nothing changed"), "{}", task.title);
                assert_eq!(task.afterwards, Afterwards::Nothing);
            }
        }
    }
}
