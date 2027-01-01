//! The page before the first measurement.

use gpui_kit::{
    Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    component::{
        ActiveTheme as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        h_flex, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, text,
};
use pumice_core::{Access, LOCATIONS, Location};

use super::{DiskPage, PERMISSIONS, access_button};
use crate::{
    actions::{Measure, dispatch},
    assets::IconName,
    theme::{BODY, TITLE},
    ui::elements::{caption, paragraph, quiet_icon},
};

const WIDTH: f32 = 600.;

impl DiskPage {
    /// Explains the measurement, and asks which protected folders it includes.
    pub(super) fn render_start(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let choice = |location: &'static Location| {
            let id = location.id;
            h_flex()
                .id((ElementId::from(id), "row"))
                .h_8()
                .gap_2()
                .child(
                    Checkbox::new(id)
                        .label(location.title)
                        .checked(self.protected.contains(id))
                        .on_change(cx.listener(move |this, is_on: &bool, _, cx| {
                            if *is_on {
                                this.protected.insert(id);
                            } else {
                                this.protected.remove(id);
                            }
                            cx.notify();
                        })),
                )
                .child(caption(format!("~/{}", location.path), cx).truncate())
        };
        let groups = PERMISSIONS.map(|(access, text)| {
            let locations = LOCATIONS
                .iter()
                .filter(|location| location.access == access);
            v_flex()
                .id(text)
                .pt_2()
                .gap_1()
                .child(caption(text, cx))
                .children(locations.map(choice))
                .when(access == Access::FullDisk, |this| {
                    this.child(
                        h_flex()
                            .pt_1()
                            .child(access_button("give-full-disk-access")),
                    )
                })
        });
        v_flex()
            .p_6()
            .gap_6()
            .max_w(px(WIDTH))
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_size(TITLE)
                            .font_semibold()
                            .child(text!("What uses the space on this disk?")),
                    )
                    .child(paragraph(
                        "Pumice reads the sizes of the caches, the build folders, and the logs that macOS and your tools can create again. The measurement only reads. Nothing moves until you select it.",
                    )),
            )
            .child(
                h_flex().child(
                    Button::new("measure")
                        .primary()
                        .icon(IconName::Layers)
                        .label("Measure")
                        .on_click(dispatch(Measure)),
                ),
            )
            .child(
                v_flex()
                    .gap_1()
                    .pt_6()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_size(BODY)
                    .child(
                        h_flex()
                            .gap_2()
                            .child(quiet_icon(IconName::Lock, cx))
                            .child(div().font_semibold().child(text!("Include protected folders"))),
                    )
                    .children(groups),
            )
    }
}
