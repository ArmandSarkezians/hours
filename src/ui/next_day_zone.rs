//! Drop strip on the right edge: release a card here to send it to the
//! next day's To-Do. It lights up with a gradient while a card hovers it.

use gpui_kit::{prelude::*, *};

use super::Workspace;
use super::card::DraggedCard;
use crate::theme::PaletteColor;

impl Workspace {
    pub(super) fn render_next_day_zone(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let accent = theme.tint(PaletteColor::Green).accent;
        let dragging = cx.has_active_drag();
        let next = self.next_day();
        let label = if next == self.today.succ_opt().unwrap_or(self.today) {
            "Tomorrow".to_string()
        } else {
            next.format("%a %-d").to_string()
        };

        let glow = linear_gradient(
            90.,
            linear_color_stop(accent.opacity(0.0), 0.),
            linear_color_stop(accent.opacity(if theme.dark { 0.55 } else { 0.45 }), 1.),
        );

        div()
            .id("next-day-zone")
            .w(px(if dragging { 96. } else { 28. }))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .border_l_1()
            .border_color(if dragging {
                accent.opacity(0.35)
            } else {
                theme.border
            })
            .text_color(if dragging {
                theme.text_muted
            } else {
                theme.text_faint
            })
            .drag_over::<DraggedCard>(move |s, _, _, _| {
                s.bg(glow).border_color(accent).text_color(theme.text)
            })
            .on_drop(cx.listener(|this, dragged: &DraggedCard, _, cx| {
                this.send_to_next_day(dragged.id, cx);
            }))
            .child(div().text_size(px(18.)).child("›"))
            .when(dragging, |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_center()
                        .child(label),
                )
                .child(div().text_size(px(11.)).opacity(0.7).child("To-Do"))
            })
    }
}
