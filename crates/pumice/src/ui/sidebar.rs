//! The pages of the window.

use gpui_kit::{
    ClickEvent, Context, IntoElement, ParentElement as _, Pixels, Styled as _,
    component::{
        ActiveTheme as _, Sizable as _, h_flex,
        sidebar::{Sidebar, SidebarGroup, SidebarMenu, SidebarMenuItem},
        spinner::Spinner,
    },
    div,
    prelude::FluentBuilder as _,
    px, transparent_black,
};

use super::Shell;
use crate::{
    assets::IconName,
    format,
    model::{Destination, Model, Page},
    theme::{BODY, CAPTION},
};

/// The width of the sidebar.
pub const WIDTH: Pixels = px(220.);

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

impl Shell {
    pub(super) fn render_sidebar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let pages = Page::ALL.map(|page| self.render_sidebar_page(page, cx));
        Sidebar::new("pages")
            .w(WIDTH)
            .collapsible(false)
            .child(SidebarGroup::new("Pages").child(SidebarMenu::new().children(pages)))
    }

    fn render_sidebar_page(&self, page: Page, cx: &Context<Self>) -> SidebarMenuItem {
        let model = self.model().read(cx);
        let (count, meaning) = page.count(model);
        let is_working = page.is_working(model);
        let label = if count > 0 {
            format!("{}, {} {meaning}", page.label(), format::digits(count))
        } else {
            page.label().to_owned()
        };
        let model = self.model().clone();
        SidebarMenuItem::new(page.label())
            .id(page.label())
            .icon(page.icon())
            .accessibility_label(label)
            .active(page == self.page())
            .text_size(BODY)
            // The item clips the ring of the focus around its edge. The border
            // shows the focus inside the edge.
            .border_1()
            .border_color(transparent_black())
            .when(is_working || count > 0, |this| {
                this.suffix(move |_, cx| {
                    h_flex()
                        .gap_2()
                        .when(is_working, |this| this.child(Spinner::new().xsmall()))
                        .when(count > 0, |this| {
                            this.child(
                                div()
                                    .text_size(CAPTION)
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format::digits(count)),
                            )
                        })
                })
            })
            .on_click(move |event, window, cx| {
                model.update(cx, |model, cx| model.show(Destination::Page(page), cx));
                // The new page takes the focus. The keys then need the focus back to
                // open the next page.
                if let ClickEvent::Keyboard(_) = event
                    && let Some(focus) = window.focused(cx)
                {
                    window.defer(cx, move |window, cx| focus.focus(window, cx));
                }
            })
    }
}
