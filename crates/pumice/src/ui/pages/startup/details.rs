//! The properties of the selected startup item.

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _,
    component::{Sizable as _, StyledExt as _, button::Button, v_flex},
    div,
    prelude::FluentBuilder as _,
    relative,
};
use pumice_core::{Level, StartupItem, StartupKind};

use super::{StartupPage, texts};
use crate::{
    assets::IconName,
    format,
    theme::{BODY, TITLE},
    ui::{
        elements::{alert, caption, code, paragraph},
        system::System,
    },
};

impl StartupPage {
    pub(super) fn render_details(
        &self,
        item: &StartupItem,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let fact = |name: &'static str, value: SharedString| {
            v_flex().gap_0p5().child(caption(name, cx)).child(
                div()
                    .text_size(BODY)
                    .line_height(relative(1.45))
                    .child(value),
            )
        };
        let program = item
            .program
            .as_ref()
            .map(|program| fact("Program", format::path(program).into()));
        let arguments = (!item.arguments.is_empty()).then(|| {
            v_flex()
                .gap_0p5()
                .child(caption("Arguments", cx))
                .children(item.arguments.iter().map(|argument| {
                    code(argument.clone(), cx)
                        .text_size(BODY)
                        .line_height(relative(1.45))
                }))
        });
        let file = item
            .file
            .as_ref()
            .map(|file| fact("File", format::path(file).into()));
        let label = item
            .label
            .as_ref()
            .map(|label| fact("Label", label.clone().into()));
        let revealed = item.file.clone().or_else(|| item.program.clone());
        let reveal = revealed.map(|path| {
            Button::new("reveal-startup-item")
                .outline()
                .small()
                .icon(IconName::FolderOpen)
                .label(if item.file.is_some() {
                    "Show the file in the Finder"
                } else {
                    "Show the app in the Finder"
                })
                .on_click(move |_, _, cx| cx.reveal_path(&path))
        });
        let problem = item.problem.as_ref().map(|problem| {
            alert(
                "startup-problem",
                IconName::TriangleAlert,
                Level::Attention,
                format!("{}.", texts::problem(problem)),
                cx,
            )
        });
        let is_own = item.can_change();
        v_flex()
            .p_6()
            .gap_4()
            .child(
                v_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .id("startup-title")
                            .role(Role::Heading)
                            .text_size(TITLE)
                            .font_semibold()
                            .line_height(relative(1.25))
                            .child(item.title.clone()),
                    )
                    .child(caption(kind(item.kind), cx)),
            )
            .children(problem)
            .child(fact("State", texts::long_state(item).into()))
            .child(fact("Starts", texts::triggers(item).into()))
            .children(program)
            .children(arguments)
            .child(fact("Signed by", format::signer(&item.signer).into()))
            .children(file)
            .children(label)
            .children(texts::lock(item).map(paragraph))
            .child(
                v_flex()
                    .items_start()
                    .gap_2()
                    .children(reveal)
                    .when(!is_own, |this| {
                        this.child(
                            Button::new("login-items-settings")
                                .outline()
                                .small()
                                .icon(IconName::ExternalLink)
                                .label(System::LoginItemsSettings.label())
                                .on_click(|_, _, cx| System::LoginItemsSettings.open(cx)),
                        )
                    }),
            )
    }
}

/// Explains a kind of items.
fn kind(kind: StartupKind) -> &'static str {
    match kind {
        StartupKind::LoginItem => "An app that opens at login",
        StartupKind::Agent => "A program that runs for the user",
        StartupKind::Daemon => "A program that runs with the rights of the system",
    }
}
