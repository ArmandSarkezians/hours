//! Small shared building blocks.

use gpui_kit::{prelude::*, *};

use super::space;

use crate::theme::{Theme, Tint};

/// A colored label like Notion's select pills.
pub fn pill(text: impl Into<SharedString>, tint: Tint) -> Div {
    div()
        .h(px(20.))
        .flex()
        .items_center()
        .px(px(space::M))
        .rounded(px(4.))
        .bg(tint.pill_bg)
        .text_color(tint.pill_text)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

/// A quiet text button.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let hover = theme.button_hover;
    div()
        .id(id)
        .px(px(space::M))
        .py(px(space::S))
        .rounded(px(6.))
        .bg(theme.button_bg)
        .text_size(px(13.))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(label.into())
}

/// A keyboard shortcut chip.
pub fn kbd(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .h(px(20.))
        .flex()
        .items_center()
        .px(px(space::S))
        .rounded(px(4.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.button_bg)
        .text_size(px(12.))
        .text_color(theme.text_muted)
        .child(text.into())
}

/// The emphasized button of a dialog.
pub fn primary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let bg = theme.primary;
    div()
        .id(id)
        .px(px(space::M))
        .py(px(space::S))
        .rounded(px(6.))
        .bg(bg)
        .text_color(white())
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(bg.opacity(0.88)))
        .child(label.into())
}

/// A plus sign drawn from two bars, so it is centered exactly (a text "+"
/// sits wherever the font's metrics put it).
pub fn plus_icon(size: f32, thickness: f32, color: Hsla) -> Div {
    let offset = (size - thickness) / 2.;
    div()
        .relative()
        .size(px(size))
        .child(
            div()
                .absolute()
                .left_0()
                .top(px(offset))
                .w(px(size))
                .h(px(thickness))
                .rounded(px(1.))
                .bg(color),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(offset))
                .h(px(size))
                .w(px(thickness))
                .rounded(px(1.))
                .bg(color),
        )
}
