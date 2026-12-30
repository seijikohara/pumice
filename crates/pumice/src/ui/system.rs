//! The settings and the apps of macOS that continue where Pumice ends.

use std::path::Path;

use gpui_kit::App;

const SETTINGS_SCHEME: &str = "x-apple.systempreferences:";
const ACTIVITY_MONITOR: &str = "/System/Applications/Utilities/Activity Monitor.app";

/// A part of macOS that Pumice can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    ActivityMonitor,
    BatterySettings,
    FileVaultSettings,
    FullDiskAccessSettings,
    LoginItemsSettings,
    SoftwareUpdate,
    TimeMachineSettings,
}

impl System {
    /// Returns the text of the button that opens the part.
    pub const fn label(self) -> &'static str {
        match self {
            Self::ActivityMonitor => "Open Activity Monitor",
            Self::BatterySettings => "Open the Battery settings",
            Self::FileVaultSettings => "Open the FileVault settings",
            Self::FullDiskAccessSettings => "Open the Full Disk Access settings",
            Self::LoginItemsSettings => "Open the Login Items settings",
            Self::SoftwareUpdate => "Open Software Update",
            Self::TimeMachineSettings => "Open the Time Machine settings",
        }
    }

    pub fn open(self, cx: &App) {
        let pane = match self {
            Self::ActivityMonitor => {
                cx.open_with_system(Path::new(ACTIVITY_MONITOR));
                return;
            }
            Self::BatterySettings => "com.apple.Battery-Settings.extension",
            Self::FileVaultSettings => "com.apple.settings.PrivacySecurity.extension?FileVault",
            Self::FullDiskAccessSettings => {
                "com.apple.settings.PrivacySecurity.extension?Privacy_AllFiles"
            }
            Self::LoginItemsSettings => "com.apple.LoginItems-Settings.extension",
            Self::SoftwareUpdate => "com.apple.Software-Update-Settings.extension",
            Self::TimeMachineSettings => "com.apple.Time-Machine-Settings.extension",
        };
        cx.open_url(&format!("{SETTINGS_SCHEME}{pane}"));
    }
}
