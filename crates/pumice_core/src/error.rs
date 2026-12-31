//! The errors of both crates.

use std::{io, path::PathBuf};

/// Explains why a function failed, and what the user can do.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A command ended with an error.
    #[error("`{command}` failed. {message}")]
    Command {
        /// The command as the user would write it in a terminal.
        command: String,
        /// The explanation of the command.
        message: String,
    },
    /// A developer tool is not in the search path.
    #[error(
        "The command `{0}` is not installed. Install it, or add its folder to the PATH of your shell"
    )]
    NoTool(String),
    /// The user closed the window that asks for the password.
    #[error(
        "macOS did not get the password of an administrator, so nothing changed. Start the task again to enter it"
    )]
    NotAuthorized,
    /// The user canceled the function.
    #[error("You canceled the operation")]
    Canceled,
    /// Too many calls wait for the answer of the user to a question of macOS.
    #[error(
        "macOS waits for your answer to its question about the access to a folder. Answer the question, and try again"
    )]
    NoAnswer,
    /// A command printed something that this crate does not understand.
    #[error("The output of `{0}` has an unknown format. An update of Pumice can solve this")]
    UnknownOutput(String),
    /// The item is outside the folder that it was found in, or behind a link.
    #[error("{} is not a direct part of its folder, so Pumice did not touch it. Scan the folder again", .0.display())]
    OutsideFolder(PathBuf),
    /// Another item is at the path now.
    #[error("{} changed after the scan, so Pumice did not touch it. Scan the folder again", .0.display())]
    ChangedSinceScan(PathBuf),
    /// Another item uses the original path.
    #[error("{} exists again. Move it to another place, then put the item back", .0.display())]
    Occupied(PathBuf),
    /// The Trash does not contain the item, or another item has its name.
    #[error(
        "{} is not in the Trash anymore, so Pumice cannot put it back. A backup can contain it", .0.display()
    )]
    NotInTrash(PathBuf),
    /// macOS did not let Pumice read the Trash.
    #[error(
        "macOS did not let Pumice open the Trash. Give Full Disk Access to Pumice in the System Settings, or put the item back in the Finder"
    )]
    NoTrashAccess,
    /// Some items of a move did not return.
    #[error("{returned} of {total} items returned. {reason}")]
    NotAllReturned {
        /// The number of items at their original paths.
        returned: usize,
        /// The number of items that had to return.
        total: usize,
        /// The explanation for the first item that did not return.
        reason: Box<Error>,
    },
    /// An operation succeeded, but the history has no result for it.
    #[error("The change is complete, but Pumice could not write its result to the history. {0}")]
    NotRecorded(Box<Error>),
    /// Pumice moved nothing without a record of it.
    #[error("{} stays, because Pumice could not write its history", .0.display())]
    NoHistory(PathBuf),
    /// Pumice never moves this item to the Trash.
    #[error("Pumice does not move this item to the Trash. {0}")]
    NotRemovable(String),
    /// The folder contains the data of apps and tools, not the files of the user.
    #[error("Pumice does not search {} for large files. {reason}", path.display())]
    NotSearchable {
        /// The folder.
        path: PathBuf,
        /// Why Pumice does not search the folder, and what the user can do.
        reason: String,
    },
    /// macOS did not move the item to the Trash.
    #[error("{} did not move to the Trash. {message}", path.display())]
    Trash {
        /// The item.
        path: PathBuf,
        /// The explanation of macOS.
        message: String,
    },
    /// The setting does not offer this value.
    #[error("This setting does not have the value {0}. Select one of the listed values")]
    InvalidValue(String),
    /// macOS kept another value after a change.
    #[error(
        "The value of {0} did not change. A profile of your organization can control this setting"
    )]
    ValueNotKept(String),
    /// Only launch agents in the home folder can start and stop.
    #[error(
        "Pumice changes only the agents in your own LaunchAgents folder. Use the app that installed {0} to change it"
    )]
    NotOwnAgent(String),
    /// The label of the agent belongs to macOS.
    #[error("The name {0} belongs to macOS, so Pumice does not change it")]
    AppleAgent(String),
    /// launchd uses the label of the agent for another file.
    #[error(
        "macOS uses the name {label} for another file, {file}. Pumice changed nothing, because the change would affect that file"
    )]
    ForeignAgent {
        /// The label.
        label: String,
        /// The file that launchd uses.
        file: String,
    },
    /// The agent did not change, or Pumice returned it to its earlier state.
    #[error("{label} is in the same state as before. {reason}")]
    AgentStays {
        /// The label.
        label: String,
        /// The error of the first command that failed.
        reason: Box<Error>,
    },
    /// Only a part of the change of an agent succeeded.
    #[error(
        "The change of {label} is not complete. Look at its state in the list of startup items. {reason}"
    )]
    AgentUnclear {
        /// The label.
        label: String,
        /// The error of the first command that failed.
        reason: Box<Error>,
    },
    /// launchd needs more time than Pumice waits.
    #[error("macOS did not complete the change in time")]
    AgentTimeout,
    /// The file does not describe a launch agent.
    #[error("{} has no usable label, so macOS cannot start it. Remove the file, or install its app again", .0.display())]
    NoLabel(PathBuf),
    /// The history has nothing to undo under this number.
    #[error("This entry has nothing to undo")]
    NothingToUndo,
    /// The app folder does not contain an app.
    #[error("{} is not an app", .0.display())]
    NoApp(PathBuf),
    /// The operating system returned an error.
    #[error("{} is not accessible. {source}", path.display())]
    File {
        /// The file or the folder.
        path: PathBuf,
        /// The error of the operating system.
        source: io::Error,
    },
}

impl Error {
    /// Returns a function that adds the path to an error of the operating system.
    pub fn at(path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |source| Self::File { path, source }
    }
}
