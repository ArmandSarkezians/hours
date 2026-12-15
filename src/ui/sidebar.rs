//! Long-running tasks. Dragging one onto the board moves it there.

use gpui_kit::{prelude::*, *};

use super::Workspace;
use super::card::DraggedCard;
use super::card_editor::EditTarget;
use crate::store::ColumnKey;
use crate::theme::PaletteColor;

pub const SIDEBAR_MIN_WIDTH: f32 = 200.;
pub const SIDEBAR_MAX_WIDTH: f32 = 560.;

/// Drag payload for the resize handle on the sidebar's right edge.
#[derive(Clone)]
pub struct SidebarResize;

impl Render for SidebarResize {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Workspace {
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let tint = theme.tint(self.settings.column_color(ColumnKey::Sidebar));
        let accent = theme.tint(PaletteColor::Blue).accent;
        let cards: Vec<_> = self.store.sidebar().to_vec();

        div()
            .id("sidebar")
            .relative()
            .w(px(self.settings.sidebar_width))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar_bg)
            .border_r_1()
            .border_color(theme.border)
            .drag_over::<DraggedCard>(move |s, _, _, _| s.bg(accent.opacity(0.08)))
            .on_drop(cx.listener(|this, dragged: &DraggedCard, _, cx| {
                this.store.move_card(dragged.id, None, ColumnKey::Sidebar, None);
                if this.selected == Some(dragged.id) {
                    this.selected = None;
                }
                cx.notify();
            }))
            .child(
                div()
                    .pt(px(46.))
                    .px(px(16.))
                    .pb(px(10.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("LONG-RUNNING"),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("new-sidebar-task")
                            .size(px(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(theme.button_hover)
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.text.opacity(0.2)))
                            .child(plus_icon(10., 1.5, theme.text))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_editor(EditTarget::New { day: None, column: ColumnKey::Sidebar }, window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .id("sidebar-cards")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(10.))
                    .pb(px(16.))
                    .flex()
                    .flex_col()
                    .children(cards.iter().map(|card| self.render_card(card, tint, cx)))
                    .when(cards.is_empty(), |d| {
                        d.child(
                            div()
                                .px(px(6.))
                                .py(px(8.))
                                .text_size(px(13.))
                                .text_color(theme.text_faint)
                                .child("Ongoing work lives here. Drag a task onto an hour to schedule it."),
                        )
                    }),
            )
            .child(
                div()
                    .id("sidebar-resize")
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(-3.))
                    .w(px(6.))
                    .cursor_col_resize()
                    .hover(move |s| s.bg(accent.opacity(0.35)))
                    .on_drag(SidebarResize, |_, _, _, cx| cx.new(|_| SidebarResize)),
            )
    }
}

/// A plus sign drawn from two bars, so it is centered exactly (a text "+"
/// sits wherever the font's metrics put it).
fn plus_icon(size: f32, thickness: f32, color: Hsla) -> Div {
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
