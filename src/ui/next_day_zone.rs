//! Drop strip on the right edge. It stays hidden until a dragged card
//! enters the right 10% of the window, then fades in as a gradient;
//! releasing there sends the card to the next day's To-Do.

use gpui_kit::{prelude::*, *};

use super::space;

use super::Workspace;
use super::card::DraggedCard;
use crate::theme::PaletteColor;

/// Share of the window width, from the right, that reveals the strip.
pub const EDGE_FRACTION: f32 = 0.10;
/// Narrow windows still get a usable target.
pub const EDGE_MIN_WIDTH: f32 = 72.;

impl Workspace {
    /// Tracks whether a dragged card is near the right edge.
    pub(super) fn on_card_drag_move(
        &mut self,
        event: &DragMoveEvent<DraggedCard>,
        cx: &mut Context<Self>,
    ) {
        // Picking a card up from the drawer reveals the board to drop on.
        // The drawer moves off-screen rather than unmounting: GPUI drops the
        // mouse-up if the element a drag started from disappears.
        if self.drawer_open && !self.drawer_stashed {
            self.drawer_stashed = true;
            cx.notify();
        }
        let bounds = event.bounds;
        let zone = (bounds.size.width.as_f32() * EDGE_FRACTION).max(EDGE_MIN_WIDTH);
        let threshold = bounds.origin.x + bounds.size.width - px(zone);
        let near = event.event.position.x >= threshold;
        if near != self.near_right_edge {
            self.near_right_edge = near;
            cx.notify();
        }
    }

    pub(super) fn render_next_day_zone(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let accent = theme.tint(PaletteColor::Green).accent;
        let next = self.next_day();
        let label = if Some(next) == self.today.succ_opt() {
            "Tomorrow".to_string()
        } else {
            next.format("%a, %b %-d").to_string()
        };
        let glow = linear_gradient(
            90.,
            linear_color_stop(accent.opacity(0.0), 0.),
            linear_color_stop(accent.opacity(if theme.dark { 0.6 } else { 0.5 }), 1.),
        );

        div()
            .id("next-day-zone")
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(relative(EDGE_FRACTION))
            .min_w(px(EDGE_MIN_WIDTH))
            .flex()
            .flex_col()
            .items_end()
            .justify_center()
            .pr(px(space::L))
            .gap(px(space::S))
            .bg(glow)
            .text_color(theme.text)
            .on_drop(cx.listener(|this, dragged: &DraggedCard, _, cx| {
                this.near_right_edge = false;
                this.send_to_next_day(dragged.id, cx);
            }))
            .child(div().text_size(px(22.)).child("›"))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            )
            .child(div().text_size(px(11.)).opacity(0.75).child("To-Do"))
    }
}
