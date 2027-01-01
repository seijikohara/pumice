//! The properties of the selected startup item.

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _,
    component::{Sizable as _, StyledExt as _, button::Button, v_flex},
    div,
    prelude::FluentBuilder as _,
    relative, text,
};
use pumice_core::{Level, StartupItem, StartupKind};

use super::{StartupPage, texts};
use crate::{
    assets::IconName,
    format,
    theme::TITLE,
    ui::{
        elements::{alert, caption, code_lines, paragraph, properties},
        system::System,
    },
};

impl StartupPage {
    pub(super) fn render_details(
        &self,
        item: &StartupItem,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = |text: String| div().child(text!(text)).into_any_element();
        let mut facts = vec![
            ("State", text(texts::long_state(item))),
            ("Starts", text(texts::triggers(item))),
        ];
        if let Some(program) = &item.program {
            facts.push(("Program", text(format::path(program))));
        }
        if !item.arguments.is_empty() {
            let arguments = code_lines(item.arguments.iter().cloned(), cx);
            facts.push(("Arguments", v_flex().children(arguments).into_any_element()));
        }
        facts.push(("Signed by", text(format::signer(&item.signer))));
        if let Some(file) = &item.file {
            facts.push(("File", text(format::path(file))));
        }
        if let Some(label) = &item.label {
            facts.push(("Label", text(label.clone())));
        }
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
                            .aria_label(item.title.clone())
                            .text_size(TITLE)
                            .font_semibold()
                            .line_height(relative(1.25))
                            .child(item.title.clone()),
                    )
                    .child(caption(kind(item.kind), cx)),
            )
            .children(problem)
            .child(properties(facts))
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
