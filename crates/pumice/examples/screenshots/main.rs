//! Renders the window with an invented Mac and saves the images.
//!
//! The example uses the headless renderer of GPUI, so it needs no permission to
//! record the screen. The images contain no data of this Mac, and no step of the
//! example changes it.
//!
//! ```sh
//! cargo run --package pumice --example screenshots -- docs/images
//! ```
//!
//! A name after the folder renders only the scenes whose names contain it. With
//! `--all`, the example also renders the states that the documentation does not
//! show.

use std::{fs::File, io::BufWriter, ops::Range, path::Path, sync::Arc};

use anyhow::{Context as _, Result, ensure};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, HeadlessAppContext, KeyUpEvent,
    Keystroke, Pixels, PlatformInput, Size, Window, WindowAppearance, base::Root, px, size,
};
use image::{
    DynamicImage, RgbaImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use pumice::{
    actions,
    assets::Assets,
    model::{Destination, Job, Model, Page},
    settings::{Settings, Values},
    testing::InventedMac,
    theme,
    ui::Shell,
};
use pumice_core::{SettingId, TaskId, Value, location};
use pumice_macos::FileQuery;

const WINDOW: Size<Pixels> = size(px(1_280.), px(800.));
/// The size for the scenes whose names start with [`SMALL`].
const SMALLEST_WINDOW: Size<Pixels> = size(px(960.), px(600.));
const SMALL: &str = "small-";
/// The home folder of the invented Mac. It does not exist on this Mac.
const HOME: &str = "/Users/mina";

/// Changes the window before the picture.
type Act = fn(&mut Scene<'_>) -> Result<()>;

/// A window with the invented Mac.
struct Scene<'a> {
    cx: &'a mut HeadlessAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    mac: Arc<InventedMac>,
}

impl Scene<'_> {
    fn show(&mut self, destination: Destination) -> Result<()> {
        let shell = self.shell.clone();
        self.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.show(destination, window, cx));
        })
    }

    fn model(&mut self, act: impl FnOnce(&mut Model, &mut Context<Model>)) -> Result<()> {
        let shell = self.shell.clone();
        self.update(|_, cx| {
            let model = shell.read(cx).model().clone();
            model.update(cx, act);
        })
    }

    /// Selects some items of a measured location.
    fn select(&mut self, id: &'static str, items: Range<usize>) -> Result<()> {
        self.model(move |model, cx| {
            let report = model.disk().report(id);
            let items = report.map(|report| report.items[items].to_vec());
            model.select_items(&items.unwrap_or_default(), true, cx);
        })
    }

    /// Shows a measured location with its items.
    fn reveal(&mut self, id: &'static str) -> Result<()> {
        let shell = self.shell.clone();
        self.update(|_, cx| shell.update(cx, |shell, cx| shell.reveal(id, cx)))
    }

    /// Shows a page with large text.
    fn show_large(&mut self, page: Page) -> Result<()> {
        self.show(Destination::Page(page))?;
        self.press("cmd-= cmd-=")
    }

    /// Presses keys, such as `cmd-k`.
    fn press(&mut self, keys: &'static str) -> Result<()> {
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key)?;
            self.update(|window, cx| {
                window.dispatch_keystroke(key.clone(), cx);
                // GPUI clicks the focused element when the key goes up.
                let event = PlatformInput::KeyUp(KeyUpEvent { keystroke: key });
                window.dispatch_event(event, cx);
            })?;
        }
        Ok(())
    }

    fn update(&mut self, act: impl FnOnce(&mut Window, &mut App)) -> Result<()> {
        self.cx.update_window(self.window, |_, window, cx| {
            window.draw(cx).clear(cx);
            act(window, cx);
        })?;
        self.cx.run_until_parked();
        Ok(())
    }
}

/// The pictures of the documentation.
const DOCUMENTED: &[(&str, Act)] = &[
    ("symptoms", |scene| {
        scene.show(Destination::Symptom("spotlight"))
    }),
    ("disk-space", |scene| {
        measure(scene)?;
        scene.select("xcode-derived-data", 0..3)?;
        scene.select("gradle-caches", 0..1)?;
        scene.reveal("xcode-derived-data")
    }),
    ("settings", |scene| {
        scene.show(Destination::Page(Page::HiddenSettings))?;
        scene.model(|model, cx| {
            model.change_setting(SettingId::FinderQuitCommand, Some(Value::Boolean(true)), cx);
        })
    }),
    ("health", |_| Ok(())),
];

/// Measures the folders, also the ones that need a permission.
fn measure(scene: &mut Scene<'_>) -> Result<()> {
    scene.show(Destination::Page(Page::DiskSpace))?;
    let protected: Vec<_> = ["installers", "trash", "docker"]
        .into_iter()
        .filter_map(location)
        .collect();
    scene.model(move |model, cx| model.measure_all(&protected, cx))
}

/// Returns the query for all large files, also for the files of apps.
const fn files(includes_apps: bool) -> FileQuery {
    FileQuery {
        min_size: 0,
        includes_apps,
    }
}

/// Other states that show problems of the layout.
const OTHER: &[(&str, Act)] = &[
    ("other-disk-start", |scene| {
        scene.show(Destination::Page(Page::DiskSpace))
    }),
    ("other-disk-confirm", |scene| {
        measure(scene)?;
        scene.model(|model, cx| model.find_cargo_targets(Vec::new(), cx))?;
        scene.model(|model, cx| model.find_large_files(Vec::new(), files(false), cx))?;
        scene.select("cargo-targets", 0..1)?;
        scene.select("xcode-ios-device-support", 2..3)?;
        scene.select("large-files", 1..2)?;
        scene.press("shift-cmd-backspace")
    }),
    ("other-disk-moved", |scene| {
        measure(scene)?;
        scene.model(|model, cx| model.find_cargo_targets(Vec::new(), cx))?;
        scene.select("cargo-targets", 0..1)?;
        scene.select("installers", 0..2)?;
        scene.model(|model, cx| model.trash_selection(cx))
    }),
    ("other-disk-refused", |scene| {
        scene.show(Destination::Page(Page::DiskSpace))?;
        let library = Path::new(HOME).join("Library");
        scene.model(|model, cx| model.find_large_files(vec![library], files(false), cx))
    }),
    ("other-disk-app-files", |scene| {
        scene.show(Destination::Page(Page::DiskSpace))?;
        scene.model(|model, cx| model.find_large_files(Vec::new(), files(true), cx))?;
        scene.reveal("app-files")
    }),
    ("other-disk-short-search", |scene| {
        scene.mac.shorten_searches();
        scene.mac.close_folders();
        scene.show(Destination::Page(Page::DiskSpace))?;
        scene.model(|model, cx| model.find_large_files(Vec::new(), files(false), cx))
    }),
    ("other-disk-command", |scene| {
        measure(scene)?;
        scene.reveal("pnpm-store")
    }),
    ("other-settings-details", |scene| {
        scene.show(Destination::Setting(SettingId::DockDelay))
    }),
    ("other-settings-source", |scene| {
        scene.show(Destination::Setting(SettingId::ScreenshotFormat))?;
        scene.press("cmd-f d o c k space d e l a y tab tab space")?;
        scene.press("tab tab tab tab tab tab tab")
    }),
    ("other-settings-end", |scene| {
        scene.show(Destination::Setting(SettingId::SaveToICloud))
    }),
    ("other-settings-search", |scene| {
        scene.show(Destination::Page(Page::HiddenSettings))?;
        scene.press("cmd-f x y z")
    }),
    ("other-settings-reset", |scene| {
        scene.show(Destination::Page(Page::HiddenSettings))?;
        scene.update(|window, cx| {
            window.dispatch_action(Box::new(actions::ResetHiddenSettings), cx);
        })
    }),
    ("other-startup", |scene| {
        scene.show(Destination::Page(Page::StartupItems))
    }),
    ("other-startup-agent", |scene| {
        scene.show(Destination::Page(Page::StartupItems))?;
        scene.press("down down down down")
    }),
    ("other-startup-stop", |scene| {
        scene.show(Destination::Page(Page::StartupItems))?;
        scene.press("down down down down space")
    }),
    ("other-history", |scene| {
        scene.show(Destination::Page(Page::History))?;
        scene.press("tab tab tab tab space tab tab space")
    }),
    ("other-symptom-result", |scene| {
        scene.show(Destination::Symptom("icon"))?;
        scene.model(|model, cx| model.start(Job::Task(TaskId::RestartFinder), cx))
    }),
    ("other-health-hidden", |scene| {
        scene.mac.hide_values();
        scene.press("cmd-r")
    }),
    ("other-symptom-question", |scene| {
        scene.show(Destination::Task(TaskId::ResetFontDatabases))?;
        scene.press("tab tab space")
    }),
    ("other-symptom-administrator", |scene| {
        scene.show(Destination::Task(TaskId::FlushDnsCache))
    }),
    ("other-symptom-output", |scene| {
        scene.show(Destination::Symptom("disk-full"))?;
        scene.press("tab")?;
        scene.show(Destination::Task(TaskId::ListSnapshots))?;
        scene.model(|model, cx| model.start(Job::Task(TaskId::ListSnapshots), cx))
    }),
    ("other-symptom-app", |scene| {
        scene.show(Destination::Symptom("app-start"))?;
        scene.model(|model, cx| model.check_app("/Applications/Harbor.app".into(), cx))
    }),
    ("other-symptom-preferences", |scene| {
        scene.show(Destination::Symptom("app-settings"))?;
        scene.model(|model, cx| model.find_damaged_preferences(cx))
    }),
    ("other-symptom-search", |scene| {
        scene.show(Destination::Page(Page::Symptoms))?;
        scene.press("cmd-f x y z")
    }),
    ("other-history-empty", |scene| {
        scene.show(Destination::Page(Page::History))?;
        scene.model(|model, cx| model.clear_history(cx))
    }),
    ("small-health", |scene| scene.show_large(Page::Health)),
    ("small-disk", |scene| {
        measure(scene)?;
        scene.select("xcode-derived-data", 0..3)?;
        scene.show_large(Page::DiskSpace)
    }),
    ("small-disk-focus", |scene| {
        measure(scene)?;
        scene.select("xcode-derived-data", 0..3)?;
        scene.show_large(Page::DiskSpace)?;
        scene.press("cmd-= cmd-= cmd-= shift-tab shift-tab shift-tab shift-tab")
    }),
    ("small-settings", |scene| {
        scene.show_large(Page::HiddenSettings)
    }),
    ("small-startup", |scene| {
        scene.show_large(Page::StartupItems)
    }),
    ("small-history-interrupted", |scene| {
        scene.mac.interrupt_task();
        scene.show_large(Page::History)?;
        scene.press("cmd-r tab space")
    }),
    ("small-history", |scene| scene.show_large(Page::History)),
    ("small-symptoms", |scene| scene.show_large(Page::Symptoms)),
    ("other-about", |scene| {
        scene.update(|window, cx| {
            window.dispatch_action(Box::new(actions::About), cx);
        })
    }),
    ("other-commands", |scene| scene.press("cmd-k")),
    ("other-sidebar-focus", |scene| {
        scene.show(Destination::Page(Page::History))?;
        scene.press("shift-tab up")
    }),
    ("other-app-settings", |scene| scene.press("cmd-,")),
    ("other-app-settings-history", |scene| {
        scene.press("cmd-, tab down enter")
    }),
    ("other-app-settings-search", |scene| {
        scene.press("cmd-, s o u n d")
    }),
    ("small-app-settings", |scene| {
        scene.show_large(Page::Health)?;
        scene.press("cmd-,")
    }),
];

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().context("Pass the folder for the images")?;
    let (options, names): (Vec<_>, Vec<_>) =
        arguments.partition(|argument| argument.starts_with("--"));
    let has_all = options.iter().any(|option| option == "--all");

    // SAFETY: the program has no other threads yet.
    unsafe { std::env::set_var("HOME", HOME) };
    let other = if has_all || !names.is_empty() {
        OTHER
    } else {
        &[]
    };
    let mut count = 0;
    for (name, act) in DOCUMENTED.iter().chain(other) {
        if !names.is_empty() && !names.iter().any(|part| name.contains(part.as_str())) {
            continue;
        }
        for (suffix, appearance) in [
            ("light", WindowAppearance::Light),
            ("dark", WindowAppearance::Dark),
        ] {
            let size = if name.starts_with(SMALL) {
                SMALLEST_WINDOW
            } else {
                WINDOW
            };
            let name = format!("{name}-{suffix}");
            let image = render(size, appearance, *act)
                .with_context(|| format!("Failed to render {name}"))?;
            save(Path::new(&folder), &name, image)?;
            count += 1;
        }
    }
    ensure!(count > 0, "No scene has this name");
    Ok(())
}

/// Opens the window, performs the steps, and returns the image.
fn render(size: Size<Pixels>, appearance: WindowAppearance, act: Act) -> Result<RgbaImage> {
    let text_system = gpui_kit::platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(Assets), || {
        gpui_kit::platform::current_headless_renderer()
    });
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        Settings::temporary(Values::default(), cx);
        actions::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut shell = None;
    let mac = Arc::new(InventedMac::default());
    let window = cx.open_window(size, |window, cx| {
        let view = cx.new(|cx| Shell::new(mac.clone(), window, cx));
        shell = Some(view.clone());
        cx.new(|cx| Root::new(view, window, cx))
    })?;
    cx.run_until_parked();
    // GPUI announces the appearance of a new window, which selects the theme.
    cx.update(|cx| theme::apply(appearance, cx));
    let mut scene = Scene {
        cx: &mut cx,
        window: window.into(),
        shell: shell.context("The window has a content")?,
        mac,
    };
    act(&mut scene)?;
    // A part of the layout needs the size from the previous drawing.
    for _ in 0..3 {
        scene.update(|_, _| {})?;
    }
    cx.capture_screenshot(window.into())
}

fn save(folder: &Path, name: &str, image: RgbaImage) -> Result<()> {
    let path = folder.join(format!("{name}.png"));
    let file = BufWriter::new(File::create(&path)?);
    // The window is opaque, so the image needs no transparency.
    let image = DynamicImage::from(DynamicImage::from(image).into_rgb8());
    image.write_with_encoder(PngEncoder::new_with_quality(
        file,
        CompressionType::Best,
        FilterType::Adaptive,
    ))?;
    println!("{}", path.display());
    Ok(())
}
