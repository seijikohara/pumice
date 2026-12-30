//! The pages of the window.

use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, Role, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, spinner::Spinner, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    actions::{LIST_CONTEXT, SelectNext, SelectPrevious},
    assets::IconName,
    format,
    model::{Destination, Model, Page},
    theme::{BODY, CAPTION},
};

/// The width of the sidebar.
pub const WIDTH: Pixels = px(220.);
const ROW_HEIGHT: Pixels = px(32.);

pub struct Sidebar {
    model: Entity<Model>,
    page: Page,
    focus: FocusHandle,
    _refresh: Subscription,
}

impl Page {
    /// The pages in the order of the sidebar.
    pub const ALL: [Self; 6] = [
        Self::Health,
        Self::Symptoms,
        Self::DiskSpace,
        Self::HiddenSettings,
        Self::StartupItems,
        Self::History,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Health => "Health",
            Self::Symptoms => "Symptoms",
            Self::DiskSpace => "Disk space",
            Self::HiddenSettings => "Hidden settings",
            Self::StartupItems => "Startup items",
            Self::History => "History",
        }
    }

    pub const fn icon(self) -> IconName {
        match self {
            Self::Health => IconName::Activity,
            Self::Symptoms => IconName::Stethoscope,
            Self::DiskSpace => IconName::Layers,
            Self::HiddenSettings => IconName::SlidersHorizontal,
            Self::StartupItems => IconName::Power,
            Self::History => IconName::RotateCcwClock,
        }
    }

    /// Returns the number beside the page with its meaning. Zero hides it.
    fn count(self, model: &Model) -> (usize, &'static str) {
        match self {
            Self::Health => {
                let health = model.health().value();
                (health.map_or(0, |health| health.urgent()), "need attention")
            }
            Self::HiddenSettings => (model.changed_settings(), "changed"),
            Self::StartupItems => (model.broken_startup_items(), "cannot work"),
            Self::Symptoms | Self::DiskSpace | Self::History => (0, ""),
        }
    }

    /// Returns whether the page has an operation that runs now.
    fn is_working(self, model: &Model) -> bool {
        match self {
            Self::Symptoms => model.is_running_task(),
            Self::DiskSpace => model.disk().activity().is_some(),
            _ => false,
        }
    }
}

impl Focusable for Sidebar {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Sidebar {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        Self {
            _refresh: cx.observe(&model, |_, _, cx| cx.notify()),
            model,
            page: Page::default(),
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// Marks the page that the window shows.
    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }

    /// Shows the page before or after the present one. The keyboard focus stays
    /// in the sidebar.
    fn step(&mut self, distance: isize, window: &mut Window, cx: &mut Context<Self>) {
        let position = Page::ALL.iter().position(|page| *page == self.page);
        let target = position.unwrap_or(0).saturating_add_signed(distance);
        if let Some(&page) = Page::ALL.get(target) {
            self.show(page, cx);
            let focus = self.focus.clone();
            window.defer(cx, move |window, cx| focus.focus(window, cx));
        }
    }

    fn show(&self, page: Page, cx: &mut Context<Self>) {
        self.model
            .update(cx, |model, cx| model.show(Destination::Page(page), cx));
    }

    fn render_page(
        &self,
        page: Page,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_selected = page == self.page;
        let is_focused =
            is_selected && self.focus.is_focused(window) && window.last_input_was_keyboard();
        let model = self.model.read(cx);
        let (count, meaning) = page.count(model);
        let is_working = page.is_working(model);
        let label = if count > 0 {
            format!("{}, {} {meaning}", page.label(), format::digits(count))
        } else {
            page.label().to_owned()
        };
        let theme = cx.theme();
        h_flex()
            .id(page.label())
            .role(Role::Tab)
            .aria_label(label)
            .aria_selected(is_selected)
            .h(ROW_HEIGHT)
            .px_2()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(if is_focused {
                theme.ring
            } else {
                gpui_kit::transparent_black()
            })
            .text_size(BODY)
            .cursor_default()
            .when(is_selected, |this| {
                this.bg(theme.sidebar_accent).font_medium()
            })
            .when(!is_selected, |this| {
                this.hover(|this| this.bg(theme.sidebar_accent.opacity(0.5)))
                    .active(|this| this.bg(theme.sidebar_accent.opacity(0.8)))
            })
            .child(Icon::new(page.icon()).small().text_color(if is_selected {
                theme.primary
            } else {
                theme.muted_foreground
            }))
            .child(div().flex_1().child(page.label()))
            .when(is_working, |this| this.child(Spinner::new().xsmall()))
            .when(count > 0, |this| {
                this.child(
                    div()
                        .text_size(CAPTION)
                        .text_color(theme.muted_foreground)
                        .child(format::digits(count)),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.show(page, cx)))
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pages = Page::ALL.map(|page| self.render_page(page, window, cx));
        let theme = cx.theme();
        v_flex()
            .id("pages")
            .role(Role::TabList)
            .aria_label("Pages")
            .key_context(LIST_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &SelectNext, window, cx| this.step(1, window, cx)))
            .on_action(
                cx.listener(|this, _: &SelectPrevious, window, cx| this.step(-1, window, cx)),
            )
            .flex_none()
            .w(WIDTH)
            .h_full()
            .p_2()
            .gap_0p5()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .children(pages)
    }
}
