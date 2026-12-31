//! The window with the title bar, the sidebar, and a page.

use std::{sync::Arc, time::Duration};

use gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Stateful, Styled as _,
    Subscription, Window,
    component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
};

use super::{
    dialogs, notices,
    pages::{DiskPage, HealthPage, HistoryPage, SettingsPage, StartupPage, SymptomsPage},
    system::System,
};
use crate::{
    actions::{
        About, CloseWindow, Find, LargerText, Measure, Minimize, MoveToTrash, Quit, Refresh,
        ResetHiddenSettings, ResetTextSize, ShowCommands, ShowDiskSpace, ShowHealth,
        ShowHiddenSettings, ShowHistory, ShowSettings, ShowStartupItems, ShowSymptoms, SmallerText,
        WINDOW_CONTEXT, Zoom,
    },
    mac::Mac,
    model::{Destination, Model, ModelEvent, Page},
    settings::{Settings, Values},
    theme,
};

/// The time after which a closed dialog has returned the focus. The library needs
/// 250 milliseconds.
const DIALOG_EXIT: Duration = Duration::from_millis(300);

/// The content of the window.
pub struct Shell {
    focus: FocusHandle,
    model: Entity<Model>,
    page: Page,
    /// The number of the pages that the window showed without the keys of the sidebar.
    visits: usize,
    health: Entity<HealthPage>,
    symptoms: Entity<SymptomsPage>,
    disk: Entity<DiskPage>,
    settings: Entity<SettingsPage>,
    startup: Entity<StartupPage>,
    history: Entity<HistoryPage>,
    /// The window closes after the last operation.
    is_closing: bool,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Shell {
    /// Creates the content of the window. All values come from `mac`.
    pub fn new(mac: Arc<dyn Mac>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.new(|cx| Model::new(mac, cx));
        let subscriptions = vec![
            cx.observe_window_appearance(window, |_, window, cx| {
                theme::apply(window.appearance(), cx);
            }),
            cx.observe_global::<Settings>(|_, cx| cx.notify()),
            cx.on_focus_lost(window, Self::keep_focus),
            cx.subscribe_in(&model, window, Self::handle),
            cx.observe_in(&model, window, |this, _, window, cx| {
                this.close_if_requested(window, cx);
                cx.notify();
            }),
        ];
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |shell, cx| shell.can_close(window, cx))
                .unwrap_or(true)
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            focus,
            page: Page::default(),
            visits: 0,
            health: cx.new(|cx| HealthPage::new(model.clone(), cx)),
            symptoms: cx.new(|cx| SymptomsPage::new(model.clone(), window, cx)),
            disk: cx.new(|cx| DiskPage::new(model.clone(), cx)),
            settings: cx.new(|cx| SettingsPage::new(model.clone(), window, cx)),
            startup: cx.new(|cx| StartupPage::new(model.clone(), cx)),
            history: cx.new(|cx| HistoryPage::new(model.clone(), cx)),
            model,
            is_closing: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn model(&self) -> &Entity<Model> {
        &self.model
    }

    /// Returns the page that the window shows.
    pub fn page(&self) -> Page {
        self.page
    }

    fn handle(
        &mut self,
        _: &Entity<Model>,
        event: &ModelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ModelEvent::Show(destination) => self.show(*destination, window, cx),
            ModelEvent::Failed {
                title,
                reason,
                needs_access,
            } => {
                let step = needs_access.then_some(System::FullDiskAccessSettings);
                notices::warn(title.clone(), reason.clone(), step, window, cx);
            }
            ModelEvent::Done(title) => notices::inform(title.clone(), window, cx),
        }
    }

    /// Shows the place that a link leads to.
    pub fn show(&mut self, destination: Destination, window: &mut Window, cx: &mut Context<Self>) {
        self.page = match destination {
            Destination::Page(page) => page,
            Destination::Symptom(id) => {
                self.symptoms
                    .update(cx, |page, cx| page.show_symptom(id, window, cx));
                Page::Symptoms
            }
            Destination::Task(id) => {
                self.symptoms
                    .update(cx, |page, cx| page.show_task(id, window, cx));
                Page::Symptoms
            }
            Destination::Setting(id) => {
                self.settings
                    .update(cx, |page, cx| page.show_setting(id, window, cx));
                Page::HiddenSettings
            }
        };
        self.visits += 1;
        self.page_focus(cx).focus(window, cx);
        cx.notify();
    }

    /// Shows a page after a key in the sidebar. The sidebar keeps the focus, so the keys can
    /// open the next page.
    pub(super) fn show_from_sidebar(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }

    /// Returns a number that changes when the sidebar must forget its last item.
    pub(super) fn visits(&self) -> usize {
        self.visits
    }

    /// Shows a measured location with its items. The pictures use the function.
    #[cfg(any(test, feature = "testing"))]
    pub fn reveal(&mut self, location: &'static str, cx: &mut Context<Self>) {
        self.disk.update(cx, |page, cx| page.reveal(location, cx));
    }

    pub(super) fn show_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Destination::Page(page), window, cx);
    }

    fn view(&self) -> AnyView {
        match self.page {
            Page::Health => self.health.clone().into(),
            Page::Symptoms => self.symptoms.clone().into(),
            Page::DiskSpace => self.disk.clone().into(),
            Page::HiddenSettings => self.settings.clone().into(),
            Page::StartupItems => self.startup.clone().into(),
            Page::History => self.history.clone().into(),
        }
    }

    /// Moves the focus to the page after the focused element disappeared. The keys
    /// of the app work only while an element of the window has the focus.
    fn keep_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.focused(cx).is_some() {
            self.page_focus(cx).focus(window, cx);
            return;
        }
        // A dialog that closes returns the focus itself. The element that opened the
        // dialog can be gone, as the Undo button is after its use.
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(DIALOG_EXIT).await;
            // The window can be closed.
            let _ = this.update_in(cx, |this, window, cx| {
                let focused = window.focused(cx);
                if !focused.is_some_and(|focused| focused.is_rendered(window)) {
                    this.page_focus(cx).focus(window, cx);
                }
            });
        })
        .detach();
    }

    fn page_focus(&self, cx: &App) -> FocusHandle {
        match self.page {
            Page::Health => self.health.focus_handle(cx),
            Page::Symptoms => self.symptoms.focus_handle(cx),
            Page::DiskSpace => self.disk.focus_handle(cx),
            Page::HiddenSettings => self.settings.focus_handle(cx),
            Page::StartupItems => self.startup.focus_handle(cx),
            Page::History => self.history.focus_handle(cx),
        }
    }

    /// Moves the focus to the search field of the page.
    fn find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            Page::Symptoms => self.symptoms.update(cx, |page, cx| page.find(window, cx)),
            Page::HiddenSettings => self.settings.update(cx, |page, cx| page.find(window, cx)),
            // The other pages have short lists. The commands contain all places.
            Page::Health | Page::DiskSpace | Page::StartupItems | Page::History => {
                self.show_commands(window, cx);
            }
        }
    }

    /// Returns whether the window can close now.
    ///
    /// The first request waits for the running operation. A second request does not
    /// wait. The operation then continues without the app.
    fn can_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.model.update(cx, |model, cx| model.stop_scan(cx));
        if self.is_closing || !self.model.read(cx).is_busy() {
            return true;
        }
        self.is_closing = true;
        // A dialog would hide the message about the operation.
        window.close_all_dialogs(cx);
        cx.notify();
        false
    }

    /// Closes the window now or after the running operation.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_close(window, cx) {
            window.remove_window();
        }
    }

    fn close_if_requested(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_closing && !self.model.read(cx).is_busy() {
            window.remove_window();
        }
    }

    /// Adds the commands of the app.
    fn add_app_commands(
        &self,
        element: Stateful<gpui_kit::Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui_kit::Div> {
        let model = self.model.clone();
        element
            .on_action(cx.listener(|this, _: &Quit, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| this.close(window, cx)))
            .on_action(|_: &Minimize, window, _| window.minimize_window())
            .on_action(|_: &Zoom, window, _| window.zoom_window())
            .on_action(|_: &About, window, cx| dialogs::about::open(window, cx))
            .on_action(move |_: &ShowSettings, window, cx| {
                dialogs::settings::open(&model, window, cx);
            })
            .on_action(|_: &LargerText, _, cx| {
                Settings::update(cx, |values| values.change_text_size(true));
            })
            .on_action(|_: &SmallerText, _, cx| {
                Settings::update(cx, |values| values.change_text_size(false));
            })
            .on_action(|_: &ResetTextSize, _, cx| {
                Settings::update(cx, Values::reset_text_size);
            })
            .on_action(cx.listener(|this, _: &ShowCommands, window, cx| {
                this.show_commands(window, cx);
            }))
    }

    /// Adds the commands of the pages.
    fn add_page_commands(
        &self,
        element: Stateful<gpui_kit::Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui_kit::Div> {
        element
            .on_action(cx.listener(|this, _: &ShowHealth, window, cx| {
                this.show_page(Page::Health, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowSymptoms, window, cx| {
                this.show_page(Page::Symptoms, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowDiskSpace, window, cx| {
                this.show_page(Page::DiskSpace, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowHiddenSettings, window, cx| {
                this.show_page(Page::HiddenSettings, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowStartupItems, window, cx| {
                this.show_page(Page::StartupItems, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowHistory, window, cx| {
                this.show_page(Page::History, window, cx);
            }))
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| {
                let page = this.page;
                this.model.update(cx, |model, cx| model.refresh(page, cx));
            }))
            .on_action(cx.listener(|this, _: &Measure, window, cx| {
                this.show_page(Page::DiskSpace, window, cx);
                this.disk.update(cx, |page, cx| page.measure(cx));
            }))
            .on_action(cx.listener(|this, _: &MoveToTrash, window, cx| {
                this.show_page(Page::DiskSpace, window, cx);
                this.disk
                    .update(cx, |page, cx| page.confirm_trash(window, cx));
            }))
            .on_action(cx.listener(|this, _: &ResetHiddenSettings, window, cx| {
                this.show_page(Page::HiddenSettings, window, cx);
                this.settings
                    .update(cx, |page, cx| page.confirm_reset(window, cx));
            }))
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let background = theme.background;
        let content = v_flex()
            .id("window")
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .bg(background)
            .text_color(theme.foreground);
        let content = self.add_app_commands(content, cx);
        self.add_page_commands(content, cx)
            .child(self.render_title_bar(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(self.render_sidebar(cx))
                    .child(div().flex_1().min_w_0().h_full().child(self.view())),
            )
            .when(self.is_closing, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(background.opacity(0.85))
                        .child(super::elements::reading(
                            "Pumice closes after the running operation…",
                            cx,
                        )),
                )
            })
    }
}
