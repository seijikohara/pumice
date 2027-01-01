//! Small elements that several parts of the window share.

use std::panic::Location;

use gpui_kit::{
    AnyElement, App, Div, ElementId, Hsla, InteractiveElement, Interactivity, IntoElement,
    ParentElement as _, Role, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement,
    Styled as _, Text, Window,
    base::Link,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
        alert::{Alert, AlertVariant},
        button::{Button, ButtonVariants as _},
        clipboard::Clipboard,
        description_list::DescriptionList,
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
        h_flex,
        notification::NotificationType,
        scroll::Scrollbar,
        spinner::Spinner,
        tag::{Tag, TagVariant},
        v_flex,
    },
    div, relative, text, transparent_black,
};

use pumice_core::{Level, Source};

use super::notices::notice;
use crate::{
    assets::IconName,
    theme::{BODY, CAPTION, TITLE, text_width},
};

/// The widest line of an explanation in the middle of a page.
const EXPLANATION_WIDTH: f32 = 440.;
/// The widest line of a text. About 90 letters are easy to read.
const READING_WIDTH: f32 = 600.;
/// The width of the names, with the space before the explanations.
const FACT_NAME_WIDTH: f32 = 100.;

/// Gives a button a description for VoiceOver.
pub trait Described {
    /// Sets the text that VoiceOver reads after the name.
    fn accessibility_description(self, description: impl Into<SharedString>) -> Self;
}

impl Described for Button {
    fn accessibility_description(mut self, description: impl Into<SharedString>) -> Self {
        // The button of the library has no such method. Its tooltip also sets the
        // description, but the tooltip is visible.
        struct Node<'a>(&'a mut Button);

        impl InteractiveElement for Node<'_> {
            fn interactivity(&mut self) -> &mut Interactivity {
                self.0.interactivity()
            }
        }

        impl StatefulInteractiveElement for Node<'_> {}

        Node(&mut self).aria_description(description);
        self
    }
}

/// Returns a text that VoiceOver reads.
///
/// The place of the call identifies the text. A call that runs several times needs a
/// parent with a different ID each time.
#[track_caller]
fn readable(text: impl Into<SharedString>) -> Text {
    Text::new(ElementId::CodeLocation(*Location::caller()), text.into())
}

/// Shows lines in the font for code. VoiceOver reads each line separately.
pub fn code_lines(
    lines: impl IntoIterator<Item = impl Into<SharedString>>,
    cx: &App,
) -> impl Iterator<Item = Div> {
    let font = cx.theme().mono_font_family.clone();
    lines.into_iter().enumerate().map(move |(index, line)| {
        let line = line.into();
        let line = if line.trim().is_empty() {
            Text::new_inaccessible(line)
        } else {
            text!(id = ("line", index), line)
        };
        div().font_family(font.clone()).child(line)
    })
}

/// Shows secondary information.
///
/// A call that runs several times needs a parent with a different ID each time.
#[track_caller]
pub fn caption(text: impl Into<SharedString>, cx: &App) -> Div {
    caption_style(cx).child(readable(text))
}

/// Creates a [`caption`] inside a button or a row of a list.
///
/// VoiceOver reads only the name and the description of such an element. The caller
/// adds the text to one of them.
pub fn button_note(text: impl Into<SharedString>, cx: &App) -> Div {
    caption_style(cx).child(text.into())
}

fn caption_style(cx: &App) -> Div {
    div()
        .text_size(CAPTION)
        .text_color(cx.theme().muted_foreground)
}

/// Shows an icon in the color of secondary information.
pub fn quiet_icon(icon: IconName, cx: &App) -> Icon {
    Icon::new(icon)
        .small()
        .text_color(cx.theme().muted_foreground)
}

/// Shows a short state inside a button, such as "Only reads". A long text ends with an
/// ellipsis.
///
/// VoiceOver reads only the name and the description of a button. The caller adds the
/// text to one of them.
pub fn badge(text: impl Into<SharedString>, variant: TagVariant) -> Tag {
    Tag::new()
        .with_variant(variant)
        .outline()
        .flex_none()
        .max_w_64()
        .text_size(CAPTION)
        .child(div().min_w_0().truncate().child(text.into()))
}

/// Explains in the middle of a page why the page is empty, or what the user can do.
pub fn empty(
    icon: IconName,
    title: impl Into<SharedString>,
    explanation: impl Into<SharedString>,
) -> Empty {
    Empty::new().size_full().header(
        EmptyHeader::new()
            .max_w(text_width(EXPLANATION_WIDTH))
            .media(
                EmptyMedia::new()
                    .with_variant(EmptyMediaVariant::Icon)
                    .child(Icon::new(icon)),
            )
            .title(EmptyTitle::new().text_size(TITLE).child(text!(title)))
            .description(empty_description(explanation)),
    )
}

/// Returns the explanation of an area without content.
#[track_caller]
pub fn empty_description(text: impl Into<SharedString>) -> EmptyDescription {
    EmptyDescription::new()
        .text_size(BODY)
        .child(readable(text))
}

/// Shows that a page reads its content. The component `Spinner` has no text.
#[track_caller]
pub fn reading(text: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .text_size(BODY)
        .text_color(cx.theme().muted_foreground)
        .child(Spinner::new().small())
        .child(readable(text))
}

/// Shows the title of a part of a page.
pub fn heading(title: impl Into<SharedString>) -> Stateful<Div> {
    let title = title.into();
    div()
        .id(title.clone())
        .role(Role::Heading)
        .aria_label(title.clone())
        .text_size(BODY)
        .font_semibold()
        .child(title)
}

/// Shows a text that a user reads as a whole.
///
/// A call that runs several times needs a parent with a different ID each time.
#[track_caller]
pub fn paragraph(text: impl Into<SharedString>) -> Div {
    div()
        .max_w(text_width(READING_WIDTH))
        .text_size(BODY)
        .line_height(relative(1.5))
        .child(readable(text))
}

/// Returns the text that says whether a row is open. macOS does not get the state of
/// `aria_expanded`.
pub fn open_state(is_open: bool) -> &'static str {
    if is_open { "Expanded" } else { "Collapsed" }
}

/// Returns the button that opens and closes the content of a `Collapsible`. The
/// button shows `content`. VoiceOver reads `label` instead of the content, and then the
/// state and `details`. The caller adds the click handler.
///
/// An `Accordion` cannot replace a row with a second control, because its whole
/// header is one button.
pub fn disclosure(
    id: impl Into<ElementId>,
    is_open: bool,
    label: impl Into<SharedString>,
    details: Option<SharedString>,
    content: impl IntoElement,
    cx: &App,
) -> Button {
    let icon = if is_open {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    let state = open_state(is_open);
    let description = details.map_or_else(
        || SharedString::from(state),
        |details| format!("{state}, {details}").into(),
    );
    Button::new(id)
        .ghost()
        .small()
        .h_auto()
        .px_1()
        .aria_expanded(is_open)
        .accessibility_label(label)
        .accessibility_description(description)
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .text_size(BODY)
                .whitespace_normal()
                .child(quiet_icon(icon, cx).xsmall().flex_none())
                .child(content),
        )
}

/// Shows names with their explanations in two columns.
///
/// Two lists on a page need parents with different IDs.
pub fn facts(facts: impl IntoIterator<Item = (&'static str, SharedString)>) -> impl IntoElement {
    let text_style = |element: Div| element.text_size(BODY).line_height(relative(1.5));
    let facts = facts.into_iter().enumerate();
    facts.fold(fact_list(), |list, (index, (name, text))| {
        let name = div().child(text!(id = ("name", index), name));
        let text = div()
            .max_w(text_width(READING_WIDTH))
            .child(text!(id = ("text", index), text));
        list.item(
            text_style(name).into_any_element(),
            text_style(text).into_any_element(),
            1,
        )
    })
}

/// Returns an empty list with two columns.
fn fact_list() -> DescriptionList {
    DescriptionList::horizontal()
        .large()
        .columns(1)
        .bordered(false)
        .label_width(text_width(FACT_NAME_WIDTH))
}

/// Shows values below their names, for a narrow part of the window.
pub fn properties(
    properties: impl IntoIterator<Item = (&'static str, AnyElement)>,
) -> impl IntoElement {
    let list = DescriptionList::vertical()
        .large()
        .columns(1)
        .bordered(false);
    let properties = properties.into_iter().enumerate();
    properties.fold(list, |list, (index, (name, value))| {
        let name = div()
            .pb_0p5()
            .text_size(CAPTION)
            .child(text!(id = ("name", index), name));
        let value = div()
            .id(("value", index))
            .pb_2()
            .text_size(BODY)
            .line_height(relative(1.45))
            .child(value);
        list.item(name.into_any_element(), value.into_any_element(), 1)
    })
}

/// Returns a link that opens in the browser.
///
/// The `Link` of the components has no role and takes no focus. The `Link` of the
/// base layer has the role and the keys, but no colors.
fn link(url: &'static str, title: &'static str, cx: &App) -> Link {
    let theme = cx.theme();
    let (color, focus) = (theme.link, theme.ring);
    Link::new(url)
        .href(url)
        .open_with(|url, _, _, cx| cx.open_url(url))
        .accessibility_label(title)
        .max_w_full()
        .rounded(theme.radius)
        .border_1()
        .border_color(transparent_black())
        .text_color(color)
        .text_decoration_1()
        .text_decoration_color(color.opacity(0.5))
        .cursor_pointer()
        .hover(move |this| this.text_decoration_1().text_decoration_color(color))
        .focus_visible(move |this| this.border_color(focus))
        .child(title)
}

/// Shows the documents that prove a statement of Pumice.
pub fn sources(sources: &'static [Source], cx: &App) -> impl IntoElement {
    let links = v_flex()
        .gap_1()
        .text_size(CAPTION)
        .text_color(cx.theme().muted_foreground)
        .items_start()
        .children(sources.iter().enumerate().map(|(index, source)| {
            match source.url {
                Some(url) => link(url, source.title, cx).into_any_element(),
                None => div()
                    .child(text!(id = ("source", index), source.title))
                    .into_any_element(),
            }
        }));
    let name = div().text_size(CAPTION).child(text!("Sources"));
    fact_list().item(name.into_any_element(), links.into_any_element(), 1)
}

/// Shows commands as in a terminal, with a button that copies them.
///
/// The component `Clipboard` is only the button, without a place for the text.
pub fn commands(id: impl Into<ElementId>, lines: &[String], cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let commands = SharedString::from(lines.join("\n"));
    h_flex()
        // The button ignores clicks for two seconds after a copy. With the commands in the
        // path of its ID, the button of other commands works at once.
        .id(commands.clone())
        .w_full()
        .items_start()
        .gap_2()
        .pl_3()
        .pr_1()
        .py_1()
        .rounded(theme.radius)
        .bg(theme.muted)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .py_1()
                .text_size(CAPTION)
                .line_height(relative(1.5))
                .children(code_lines(lines.iter().cloned(), cx)),
        )
        .child(
            Clipboard::new(id)
                .small()
                .value(commands)
                .tooltip("Copy the command")
                .accessibility_label("Copy the command")
                .on_copied(|_, window, cx| confirm_copy(window, cx)),
        )
}

/// Warns that macOS shows its dialog for a password.
pub fn administrator_note(cx: &App) -> Div {
    h_flex()
        .gap_1p5()
        .child(quiet_icon(IconName::Lock, cx).xsmall())
        .child(caption("macOS asks for an administrator", cx))
}

/// Shows an important state. The text must also name the state.
pub fn alert(
    id: impl Into<ElementId>,
    icon: IconName,
    level: Level,
    text: impl Into<SharedString>,
    cx: &App,
) -> Alert {
    let variant = match level {
        Level::Good => AlertVariant::Success,
        Level::Unknown => AlertVariant::Default,
        Level::Attention => AlertVariant::Warning,
        Level::Problem => AlertVariant::Error,
    };
    Alert::new(id, text.into())
        .with_variant(variant)
        .icon(Icon::new(icon))
        .banner()
        .small()
        .flex_none()
        .rounded(cx.theme().radius)
        .text_size(BODY)
        .line_height(relative(1.5))
}

/// Shows an important state with its buttons. The text must also name the state.
///
/// The component `Alert` accepts only a text as its content, so a message with
/// buttons cannot use the component.
pub fn banner(icon: IconName, color: Hsla, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .items_start()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(cx.theme().radius)
        .bg(color.opacity(0.09))
        .text_size(BODY)
        .line_height(relative(1.5))
        .child(
            div()
                .flex_none()
                .pt_0p5()
                .child(Icon::new(icon).small().text_color(color)),
        )
        .child(div().flex_1().min_w_0().child(content))
}

/// Returns an area with the component `Scrollbar` at its edge. The caller adds the
/// content. A handle can scroll to one of its children.
pub fn scroll_area(
    id: &'static str,
    handle: &ScrollHandle,
    content: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
) -> Div {
    let area = div()
        .id(id)
        .size_full()
        .overflow_y_scroll()
        .track_scroll(handle);
    div()
        .relative()
        .size_full()
        .min_h_0()
        .child(content(area))
        .child(
            div()
                .absolute()
                .inset_0()
                .child(Scrollbar::vertical(handle)),
        )
}

/// Returns a button with only an icon. The tooltip and VoiceOver use `label`.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: impl Into<SharedString>,
) -> Button {
    let label = label.into();
    Button::new(id)
        .ghost()
        .small()
        .icon(Icon::new(icon))
        .accessibility_label(label.clone())
        .tooltip(label)
}

/// Confirms a copy with a text. The button shows only another icon.
fn confirm_copy(window: &mut Window, cx: &mut App) {
    struct Copied;
    window.push_notification(
        notice(None, "Copied the command")
            .id::<Copied>()
            .with_type(NotificationType::Success),
        cx,
    );
}
