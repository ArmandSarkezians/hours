//! A single card, and the value carried while one is dragged.

use gpui_kit::{prelude::*, *};

use super::space;

use super::Workspace;
use super::card_editor::EditTarget;
use crate::store::{Card, CardId, ColumnKey};
use crate::theme::Tint;

pub const CARD_WIDTH: f32 = 236.;

/// Drag payload. It also renders the floating preview under the cursor.
#[derive(Clone)]
pub struct DraggedCard {
    pub id: CardId,
    pub title: SharedString,
    pub tint: Tint,
    pub text: Hsla,
}

impl Render for DraggedCard {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(CARD_WIDTH))
            .px(px(space::M))
            .py(px(space::M))
            .rounded(px(8.))
            .bg(self.tint.card_hover)
            .text_color(self.text)
            .text_size(px(14.))
            .font_family(".SystemUIFont")
            .font_weight(FontWeight::MEDIUM)
            .shadow_lg()
            .opacity(0.95)
            .child(self.title.clone())
    }
}

impl Workspace {
    pub(super) fn render_card(
        &self,
        card: &Card,
        tint: Tint,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let id = card.id;
        let column = card.column;
        let selected = self.selected == Some(id) && column != ColumnKey::Sidebar;
        let done = column == ColumnKey::Done;
        let payload = DraggedCard {
            id,
            title: card.title.clone().into(),
            tint,
            text: theme.text,
        };
        let has_description = !card.description.trim().is_empty();

        div()
            .id(("card", id as u64))
            .w_full()
            .flex()
            .flex_col()
            // Drop indicator: a line above the card the drop would land before.
            .child(
                div()
                    .h(px(2.))
                    .mx(px(space::S))
                    .rounded(px(1.))
                    .mb(px(space::S))
                    .drag_over::<DraggedCard>(move |s, dragged, _, _| {
                        if dragged.id == id {
                            s
                        } else {
                            s.bg(tint.accent)
                        }
                    }),
            )
            .child(
                div()
                    .w_full()
                    .px(px(space::M))
                    .py(px(space::M))
                    .rounded(px(8.))
                    .bg(tint.card_bg)
                    .border_1()
                    .border_color(if selected {
                        theme.selection
                    } else {
                        theme.border.opacity(0.0)
                    })
                    .when(!theme.dark, |d| d.shadow_xs())
                    .hover(move |s| s.bg(tint.card_hover))
                    .cursor_pointer()
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .when(done, |d| d.text_color(theme.text_muted).line_through())
                            .child(card.title.clone()),
                    )
                    .when(has_description, |d| {
                        d.child(
                            div()
                                .mt(px(space::S))
                                .text_size(px(12.))
                                .text_color(theme.text_faint)
                                .line_clamp(2)
                                .child(card.description.clone()),
                        )
                    }),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_editor(EditTarget::Existing(id), window, cx);
            }))
            .on_drag(payload, |payload, _, _, cx| cx.new(|_| payload.clone()))
            .on_drop(cx.listener(move |this, dragged: &DraggedCard, _, cx| {
                if column == ColumnKey::Sidebar {
                    this.store
                        .move_card(dragged.id, None, ColumnKey::Sidebar, Some(id));
                    cx.notify();
                } else {
                    this.drop_card(dragged.id, column, Some(id), cx);
                }
            }))
    }
}
