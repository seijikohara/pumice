//! Commands, key bindings, and menus.

use gpui_kit::{
    Action, App, ClickEvent, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, Window, actions,
    component::input,
};

/// The key context of the main window.
pub const WINDOW_CONTEXT: &str = "Pumice";
/// The key context of a list with rows that the user can select.
pub const LIST_CONTEXT: &str = "PumiceList";

/// The website of the project.
pub const WEBSITE: &str = env!("CARGO_PKG_REPOSITORY");

actions!(
    pumice,
    [
        /// Shows the version of the app.
        About,
        /// Shows the settings.
        ShowSettings,
        /// Closes the app.
        Quit,
        /// Hides the window.
        Hide,
        /// Hides the windows of all other apps.
        HideOthers,
        /// Shows the windows of all apps.
        ShowAll,
        /// Opens the website of the project.
        OpenWebsite,
        /// Closes the window.
        CloseWindow,
        /// Moves the window to the Dock.
        Minimize,
        /// Resizes the window to fit the screen.
        Zoom,
        /// Moves the keyboard focus to the search field of the page.
        Find,
        /// Shows the page with the health of the Mac.
        ShowHealth,
        /// Shows the page with the problems and their tasks.
        ShowSymptoms,
        /// Shows the page with the disk space.
        ShowDiskSpace,
        /// Shows the page with the hidden settings.
        ShowHiddenSettings,
        /// Shows the page with the startup items.
        ShowStartupItems,
        /// Shows the page with all changes.
        ShowHistory,
        /// Makes the text larger.
        LargerText,
        /// Makes the text smaller.
        SmallerText,
        /// Selects the original size of the text.
        ResetTextSize,
        /// Reads the content of the page again.
        Refresh,
        /// Shows all commands.
        ShowCommands,
        /// Measures the disk space.
        Measure,
        /// Moves the selected items to the Trash.
        MoveToTrash,
        /// Returns all hidden settings to their earlier values.
        ResetHiddenSettings,
        /// Moves the selection to the next row.
        SelectNext,
        /// Moves the selection to the previous row.
        SelectPrevious,
        /// Changes the selected row.
        Toggle,
    ]
);

/// Registers the commands that work without a window, the keys, and the menus.
pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &OpenWebsite, cx| cx.open_url(WEBSITE));

    let window = Some(WINDOW_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-,", ShowSettings, window),
        KeyBinding::new("cmd-w", CloseWindow, window),
        KeyBinding::new("cmd-m", Minimize, window),
        KeyBinding::new("cmd-f", Find, window),
        KeyBinding::new("cmd-1", ShowHealth, window),
        KeyBinding::new("cmd-2", ShowSymptoms, window),
        KeyBinding::new("cmd-3", ShowDiskSpace, window),
        KeyBinding::new("cmd-4", ShowHiddenSettings, window),
        KeyBinding::new("cmd-5", ShowStartupItems, window),
        KeyBinding::new("cmd-6", ShowHistory, window),
        KeyBinding::new("cmd-=", LargerText, window),
        // The key that types a plus sign needs Shift on most keyboards.
        KeyBinding::new("cmd-+", LargerText, window),
        KeyBinding::new("cmd--", SmallerText, window),
        KeyBinding::new("cmd-0", ResetTextSize, window),
        KeyBinding::new("cmd-r", Refresh, window),
        KeyBinding::new("cmd-k", ShowCommands, window),
        KeyBinding::new("shift-cmd-backspace", MoveToTrash, window),
    ]);

    let list = Some(LIST_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, list),
        KeyBinding::new("up", SelectPrevious, list),
        KeyBinding::new("space", Toggle, list),
    ]);
    cx.set_menus(menus());
}

/// Returns a click handler that runs `action`. Buttons, menus, and keys
/// therefore share one implementation.
pub fn dispatch(
    action: impl Action + Clone,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx)
}

fn menus() -> Vec<Menu> {
    let menu = |name: &'static str, items: Vec<MenuItem>| Menu::new(name).items(items);
    vec![
        menu(
            "Pumice",
            vec![
                MenuItem::action("About Pumice", About),
                MenuItem::separator(),
                MenuItem::action("Settings…", ShowSettings),
                MenuItem::separator(),
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Hide Pumice", Hide),
                MenuItem::action("Hide Others", HideOthers),
                MenuItem::action("Show All", ShowAll),
                MenuItem::separator(),
                MenuItem::action("Quit Pumice", Quit),
            ],
        ),
        menu(
            "File",
            vec![
                MenuItem::action("Measure Disk Space", Measure),
                MenuItem::action("Move Selection to Trash…", MoveToTrash),
                MenuItem::separator(),
                MenuItem::action("Reset Hidden Settings…", ResetHiddenSettings),
                MenuItem::separator(),
                MenuItem::action("Close Window", CloseWindow),
            ],
        ),
        menu(
            "Edit",
            vec![
                MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
                MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
                MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
                MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
                MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                MenuItem::action("Find", Find),
            ],
        ),
        menu(
            "View",
            vec![
                MenuItem::action("Health", ShowHealth),
                MenuItem::action("Symptoms", ShowSymptoms),
                MenuItem::action("Disk Space", ShowDiskSpace),
                MenuItem::action("Hidden Settings", ShowHiddenSettings),
                MenuItem::action("Startup Items", ShowStartupItems),
                MenuItem::action("History", ShowHistory),
                MenuItem::separator(),
                MenuItem::action("Larger Text", LargerText),
                MenuItem::action("Smaller Text", SmallerText),
                MenuItem::action("Original Text Size", ResetTextSize),
                MenuItem::separator(),
                MenuItem::action("Refresh", Refresh),
                MenuItem::action("All Commands…", ShowCommands),
            ],
        ),
        menu(
            "Window",
            vec![
                MenuItem::action("Minimize", Minimize),
                MenuItem::action("Zoom", Zoom),
            ],
        ),
        menu(
            "Help",
            vec![MenuItem::action("Pumice on GitHub", OpenWebsite)],
        ),
    ]
}
