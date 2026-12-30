//! The hidden settings.
//!
//! The catalog contains a setting only if a program of macOS 26.7 contains its
//! name, and if Apple or another document describes it. `docs/maintenance.md`
//! lists the settings that the catalog leaves out.

use serde::{Deserialize, Serialize};

use crate::{
    source::{Source, local, web},
    task::TaskId,
    value::Value,
};

/// The domain of the settings that all apps read.
const GLOBAL: &str = "NSGlobalDomain";
const FINDER: &str = "com.apple.finder";
const DOCK: &str = "com.apple.dock";
const SCREENSHOTS: &str = "com.apple.screencapture";

/// Identifies a setting. The history stores the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingId {
    /// Hidden files in the Finder.
    ShowHiddenFiles,
    /// Icons on the desktop.
    ShowDesktopIcons,
    /// The Quit command of the Finder.
    FinderQuitCommand,
    /// The animations of the Finder.
    DisableFinderAnimations,
    /// The `.DS_Store` files on network disks.
    NoNetworkMetadata,
    /// The time until the hidden Dock appears.
    DockDelay,
    /// The time of the animation of the hidden Dock.
    DockAnimation,
    /// Transparent icons of hidden apps.
    DimHiddenApps,
    /// Scroll gestures on the icons in the Dock.
    DockScrollGesture,
    /// Files that wait on the icons in the Dock.
    DockSpringLoading,
    /// A fixed size of the Dock.
    LockDockSize,
    /// The app switcher on all displays.
    SwitcherOnAllDisplays,
    /// Window shadows in screenshots.
    DisableScreenshotShadow,
    /// The file format of screenshots.
    ScreenshotFormat,
    /// The date in the names of screenshots.
    ScreenshotDate,
    /// The accent menu of a held key.
    AccentMenu,
    /// The time between two repeated characters.
    KeyRepeat,
    /// The time until a held key repeats.
    KeyRepeatDelay,
    /// Icons in the menus.
    MenuIcons,
    /// The distance between the icons in the menu bar.
    MenuBarSpacing,
    /// The space around the icons in the menu bar.
    MenuBarPadding,
    /// Window moves from every point of a window.
    DragWindows,
    /// The delay of the document icon in a title bar.
    TitleIconDelay,
    /// The first folder for new documents.
    SaveToICloud,
    /// The dialog after a crash.
    CrashDialog,
}

/// The part of macOS that a setting belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Area {
    /// The Finder and the desktop.
    Finder,
    /// The Dock and the app switcher.
    Dock,
    /// The screenshots.
    Screenshots,
    /// The keyboard.
    Keyboard,
    /// The menus and the menu bar.
    MenuBar,
    /// The windows and the dialogs.
    Windows,
}

/// Where macOS stores a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// The value applies to all Macs of the user.
    Any,
    /// The value applies to this Mac only.
    Current,
}

/// A value of the catalog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Constant {
    /// A Boolean value.
    Boolean(bool),
    /// A whole number.
    Integer(i64),
    /// A number with a fraction.
    Real(f64),
    /// A text.
    Text(&'static str),
}

impl From<Constant> for Value {
    fn from(constant: Constant) -> Self {
        match constant {
            Constant::Boolean(is_on) => Self::Boolean(is_on),
            Constant::Integer(number) => Self::Integer(number),
            Constant::Real(number) => Self::Real(number),
            Constant::Text(text) => Self::Text(text.to_owned()),
        }
    }
}

/// A value that the user can select.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    /// The name, such as "Fast".
    pub label: &'static str,
    /// The value.
    pub value: Constant,
}

/// The values that a setting accepts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// On or off.
    Switch,
    /// One of a list.
    Choices(&'static [Choice]),
}

/// The step that makes a change visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reload {
    /// macOS reads the value at the next use.
    Nothing,
    /// A task restarts the program that reads the value.
    Task(TaskId),
    /// Each app reads the value when it opens.
    ReopenApps,
    /// macOS reads the value at the login.
    LogOut,
}

/// A hidden setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    /// The identity.
    pub id: SettingId,
    /// The part of macOS.
    pub area: Area,
    /// The name. A switch does what the name says when it is on.
    pub title: &'static str,
    /// The effect, and the limits of the effect.
    pub description: &'static str,
    /// The domain in the user defaults.
    pub domain: &'static str,
    /// The name in the domain.
    pub key: &'static str,
    /// Where macOS stores the value.
    pub host: Host,
    /// The accepted values.
    pub kind: Kind,
    /// The behavior of macOS without a value.
    pub default: &'static str,
    /// The value that equals the behavior without a value, if it is known.
    pub default_value: Option<Constant>,
    /// The step that makes a change visible.
    pub reload: Reload,
    /// The documents, and the program that contains the name.
    pub sources: &'static [Source],
}

const fn choice(label: &'static str, value: Constant) -> Choice {
    Choice { label, value }
}

/// The documentation of many settings, with pictures of their effects.
const fn macos_defaults(url: &'static str) -> Source {
    web("macOS defaults list", url)
}

const DOTFILES: Source = web(
    "Sensible defaults for macOS",
    "https://github.com/mathiasbynens/dotfiles/blob/main/.macos",
);

/// All hidden settings.
pub const SETTINGS: &[Setting] = &[
    Setting {
        id: SettingId::ShowHiddenFiles,
        area: Area::Finder,
        title: "Show hidden files",
        description: "The Finder shows files whose names start with a dot, and the hidden system folders. Command-Shift-Period in a Finder window changes the same setting.",
        domain: FINDER,
        key: "AppleShowAllFiles",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: the Finder hides these files",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::Task(TaskId::RestartFinder),
        sources: &[
            local("Finder on macOS 26.7"),
            macos_defaults("https://macos-defaults.com/finder/appleshowallfiles.html"),
        ],
    },
    Setting {
        id: SettingId::ShowDesktopIcons,
        area: Area::Finder,
        title: "Show icons on the desktop",
        description: "When this is off, the desktop shows no files and no disks. The files stay in the Desktop folder, and you can open the folder in the Finder.",
        domain: FINDER,
        key: "CreateDesktop",
        host: Host::Any,
        kind: Kind::Switch,
        default: "On: the desktop shows its files",
        default_value: Some(Constant::Boolean(true)),
        reload: Reload::Task(TaskId::RestartFinder),
        sources: &[
            local("Finder on macOS 26.7"),
            macos_defaults("https://macos-defaults.com/desktop/createdesktop.html"),
        ],
    },
    Setting {
        id: SettingId::FinderQuitCommand,
        area: Area::Finder,
        title: "Add a Quit command to the Finder",
        description: "The Finder menu gets the command Quit Finder with the shortcut Command-Q. While the Finder is not open, the desktop shows no icons. A click on the Finder in the Dock opens it again.",
        domain: FINDER,
        key: "QuitMenuItem",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: the menu has no Quit command",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::Task(TaskId::RestartFinder),
        sources: &[
            local("Finder on macOS 26.7"),
            macos_defaults("https://macos-defaults.com/finder/quitmenuitem.html"),
        ],
    },
    Setting {
        id: SettingId::DisableFinderAnimations,
        area: Area::Finder,
        title: "Turn off the animations of the Finder",
        description: "Finder windows and the Get Info window open without an animation.",
        domain: FINDER,
        key: "DisableAllAnimations",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: the Finder shows its animations",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::Task(TaskId::RestartFinder),
        sources: &[local("Finder on macOS 26.7"), DOTFILES],
    },
    Setting {
        id: SettingId::NoNetworkMetadata,
        area: Area::Finder,
        title: "Do not use .DS_Store files on network disks",
        description: "The Finder neither reads nor writes .DS_Store files on network disks, so large folders open faster. The Finder no longer remembers the view and the icon positions of these folders.",
        domain: "com.apple.desktopservices",
        key: "DSDontWriteNetworkStores",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: the Finder stores the view of each folder",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::LogOut,
        sources: &[
            web(
                "Adjust SMB browsing behavior in macOS",
                "https://support.apple.com/en-us/102064",
            ),
            local("DesktopServicesPriv on macOS 26.7"),
        ],
    },
    Setting {
        id: SettingId::DockDelay,
        area: Area::Dock,
        title: "Delay of the hidden Dock",
        description: "The time that the pointer must rest at the edge of the screen before the Dock appears. The setting has an effect only if the Dock hides automatically.",
        domain: DOCK,
        key: "autohide-delay",
        host: Host::Any,
        kind: Kind::Choices(&[
            choice("None", Constant::Real(0.0)),
            choice("Half a second", Constant::Real(0.5)),
            choice("One second", Constant::Real(1.0)),
        ]),
        default: "0.2 seconds",
        default_value: None,
        reload: Reload::Task(TaskId::RestartDock),
        sources: &[
            local("Dock on macOS 26.7"),
            macos_defaults("https://macos-defaults.com/dock/autohide-delay.html"),
        ],
    },
    Setting {
        id: SettingId::DockAnimation,
        area: Area::Dock,
        title: "Animation of the hidden Dock",
        description: "The time that the Dock needs to move in and out. The setting has an effect only if the Dock hides automatically.",
        domain: DOCK,
        key: "autohide-time-modifier",
        host: Host::Any,
        kind: Kind::Choices(&[
            choice("None", Constant::Real(0.0)),
            choice("Fast", Constant::Real(0.25)),
            choice("Standard", Constant::Real(0.5)),
            choice("Slow", Constant::Real(1.0)),
        ]),
        default: "0.5 seconds",
        default_value: Some(Constant::Real(0.5)),
        reload: Reload::Task(TaskId::RestartDock),
        sources: &[
            local("Dock on macOS 26.7"),
            macos_defaults("https://macos-defaults.com/dock/autohide-time-modifier.html"),
        ],
    },
    Setting {
        id: SettingId::DimHiddenApps,
        area: Area::Dock,
        title: "Dim the icons of hidden apps",
        description: "The Dock shows an app that you hid with Command-H as a transparent icon.",
        domain: DOCK,
        key: "showhidden",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: all open apps look the same",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::Task(TaskId::RestartDock),
        sources: &[local("Dock on macOS 26.7"), DOTFILES],
    },
    Setting {
        id: SettingId::DockScrollGesture,
        area: Area::Dock,
        title: "Scroll on a Dock icon to show its windows",
        description: "Scroll up on an app in the Dock to show all its windows. Scroll up on a folder to open its stack.",
        domain: DOCK,
        key: "scroll-to-open",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: a scroll gesture has no effect",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::Task(TaskId::RestartDock),
        sources: &[
            local("Dock on macOS 26.7"),
            macos_defaults("https://macos-defaults.com/dock/scroll-to-open.html"),
        ],
    },
    Setting {
        id: SettingId::DockSpringLoading,
        area: Area::Dock,
        title: "Hold a file over a Dock icon to open the app",
        description: "Drag a file onto an app in the Dock and wait. The app opens, and you can drop the file into one of its windows.",
        domain: DOCK,
        key: "enable-spring-load-actions-on-all-items",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: only folders react to a waiting file",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::Task(TaskId::RestartDock),
        sources: &[
            local("Dock on macOS 26.7"),
            macos_defaults(
                "https://macos-defaults.com/misc/enable-spring-load-actions-on-all-items.html",
            ),
        ],
    },
    Setting {
        id: SettingId::LockDockSize,
        area: Area::Dock,
        title: "Lock the size of the Dock",
        description: "The separator of the Dock no longer changes the size, so an accidental drag has no effect. Turn this off to change the size again.",
        domain: DOCK,
        key: "size-immutable",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: a drag of the separator changes the size",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::Task(TaskId::RestartDock),
        sources: &[
            web(
                "Dock (Device Management)",
                "https://developer.apple.com/documentation/devicemanagement/dock",
            ),
            local("Dock on macOS 26.7"),
        ],
    },
    Setting {
        id: SettingId::SwitcherOnAllDisplays,
        area: Area::Dock,
        title: "Show the app switcher on all displays",
        description: "Command-Tab shows the list of open apps on each connected display instead of one.",
        domain: DOCK,
        key: "appswitcher-all-displays",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: one display shows the app switcher",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::Task(TaskId::RestartDock),
        sources: &[
            local("Dock on macOS 26.7"),
            web(
                "App switcher on all displays",
                "https://gist.github.com/jthodge/c4ba15a78fb29671dfa072fe279355f0",
            ),
        ],
    },
    Setting {
        id: SettingId::DisableScreenshotShadow,
        area: Area::Screenshots,
        title: "Capture windows without their shadow",
        description: "A screenshot of one window contains only the window. The transparent border with the shadow disappears, so the image is smaller.",
        domain: SCREENSHOTS,
        key: "disable-shadow",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: the image contains the shadow",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::Nothing,
        sources: &[
            local("screencapture on macOS 26.7"),
            macos_defaults("https://macos-defaults.com/screenshots/disable-shadow.html"),
        ],
    },
    Setting {
        id: SettingId::ScreenshotFormat,
        area: Area::Screenshots,
        title: "File format of screenshots",
        description: "PNG keeps every pixel. JPEG and HEIC files are smaller, but text looks less sharp, and JPEG has no transparency. Existing screenshots stay as they are.",
        domain: SCREENSHOTS,
        key: "type",
        host: Host::Any,
        kind: Kind::Choices(&[
            choice("PNG", Constant::Text("png")),
            choice("JPEG", Constant::Text("jpg")),
            choice("HEIC", Constant::Text("heic")),
            choice("TIFF", Constant::Text("tiff")),
            choice("PDF", Constant::Text("pdf")),
        ]),
        default: "PNG",
        default_value: Some(Constant::Text("png")),
        reload: Reload::Nothing,
        sources: &[
            local("screencaptureui on macOS 26.7"),
            local("man screencapture (-t)"),
            macos_defaults("https://macos-defaults.com/screenshots/type.html"),
        ],
    },
    Setting {
        id: SettingId::ScreenshotDate,
        area: Area::Screenshots,
        title: "Add the date to the names of screenshots",
        description: "When this is off, macOS numbers the files: Screenshot, Screenshot 1, Screenshot 2.",
        domain: SCREENSHOTS,
        key: "include-date",
        host: Host::Any,
        kind: Kind::Switch,
        default: "On: each name contains the date and the time",
        default_value: Some(Constant::Boolean(true)),
        reload: Reload::Nothing,
        sources: &[
            local("screencapture on macOS 26.7"),
            macos_defaults("https://macos-defaults.com/screenshots/include-date.html"),
        ],
    },
    Setting {
        id: SettingId::AccentMenu,
        area: Area::Keyboard,
        title: "Show accents while you hold a key",
        description: "When this is off, a held letter key repeats its character, as in a code editor. You then type accents with the Option key.",
        domain: GLOBAL,
        key: "ApplePressAndHoldEnabled",
        host: Host::Any,
        kind: Kind::Switch,
        default: "On: a held key shows the accents",
        default_value: Some(Constant::Boolean(true)),
        reload: Reload::ReopenApps,
        sources: &[
            local("AppKit on macOS 26.7"),
            macos_defaults("https://macos-defaults.com/keyboard/applepressandholdenabled.html"),
        ],
    },
    Setting {
        id: SettingId::KeyRepeat,
        area: Area::Keyboard,
        title: "Speed of repeated characters",
        description: "The time between two characters while you hold a key. The Keyboard settings of macOS offer 30 milliseconds as the fastest value. This setting also offers 15 milliseconds. A move of the slider in the Keyboard settings replaces the value.",
        domain: GLOBAL,
        key: "KeyRepeat",
        host: Host::Any,
        // One step takes 15 milliseconds.
        kind: Kind::Choices(&[
            choice("Every 15 milliseconds", Constant::Integer(1)),
            choice("Every 30 milliseconds", Constant::Integer(2)),
            choice("Every 90 milliseconds", Constant::Integer(6)),
        ]),
        default: "The speed that macOS selects",
        default_value: None,
        reload: Reload::LogOut,
        sources: &[
            local("HIToolbox on macOS 26.7"),
            web(
                "Mac keyboard speed (units and limits)",
                "https://dev.classmethod.jp/articles/mac-keyboard-speed-2/",
            ),
        ],
    },
    Setting {
        id: SettingId::KeyRepeatDelay,
        area: Area::Keyboard,
        title: "Delay until a key repeats",
        description: "The time that you hold a key before its character repeats. The Keyboard settings of macOS offer 225 milliseconds as the shortest value. With a very short delay, a slow key press types a character twice.",
        domain: GLOBAL,
        key: "InitialKeyRepeat",
        host: Host::Any,
        // One step takes 15 milliseconds.
        kind: Kind::Choices(&[
            choice("150 milliseconds", Constant::Integer(10)),
            choice("225 milliseconds", Constant::Integer(15)),
            choice("375 milliseconds", Constant::Integer(25)),
        ]),
        default: "The delay that macOS selects",
        default_value: None,
        reload: Reload::LogOut,
        sources: &[
            local("HIToolbox on macOS 26.7"),
            web(
                "Mac keyboard speed (units and limits)",
                "https://dev.classmethod.jp/articles/mac-keyboard-speed-2/",
            ),
        ],
    },
    Setting {
        id: SettingId::MenuIcons,
        area: Area::MenuBar,
        title: "Show icons in the menus",
        description: "macOS 26 adds an icon to many commands in the menus. When this is off, the menus show only text. Apps that draw their own menus ignore the setting, and Safari follows it only from macOS 26.4.",
        domain: GLOBAL,
        key: "NSMenuEnableActionImages",
        host: Host::Any,
        kind: Kind::Switch,
        default: "On: the menus show icons",
        default_value: Some(Constant::Boolean(true)),
        reload: Reload::ReopenApps,
        sources: &[
            web(
                "What to do about those menu item icons in macOS 26 Tahoe",
                "https://daringfireball.net/2026/03/what_to_do_about_those_menu_item_icons_in_macos_26_tahoe",
            ),
            local("AppKit on macOS 26.7"),
        ],
    },
    Setting {
        id: SettingId::MenuBarSpacing,
        area: Area::MenuBar,
        title: "Distance between the icons in the menu bar",
        description: "A smaller distance shows more icons, which helps on a Mac with a notch. Use the same step for the space around the icons.",
        domain: GLOBAL,
        key: "NSStatusItemSpacing",
        host: Host::Current,
        kind: Kind::Choices(MENU_BAR_STEPS),
        default: "16 points",
        default_value: Some(Constant::Integer(16)),
        reload: Reload::LogOut,
        sources: &[MENU_BAR_ARTICLE, local("AppKit on macOS 26.7")],
    },
    Setting {
        id: SettingId::MenuBarPadding,
        area: Area::MenuBar,
        title: "Space around the icons in the menu bar",
        description: "The width of the highlight around an icon that you click. A smaller space shows more icons. Use the same step for the distance between the icons.",
        domain: GLOBAL,
        key: "NSStatusItemSelectionPadding",
        host: Host::Current,
        kind: Kind::Choices(MENU_BAR_STEPS),
        default: "The width that macOS selects",
        default_value: None,
        reload: Reload::LogOut,
        sources: &[MENU_BAR_ARTICLE, local("AppKit on macOS 26.7")],
    },
    Setting {
        id: SettingId::DragWindows,
        area: Area::Windows,
        title: "Move a window from every point",
        description: "Hold Control and Command, and drag any part of a window. Some apps with their own window design ignore the setting.",
        domain: GLOBAL,
        key: "NSWindowShouldDragOnGesture",
        host: Host::Any,
        kind: Kind::Switch,
        default: "Off: only the title bar and the toolbar move a window",
        default_value: Some(Constant::Boolean(false)),
        reload: Reload::LogOut,
        sources: &[
            local("AppKit on macOS 26.7"),
            web(
                "Drag a window with a gesture",
                "https://forums.macrumors.com/threads/drag-a-window-with-gesture.2351653/",
            ),
        ],
    },
    Setting {
        id: SettingId::TitleIconDelay,
        area: Area::Windows,
        title: "Delay of the document icon in a title bar",
        description: "The time that the pointer must rest on the title of a window before the icon of its file or folder appears. You can drag this icon to copy or move the file.",
        domain: GLOBAL,
        key: "NSToolbarTitleViewRolloverDelay",
        host: Host::Any,
        kind: Kind::Choices(&[
            choice("None", Constant::Real(0.0)),
            choice("Half a second", Constant::Real(0.5)),
            choice("One second", Constant::Real(1.0)),
        ]),
        default: "0.5 seconds",
        default_value: Some(Constant::Real(0.5)),
        reload: Reload::ReopenApps,
        sources: &[
            local("AppKit on macOS 26.7"),
            macos_defaults(
                "https://macos-defaults.com/finder/nstoolbartitleviewrolloverdelay.html",
            ),
        ],
    },
    Setting {
        id: SettingId::SaveToICloud,
        area: Area::Windows,
        title: "Offer iCloud first for new documents",
        description: "When this is off, the dialog for a new document starts with a folder on this Mac. You can still select iCloud Drive in the dialog.",
        domain: GLOBAL,
        key: "NSDocumentSaveNewDocumentsToCloud",
        host: Host::Any,
        kind: Kind::Switch,
        default: "On: the dialog starts with iCloud Drive",
        default_value: Some(Constant::Boolean(true)),
        reload: Reload::ReopenApps,
        sources: &[
            local("AppKit on macOS 26.7"),
            macos_defaults(
                "https://macos-defaults.com/finder/nsdocumentsavenewdocumentstocloud.html",
            ),
        ],
    },
    Setting {
        id: SettingId::CrashDialog,
        area: Area::Windows,
        title: "Dialog after a crash",
        description: "The dialog for developers shows the technical report. Without a dialog, an app that crashes disappears without a message.",
        domain: "com.apple.CrashReporter",
        key: "DialogType",
        host: Host::Any,
        kind: Kind::Choices(&[
            choice("Standard", Constant::Text("crashreport")),
            choice("For developers", Constant::Text("developer")),
            choice("No dialog", Constant::Text("none")),
        ]),
        default: "Standard: a dialog offers to open the app again",
        default_value: Some(Constant::Text("crashreport")),
        reload: Reload::Nothing,
        sources: &[local("ReportCrash on macOS 26.7"), DOTFILES],
    },
];

/// The steps for the icons in the menu bar, in points.
const MENU_BAR_STEPS: &[Choice] = &[
    choice("Very narrow", Constant::Integer(4)),
    choice("Narrow", Constant::Integer(8)),
    choice("Medium", Constant::Integer(12)),
    choice("Wide", Constant::Integer(16)),
];

const MENU_BAR_ARTICLE: Source = web(
    "How to stop menu bar items being hidden behind the MacBook Pro notch",
    "https://9to5mac.com/2026/05/22/how-to-stop-menu-bar-items-being-hidden-behind-the-macbook-pro-notch/",
);

impl SettingId {
    /// Returns the description of the setting.
    pub fn setting(self) -> &'static Setting {
        SETTINGS
            .iter()
            .find(|setting| setting.id == self)
            .expect("the catalog contains every setting")
    }
}

impl Setting {
    /// Returns whether the setting accepts the value.
    pub fn accepts(&self, value: &Value) -> bool {
        match self.kind {
            Kind::Switch => matches!(value, Value::Boolean(_)),
            Kind::Choices(choices) => choices
                .iter()
                .any(|choice| Value::from(choice.value) == *value),
        }
    }

    /// Returns the arguments of `defaults` that store a value, or that remove the
    /// value for `None`.
    pub fn write_arguments(&self, value: Option<&Value>) -> Vec<String> {
        let mut arguments = self.host_arguments();
        arguments.push(if value.is_some() { "write" } else { "delete" }.to_owned());
        arguments.extend([self.domain.to_owned(), self.key.to_owned()]);
        arguments.extend(value.map(Value::arguments).unwrap_or_default());
        arguments
    }

    /// Returns the arguments of `defaults` that print all values of the domain.
    pub fn read_arguments(&self) -> Vec<String> {
        let mut arguments = self.host_arguments();
        arguments.extend(["export", self.domain, "-"].map(str::to_owned));
        arguments
    }

    fn host_arguments(&self) -> Vec<String> {
        match self.host {
            Host::Any => Vec::new(),
            Host::Current => vec!["-currentHost".to_owned()],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn each_setting_is_in_the_catalog_once() {
        let ids: BTreeSet<SettingId> = SETTINGS.iter().map(|setting| setting.id).collect();
        let keys: BTreeSet<(&str, &str)> = SETTINGS
            .iter()
            .map(|setting| (setting.domain, setting.key))
            .collect();
        assert_eq!(ids.len(), SETTINGS.len());
        assert_eq!(keys.len(), SETTINGS.len());
        for setting in SETTINGS {
            assert_eq!(setting.id.setting(), setting);
        }
    }

    #[test]
    fn no_change_needs_a_task_that_deletes_data() {
        // The page of the settings starts these tasks without a question.
        for setting in SETTINGS {
            if let Reload::Task(id) = setting.reload {
                assert_eq!(
                    id.task().impact,
                    crate::Impact::Restarts,
                    "{}",
                    setting.title
                );
            }
        }
    }

    #[test]
    fn the_known_default_is_one_of_the_values() {
        for setting in SETTINGS {
            if let Some(default) = setting.default_value {
                assert!(setting.accepts(&default.into()), "{}", setting.title);
            }
            assert!(!setting.sources.is_empty(), "{}", setting.title);
        }
    }

    #[test]
    fn a_setting_rejects_other_values() {
        let format = SettingId::ScreenshotFormat.setting();
        assert!(format.accepts(&Value::Text("heic".into())));
        assert!(!format.accepts(&Value::Text("exe".into())));
        assert!(!format.accepts(&Value::Boolean(true)));
        let files = SettingId::ShowHiddenFiles.setting();
        assert!(!files.accepts(&Value::Integer(1)));
    }

    #[test]
    fn a_value_for_this_mac_has_its_own_option() {
        let spacing = SettingId::MenuBarSpacing.setting();
        assert_eq!(
            spacing.write_arguments(Some(&Value::Integer(8))),
            [
                "-currentHost",
                "write",
                "NSGlobalDomain",
                "NSStatusItemSpacing",
                "-int",
                "8"
            ]
        );
        assert_eq!(
            SettingId::ScreenshotFormat.setting().write_arguments(None),
            ["delete", "com.apple.screencapture", "type"]
        );
    }
}
