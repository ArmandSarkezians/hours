//! The horizontally scrolling row of day columns.

use gpui_kit::{prelude::*, *};

use super::Workspace;
use super::card::{CARD_WIDTH, DraggedCard};
use super::card_editor::EditTarget;
use super::widgets::pill;
use crate::store::ColumnKey;
use crate::theme::PaletteColor;

pub const COLUMN_WIDTH: f32 = CARD_WIDTH + 20.;
const COLUMN_GAP: f32 = 12.;
const BOARD_PADDING: f32 = 20.;

/// Left edge of column `ix` inside the scrolling board.
pub fn column_offset(ix: usize) -> f32 {
    BOARD_PADDING + ix as f32 * (COLUMN_WIDTH + COLUMN_GAP)
}

impl Workspace {
    pub(super) fn render_board(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let columns = self.columns();
        div()
            .id("board")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .overflow_x_scroll()
            .track_scroll(&self.board_scroll)
            .child(
                div()
                    // Sized to its columns, so the board has something to scroll.
                    .flex_none()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(COLUMN_GAP))
                    .px(px(BOARD_PADDING))
                    .pb(px(20.))
                    .children(columns.into_iter().map(|col| self.render_column(col, cx))),
            )
    }

    fn render_column(&self, column: ColumnKey, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let color = self.settings.column_color(column);
        let tint = theme.tint(color);
        let cards: Vec<_> = self.store.column(self.day, column).cloned().collect();
        let count = cards.len();
        let is_current_hour = matches!(column, ColumnKey::Hour(h)
            if self.day == self.today && chrono::Timelike::hour(&chrono::Local::now()) == h as u32);
        let picker_open = self.color_picker == Some(column);
        let day = self.day;

        div()
            .id(SharedString::from(format!("col-{}", column.as_db())))
            .w(px(COLUMN_WIDTH))
            .flex_none()
            .max_h_full()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .bg(tint.column_bg)
            .border_1()
            .border_color(theme.border.opacity(0.0))
            .drag_over::<DraggedCard>(move |s, _, _, _| s.border_color(tint.accent.opacity(0.7)))
            .on_drop(cx.listener(move |this, dragged: &DraggedCard, _, cx| {
                this.drop_card(dragged.id, column, None, cx);
            }))
            // Header
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .px(px(10.))
                    .pt(px(10.))
                    .pb(px(6.))
                    .child(pill(column.title(), tint))
                    .when(is_current_hour, |d| {
                        d.child(div().size(px(6.)).rounded_full().bg(tint.accent))
                    })
                    .child(div().text_size(px(13.)).text_color(theme.text_faint).child(
                        if count > 0 {
                            count.to_string()
                        } else {
                            String::new()
                        },
                    ))
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("color-dot")
                            .size(px(12.))
                            .rounded_full()
                            .bg(tint.pill_bg)
                            .border_1()
                            .border_color(theme.border)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.color_picker = if this.color_picker == Some(column) {
                                    None
                                } else {
                                    Some(column)
                                };
                                cx.stop_propagation();
                                cx.notify();
                            })),
                    ),
            )
            .when(picker_open, |d| {
                d.child(self.render_color_picker(column, color, cx))
            })
            // Cards
            .child(
                div()
                    .id("cards")
                    .flex_shrink(1.)
                    .min_h_0()
                    .overflow_y_scroll()
                    // Sideways swipes belong to the board, not this list.
                    .restrict_scroll_to_axis()
                    .px(px(10.))
                    .flex()
                    .flex_col()
                    .children(cards.iter().map(|card| self.render_card(card, tint, cx))),
            )
            // Footer
            .child(
                div()
                    .id("new-card")
                    .mx(px(10.))
                    .mt(px(4.))
                    .mb(px(10.))
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(tint.accent.opacity(if theme.dark { 0.25 } else { 0.3 }))
                    .text_color(tint.accent)
                    .text_size(px(14.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(tint.card_bg))
                    .child("+  New card")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.selected_column = column;
                        this.open_editor(
                            EditTarget::New {
                                day: Some(day),
                                column,
                            },
                            window,
                            cx,
                        );
                    })),
            )
    }

    fn render_color_picker(
        &self,
        column: ColumnKey,
        current: PaletteColor,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        div()
            .mx(px(10.))
            .mb(px(6.))
            .p(px(6.))
            .rounded(px(8.))
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(6.))
            .children(PaletteColor::ALL.into_iter().map(|color| {
                let tint = theme.tint(color);
                div()
                    .id(SharedString::from(format!("swatch-{}", color.name())))
                    .size(px(18.))
                    .rounded(px(5.))
                    .bg(tint.pill_bg)
                    .border_2()
                    .border_color(if color == current {
                        theme.text
                    } else {
                        theme.border.opacity(0.0)
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let db = this.store.db();
                        this.settings.set_column_color(db, column, color);
                        this.color_picker = None;
                        cx.stop_propagation();
                        cx.notify();
                    }))
            }))
    }
}
