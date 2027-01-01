//! The title bar with the name of the page and its main command.

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Role, StatefulInteractiveElement as _, Styled as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div, px,
};

use super::{Shell, sidebar};
use crate::{
    actions::{Measure, Refresh, ShowCommands, WINDOW_CONTEXT, dispatch},
    assets::IconName,
    model::{DiskActivity, Page},
    theme::{BODY, TITLE_BAR_HEIGHT},
};

impl Shell {
    pub(super) fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let commands = self.page_commands(cx);
        let theme = cx.theme();
        let title = h_flex()
            .size_full()
            .min_w_0()
            .gap_2()
            .pl_6()
            .pr_3()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(
                div()
                    .id("page-title")
                    .role(Role::Heading)
                    .aria_label(self.page().label())
                    .text_size(BODY)
                    .font_semibold()
                    .child(self.page().label()),
            )
            .child(div().flex_1())
            .child(
                h_flex()
                    .gap_2()
                    // A press on a button must not move or zoom the window.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(commands)
                    .child(
                        Button::new("commands")
                            .ghost()
                            .small()
                            .icon(IconName::Search)
                            .label("Commands")
                            .tooltip_with_action(
                                "All commands",
                                &ShowCommands,
                                Some(WINDOW_CONTEXT),
                            )
                            .on_click(dispatch(ShowCommands)),
                    ),
            );
        TitleBar::new()
            .h(TITLE_BAR_HEIGHT)
            .pl(px(0.))
            .border_b_0()
            .bg(theme.background)
            .child(
                h_flex()
                    .size_full()
                    .child(
                        div()
                            .flex_none()
                            .w(sidebar::WIDTH)
                            .h_full()
                            .bg(theme.sidebar)
                            .border_r_1()
                            .border_color(theme.sidebar_border),
                    )
                    .child(title),
            )
    }

    /// Returns the buttons of the page.
    fn page_commands(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let model = self.model().read(cx);
        let is_reading = match self.page() {
            Page::Health => model.health().is_running(),
            Page::HiddenSettings => model.settings().is_running(),
            Page::StartupItems => model.startup_items().is_running(),
            Page::History => model.history().is_running(),
            Page::Symptoms | Page::DiskSpace => false,
        };
        let refresh = || {
            Button::new("refresh")
                .ghost()
                .small()
                .icon(IconName::RefreshCw)
                .label("Refresh")
                .loading(is_reading)
                .tooltip_with_action("Read the values again", &Refresh, Some(WINDOW_CONTEXT))
                .on_click(dispatch(Refresh))
                .into_any_element()
        };
        match self.page() {
            Page::Health | Page::HiddenSettings | Page::StartupItems | Page::History => {
                vec![refresh()]
            }
            Page::Symptoms => Vec::new(),
            Page::DiskSpace => {
                let disk = model.disk();
                match disk.activity() {
                    Some(DiskActivity::Measuring { .. } | DiskActivity::Searching { .. }) => {
                        vec![
                            Button::new("stop-scan")
                                .outline()
                                .small()
                                .icon(IconName::Square)
                                .label("Stop")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.model().update(cx, |model, cx| model.stop_scan(cx));
                                }))
                                .into_any_element(),
                        ]
                    }
                    // The page itself offers the first measurement.
                    None if disk.measured_at().is_none() => Vec::new(),
                    activity => vec![
                        Button::new("measure-again")
                            .ghost()
                            .small()
                            .icon(IconName::RefreshCw)
                            .label("Measure again")
                            .disabled(activity.is_some())
                            .tooltip_with_action(
                                "Read the sizes again",
                                &Refresh,
                                Some(WINDOW_CONTEXT),
                            )
                            .on_click(dispatch(Measure))
                            .into_any_element(),
                    ],
                }
            }
        }
    }
}
