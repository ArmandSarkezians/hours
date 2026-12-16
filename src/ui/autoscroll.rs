//! Dragging a card near the board's edge scrolls the board, so a card can
//! travel from 9am to 4pm without a wide window. Sideways in the normal
//! layout, up and down in the narrow one.

use std::time::Duration;

use gpui_kit::{prelude::*, *};

use super::Workspace;
use super::card::DraggedCard;

/// How close to the edge (px) scrolling starts.
const EDGE: f32 = 72.;
/// Scroll speed at the very edge, px per frame.
const MAX_SPEED: f32 = 24.;
const FRAME: Duration = Duration::from_millis(16);

/// Speed toward `lo` (negative) or `hi` (positive), ramping up nearer the edge.
fn edge_speed(p: f32, lo: f32, hi: f32) -> f32 {
    if p < lo + EDGE {
        -MAX_SPEED * (1. - ((p - lo) / EDGE).clamp(0., 1.))
    } else if p > hi - EDGE {
        MAX_SPEED * (1. - ((hi - p) / EDGE).clamp(0., 1.))
    } else {
        0.
    }
}

impl Workspace {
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

        let bounds = self.board_scroll.bounds();
        let pos = event.event.position;
        self.autoscroll = if self.compact {
            edge_speed(
                pos.y.as_f32(),
                bounds.top().as_f32(),
                bounds.bottom().as_f32(),
            )
        } else {
            edge_speed(
                pos.x.as_f32(),
                bounds.left().as_f32(),
                bounds.right().as_f32(),
            )
        };
        if self.autoscroll != 0. && !self.autoscrolling {
            self.autoscrolling = true;
            // Keeps scrolling while the pointer rests in the edge zone.
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(FRAME).await;
                    let more = this
                        .update(cx, |this, cx| this.autoscroll_step(cx))
                        .unwrap_or(false);
                    if !more {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    /// One frame of edge scrolling. Returns whether to keep going.
    fn autoscroll_step(&mut self, cx: &mut Context<Self>) -> bool {
        if !cx.has_active_drag() || self.autoscroll == 0. {
            self.autoscroll = 0.;
            self.autoscrolling = false;
            return false;
        }
        let speed = px(self.autoscroll);
        let max = self.board_scroll.max_offset();
        let mut offset = self.board_scroll.offset();
        if self.compact {
            offset.y = (offset.y - speed).clamp(-max.y, px(0.));
        } else {
            offset.x = (offset.x - speed).clamp(-max.x, px(0.));
        }
        self.board_scroll.set_offset(offset);
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::edge_speed;

    #[test]
    fn speeds_up_toward_each_edge() {
        assert_eq!(edge_speed(500., 0., 1000.), 0.);
        assert!(edge_speed(10., 0., 1000.) < edge_speed(60., 0., 1000.));
        assert!(edge_speed(10., 0., 1000.) < 0.);
        assert!(edge_speed(995., 0., 1000.) > edge_speed(940., 0., 1000.));
        assert!(edge_speed(995., 0., 1000.) > 0.);
    }
}
