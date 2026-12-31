//! The colors and the text sizes.
//!
//! The file `theme.json` contains the colors of the components. This module adds
//! the colors of the layers, which show the disk space as pumice above water.

use gpui_kit::{
    App, Global, Hsla, Pixels, Rems, Window, WindowAppearance,
    component::{ActiveTheme as _, Theme, ThemeConfig, ThemeMode, ThemeSet},
    px, rems, rgb,
};
use pumice_core::Level;
use std::rc::Rc;

/// The number of pixels in a [`Rems`] at the original text size.
const BASE_SIZE: f32 = 16.;
/// The smallest width for all columns, in [`Rems`].
const NARROW: f32 = 72.;
/// The text size of titles.
pub const TITLE: Rems = rems(1.3125);
/// The text size of lists and controls.
pub const BODY: Rems = rems(0.8125);
/// The text size of secondary information.
pub const CAPTION: Rems = rems(0.71875);

/// Returns a width that grows with the text. `pixels` applies to the original size.
pub fn text_width(pixels: f32) -> Rems {
    rems(pixels / BASE_SIZE)
}

/// Returns whether the window has no space for all columns of a list. Large text
/// needs a wider window.
pub fn is_narrow(window: &Window) -> bool {
    window.viewport_size().width / window.rem_size() < NARROW
}

/// The height of the title bar. Its controls need more space than a title.
pub const TITLE_BAR_HEIGHT: Pixels = px(48.);

const THEMES: &str = include_str!("../assets/theme.json");
/// The number of colors for the layers.
pub const STONE_COUNT: usize = 5;
/// The stone of the icon in several tones, so two layers stay apart.
const LIGHT_STONES: [u32; STONE_COUNT] = [0xD8D5CF, 0xC6C2BA, 0xD0CCC5, 0xBDB8B0, 0xCBC7C0];
const DARK_STONES: [u32; STONE_COUNT] = [0x595753, 0x4A4845, 0x625F5A, 0x514F4B, 0x45433F];
/// The water of the icon. White text is readable on it.
const WATER: u32 = 0x1E7C86;

/// The themes of the light and the dark appearance.
struct Themes {
    light: Rc<ThemeConfig>,
    dark: Rc<ThemeConfig>,
}

impl Global for Themes {}

/// Installs the colors, and follows the appearance of macOS.
///
/// Call the function once, after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    let (light, dark) = load();
    cx.set_global(Themes {
        light: Rc::new(light),
        dark: Rc::new(dark),
    });
    apply(cx.window_appearance(), cx);
}

/// Changes the colors to an appearance.
pub fn apply(appearance: WindowAppearance, cx: &mut App) {
    let themes = cx.global::<Themes>();
    let (light, dark) = (themes.light.clone(), themes.dark.clone());
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    Theme::change(appearance, None, cx);
}

fn load() -> (ThemeConfig, ThemeConfig) {
    let set: ThemeSet = serde_json::from_str(THEMES).expect("the embedded themes are valid");
    let find = |mode| {
        set.themes
            .iter()
            .find(|theme| theme.mode == mode)
            .expect("the file contains both themes")
            .clone()
    };
    (find(ThemeMode::Light), find(ThemeMode::Dark))
}

/// Returns the color of a layer that is not selected.
pub fn stone(number: usize, cx: &App) -> Hsla {
    let stones = if cx.theme().is_dark() {
        DARK_STONES
    } else {
        LIGHT_STONES
    };
    rgb(stones[number % STONE_COUNT]).into()
}

/// Returns the color of a selected layer.
pub fn water() -> Hsla {
    rgb(WATER).into()
}

/// Returns the color of the text on a selected layer.
pub fn on_water() -> Hsla {
    gpui_kit::white()
}

/// Returns the color of a level. The text beside it always names the level.
pub fn level_color(level: Level, cx: &App) -> Hsla {
    let theme = cx.theme();
    match level {
        Level::Good => theme.green,
        Level::Unknown => theme.muted_foreground,
        Level::Attention => theme.yellow,
        Level::Problem => theme.red,
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Rgba, TestAppContext};

    use super::*;

    /// The contrast that WCAG 2.2 requires for text.
    const TEXT: f32 = 4.5;

    fn luminance(color: Hsla) -> f32 {
        let Rgba { r, g, b, .. } = color.into();
        let linear = |value: f32| {
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.212_6 * linear(r) + 0.715_2 * linear(g) + 0.072_2 * linear(b)
    }

    fn contrast(first: Hsla, second: Hsla) -> f32 {
        let (first, second) = (luminance(first), luminance(second));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    /// Returns the color that a person sees for a translucent color on a surface.
    fn composite(color: Hsla, surface: Hsla) -> Hsla {
        surface.blend(color)
    }

    #[gpui_kit::test]
    fn every_color_is_readable(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            init(cx);
            for appearance in [WindowAppearance::Light, WindowAppearance::Dark] {
                apply(appearance, cx);
                let theme = cx.theme();
                let surfaces = [
                    theme.background,
                    theme.sidebar,
                    theme.list_hover,
                    composite(theme.list_active, theme.background),
                ];
                let texts = [
                    theme.foreground,
                    theme.muted_foreground,
                    theme.description_list_label_foreground,
                    theme.link,
                    theme.red,
                    theme.green,
                    theme.yellow,
                ];
                for surface in surfaces {
                    for text in texts {
                        let contrast = contrast(text, surface);
                        assert!(
                            contrast >= TEXT,
                            "{appearance:?}: {text} on {surface} has {contrast:.2}"
                        );
                    }
                }
                // The text and the surface of an alert use the same color.
                for color in [theme.success, theme.warning, theme.danger] {
                    let surface = composite(color.opacity(0.04), theme.background);
                    let contrast = contrast(color, surface);
                    assert!(
                        contrast >= TEXT,
                        "{appearance:?}: an alert has {contrast:.2}"
                    );
                }
                assert!(contrast(theme.primary_foreground, theme.primary) >= TEXT);
                assert!(contrast(theme.danger_foreground, theme.danger) >= TEXT);
                for number in 0..STONE_COUNT {
                    assert!(contrast(theme.foreground, stone(number, cx)) >= TEXT);
                }
                assert!(contrast(on_water(), water()) >= TEXT);
            }
        });
    }
}
