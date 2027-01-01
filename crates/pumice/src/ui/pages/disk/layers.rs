//! The picture of the measured locations as layers of stone.

use std::{collections::HashMap, f32::consts::TAU, time::Duration};

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, Bounds, Context, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, PathBuilder, Pixels, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, canvas,
    component::{ActiveTheme as _, StyledExt as _, tooltip::Tooltip, v_flex},
    div, ease_out_quint, fill, point,
    prelude::FluentBuilder as _,
    px, relative, size, text,
};
use pumice_core::format_size;
use pumice_macos::LocationReport;

use super::DiskPage;
use crate::{
    model::{Disk, Share},
    theme::{CAPTION, on_water, stone, water},
    ui::elements::caption,
};

/// The width of the picture.
pub const WIDTH: f32 = 200.;
/// The time in which the layers above an empty place come down.
const FALL: Duration = Duration::from_millis(180);
/// The thinnest layer that is still visible.
const MIN_HEIGHT: f32 = 3.;
/// The height that a name with a size needs.
const LABEL_HEIGHT: f32 = 40.;
/// The height of the window parts above and below the picture.
const SURROUNDINGS: f32 = 170.;
/// The distance of a selected layer from the layer below.
const LIFT: f32 = 4.;
/// The height of the waves between two layers.
const WAVE: f32 = 1.5;
const WAVE_STEP: f32 = 4.;
/// A layer has about one hole in this area, in square pixels.
const HOLE_AREA: f32 = 900.;
const MAX_HOLES: usize = 60;

/// The appearance of a layer before and after its last change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shape {
    /// The part of the picture that the layer fills.
    height: f32,
    lift: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Motion {
    from: Shape,
    to: Shape,
    /// The number of the change. A new number starts the animation again.
    number: usize,
}

/// The movements of all layers.
#[derive(Default)]
pub struct Layers {
    motions: HashMap<&'static str, Motion>,
}

impl Layers {
    /// Compares the picture with the reports, and moves the changed layers.
    pub fn follow(&mut self, disk: &Disk) {
        self.motions.retain(|id, _| disk.report(id).is_some());
        for report in disk.reports() {
            let is_selected = disk.share(report) != Share::None;
            let shape = Shape {
                height: disk.fraction(report),
                lift: if is_selected { LIFT } else { 0. },
            };
            let motion = self.motions.entry(report.location.id).or_default();
            if motion.to != shape {
                motion.from = motion.to;
                motion.to = shape;
                motion.number += 1;
            }
        }
    }
}

impl Shape {
    fn between(from: Self, to: Self, progress: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * progress;
        Self {
            height: mix(from.height, to.height),
            lift: mix(from.lift, to.lift),
        }
    }
}

/// Returns the numbers from 0 to 1 that give a layer its own form. The same layer
/// always has the same form.
fn noise(seed: u64) -> impl Iterator<Item = f32> {
    let mut state = seed;
    std::iter::repeat_with(move || {
        // The constants belong to the generator SplitMix64.
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut value = state;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((value ^ (value >> 31)) >> 40) as f32 / (1_u32 << 24) as f32
    })
}

fn seed(id: &str) -> u64 {
    id.bytes().fold(1, |seed, byte| {
        seed.wrapping_mul(31).wrapping_add(u64::from(byte))
    })
}

/// The colors and the form of a layer.
#[derive(Clone, Copy)]
struct Paint {
    seed: u64,
    stone: Hsla,
    /// The part of the width that has the color of a selection.
    selected: f32,
}

impl Paint {
    /// Paints a layer with a wavy top. The next layer covers its bottom.
    fn paint(self, bounds: Bounds<Pixels>, window: &mut Window) {
        let split = bounds.size.width * self.selected;
        if self.selected < 1. {
            self.paint_part(bounds, split, bounds.size.width, self.stone, window);
        }
        if self.selected > 0. {
            self.paint_part(bounds, px(0.), split, water(), window);
        }
        self.paint_holes(bounds, split, window);
    }

    fn paint_part(
        self,
        bounds: Bounds<Pixels>,
        left: Pixels,
        right: Pixels,
        color: Hsla,
        window: &mut Window,
    ) {
        let phase = noise(self.seed).next().unwrap_or_default() * TAU;
        let top = |x: Pixels| {
            let position = f32::from(x) / WIDTH * TAU;
            let wave = (position * 2. + phase).sin() + (position * 5. + phase * 2.).sin() * 0.5;
            // A thin layer has no space for waves.
            let limit = WAVE.min(f32::from(bounds.size.height) / 4.);
            bounds.top() + px(wave * limit)
        };
        let bottom = bounds.bottom() + px(WAVE * 1.5);
        let mut path = PathBuilder::fill();
        path.move_to(point(bounds.left() + left, bottom));
        let mut x = left;
        while x < right {
            path.line_to(point(bounds.left() + x, top(x)));
            x += px(WAVE_STEP);
        }
        path.line_to(point(bounds.left() + right, top(right)));
        path.line_to(point(bounds.left() + right, bottom));
        path.close();
        match path.build() {
            Ok(path) => window.paint_path(path, color),
            Err(error) => log::debug!("A layer has no form: {error}"),
        }
    }

    /// Paints the holes of the stone. They are bubbles in the color of a selection.
    fn paint_holes(self, bounds: Bounds<Pixels>, split: Pixels, window: &mut Window) {
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let count = ((width * height / HOLE_AREA) as usize).min(MAX_HOLES);
        let mut noise = noise(self.seed.wrapping_add(1));
        let mut next = || noise.next().unwrap_or_default();
        for _ in 0..count {
            let radius = 1. + next() * 2.2;
            let margin = radius + 3.;
            let x = margin + next() * (width - 2. * margin);
            let y = margin + next() * (height - 2. * margin);
            if height < 2. * margin {
                continue;
            }
            let color = if px(x) < split {
                gpui_kit::white().opacity(0.16)
            } else {
                gpui_kit::black().opacity(0.09)
            };
            let origin = bounds.origin + point(px(x - radius), px(y - radius));
            let hole = Bounds::new(origin, size(px(radius * 2.), px(radius * 2.)));
            window.paint_quad(fill(hole, color).corner_radii(px(radius)));
        }
    }
}

/// Returns the part of a location that the user selected, from 0 to 1.
fn selected_part(disk: &Disk, report: &LocationReport) -> f32 {
    let items = report.items.iter();
    let selected: u64 = items
        .filter(|item| disk.is_selected(item))
        .map(|item| item.usage().size)
        .sum();
    match disk.share(report) {
        Share::None => 0.,
        Share::All => 1.,
        Share::Some => (selected as f64 / report.usage.size.max(1) as f64).clamp(0.02, 1.) as f32,
    }
}

impl DiskPage {
    /// Shows the picture. The last report is the top layer.
    ///
    /// No component draws a stack of sizes with a selected part in each of them.
    pub(super) fn render_layers(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        let disk = self.model.read(cx).disk();
        let height = f32::from(window.viewport_size().height) - SURROUNDINGS;
        let total = disk.total();
        let motions = &self.layers.motions;
        let count = motions.values().filter(|it| it.to.height > 0.).count();
        let layers: Vec<AnyElement> = disk
            .reports()
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(index, report)| {
                let motion = *motions.get(report.location.id)?;
                let paint = Paint {
                    seed: seed(report.location.id),
                    stone: stone(index, cx),
                    selected: selected_part(disk, report),
                };
                let has_label = motion.to.height * height >= LABEL_HEIGHT;
                Some(render_layer(report, motion, paint, has_label, &this))
            })
            .collect();
        v_flex()
            .flex_none()
            .w(px(WIDTH + 48.))
            .h_full()
            .px_6()
            .py_6()
            .gap_3()
            .child(
                v_flex()
                    .child(
                        div()
                            .text_size(crate::theme::TITLE)
                            .font_semibold()
                            .child(text!(format_size(total))),
                    )
                    .child(caption(self.measurement_state(cx), cx)),
            )
            .child(
                v_flex()
                    .id("layers")
                    .role(Role::Group)
                    .aria_label(format!(
                        "Picture of {count} folders with {} together",
                        format_size(total)
                    ))
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .justify_end()
                    .overflow_hidden()
                    .rounded_b(cx.theme().radius_lg)
                    .children(layers),
            )
    }
}

/// Shows a layer. A click shows its location in the list.
fn render_layer(
    report: &LocationReport,
    motion: Motion,
    paint: Paint,
    has_label: bool,
    page: &WeakEntity<DiskPage>,
) -> AnyElement {
    let id = report.location.id;
    let page = page.clone();
    let size = format_size(report.usage.size);
    let text = SharedString::from(format!("{}, {size}", report.location.title));
    let label = v_flex()
        .absolute()
        .inset_0()
        .justify_center()
        .px_3()
        .overflow_hidden()
        .text_size(CAPTION)
        // The text begins above the selected part.
        .when(paint.selected > 0.5, |this| this.text_color(on_water()))
        .child(div().truncate().font_medium().child(report.location.title))
        .child(div().truncate().child(size));
    div()
        .id(id)
        .relative()
        .w_full()
        // A folder without content has no layer.
        .when(motion.to.height > 0., |this| {
            this.role(Role::Button)
                .aria_label(text.clone())
                .min_h(px(MIN_HEIGHT))
        })
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| paint.paint(bounds, window),
            )
            .absolute()
            .inset_0(),
        )
        .when(has_label, |this| this.child(label))
        .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
        .on_click(move |_, _, cx| {
            // The page exists as long as the layer.
            let _ = page.update(cx, |page, cx| page.reveal(id, cx));
        })
        .with_animation(
            SharedString::from(format!("{id}-{}", motion.number)),
            Animation::new(FALL).with_easing(ease_out_quint()),
            move |element, progress| {
                let shape = Shape::between(motion.from, motion.to, progress);
                element.h(relative(shape.height)).top(px(-shape.lift))
            },
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_layer_has_the_same_form() {
        let form = |id: &str| noise(seed(id)).take(4).collect::<Vec<_>>();
        assert_eq!(form("npm"), form("npm"));
        assert_ne!(form("npm"), form("logs"));
        assert!(
            noise(1)
                .take(1000)
                .all(|number| (0. ..=1.).contains(&number))
        );
    }

    #[test]
    fn a_shape_moves_from_the_old_to_the_new_place() {
        let (from, to) = (
            Shape {
                height: 0.5,
                lift: 4.,
            },
            Shape::default(),
        );
        assert_eq!(Shape::between(from, to, 0.), from);
        assert_eq!(Shape::between(from, to, 1.), to);
        assert_eq!(Shape::between(from, to, 0.5).height, 0.25);
    }
}
