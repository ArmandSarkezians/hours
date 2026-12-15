//! The day's columns: a horizontally scrolling row, or in compact mode
//! (narrow windows) a vertically scrolling stack.

use gpui_kit::{prelude::*, *};

use super::space;

use super::Workspace;
use super::card::{CARD_WIDTH, DraggedCard};
use super::card_editor::EditTarget;
use super::widgets::pill;
use crate::store::ColumnKey;
use crate::theme::PaletteColor;

pub const COLUMN_WIDTH: f32 = CARD_WIDTH + 2. * space::M;
const COLUMN_GAP: f32 = space::L;
const BOARD_PADDING: f32 = space::L;

/// Left edge of column `ix` inside the scrolling board.
pub fn column_offset(ix: usize) -> f32 {
    BOARD_PADDING + ix as f32 * (COLUMN_WIDTH + COLUMN_GAP)
}

impl Workspace {
    pub(super) fn render_board(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let columns = self.columns();
        if self.compact {
            return div()
                .id("board")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .track_scroll(&self.board_scroll)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(space::M))
                        .px(px(space::L))
                        .pb(px(space::L))
                        .children(columns.into_iter().map(|col| self.render_column(col, cx))),
                )
                .into_any_element();
        }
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
                    .pb(px(space::L))
                    .children(columns.into_iter().map(|col| self.render_column(col, cx))),
            )
            .into_any_element()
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
        let compact = self.compact;
        let new_card = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.selected_column = column;
            this.open_editor(
                EditTarget::New {
                    day: Some(day),
                    column,
                },
                window,
                cx,
            );
        };

        div()
            .id(SharedString::from(format!("col-{}", column.as_db())))
            .when(compact, |d| d.w_full())
            .when(!compact, |d| d.w(px(COLUMN_WIDTH)).max_h_full())
            .flex_none()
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
                    .gap(px(space::M))
                    .px(px(space::M))
                    .pt(px(space::M))
                    .pb(px(space::M))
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
                    // Compact columns add cards from the header to save height.
                    .when(compact, |d| {
                        d.child(
                            div()
                                .id("add-card")
                                .size(px(22.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .text_color(tint.accent)
                                .cursor_pointer()
                                .hover(move |s| s.bg(tint.card_bg))
                                .child(super::widgets::plus_icon(10., 1.5, tint.accent))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    new_card(this, window, cx)
                                })),
                        )
                    })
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
                    .when(!compact, |d| {
                        d.flex_shrink(1.)
                            .min_h_0()
                            .overflow_y_scroll()
                            // Sideways swipes belong to the board, not this list.
                            .restrict_scroll_to_axis()
                    })
                    .when(compact, |d| d.pb(px(if count > 0 { 6. } else { 2. })))
                    .px(px(space::M))
                    .flex()
                    .flex_col()
                    .children(cards.iter().map(|card| self.render_card(card, tint, cx))),
            )
            // Footer
            .when(!compact, |d| {
                d.child(
                    div()
                        .id("new-card")
                        .mx(px(space::M))
                        .mt(px(space::S))
                        .mb(px(space::M))
                        .px(px(space::M))
                        .py(px(space::M))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(tint.accent.opacity(if theme.dark { 0.25 } else { 0.3 }))
                        .text_color(tint.accent)
                        .text_size(px(14.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(tint.card_bg))
                        .child("+  New card")
                        .on_click(
                            cx.listener(move |this, _, window, cx| new_card(this, window, cx)),
                        ),
                )
            })
            .when(compact, |d| d.pb(px(space::S)))
    }

    fn render_color_picker(
        &self,
        column: ColumnKey,
        current: PaletteColor,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        div()
            .mx(px(space::M))
            .mb(px(space::M))
            .p(px(space::M))
            .rounded(px(8.))
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(space::M))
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
