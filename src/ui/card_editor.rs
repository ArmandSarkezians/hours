//! Centered modal for creating or editing a card.

use chrono::NaiveDate;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::{prelude::*, *};

use super::space;

use super::Workspace;
use super::widgets::{button, kbd, pill, primary_button};
use crate::store::{CardId, ColumnKey};

#[derive(Clone, Copy, Debug)]
pub enum EditTarget {
    Existing(CardId),
    New {
        day: Option<NaiveDate>,
        column: ColumnKey,
    },
}

pub struct CardEditor {
    pub target: EditTarget,
    title: Entity<InputState>,
    description: Entity<TextareaState>,
    /// Saves on Enter in the title; set by the workspace.
    pub on_enter: Option<Subscription>,
}

impl CardEditor {
    pub fn new(
        target: EditTarget,
        title: &str,
        description: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let title_text = title.to_string();
        let title = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Title");
            state.set_value(title_text, window, cx);
            state
        });
        let description_text = description.to_string();
        let description = cx.new(|cx| {
            let mut state = TextareaState::new(window, cx)
                .placeholder("Add a description…")
                .auto_grow(6, 18);
            state.set_value(description_text, window, cx);
            state
        });
        title.update(cx, |state, cx| state.focus(window, cx));
        Self {
            target,
            title,
            description,
            on_enter: None,
        }
    }

    pub fn title_input(&self) -> &Entity<InputState> {
        &self.title
    }

    pub fn values(&self, cx: &App) -> (String, String) {
        (
            self.title.read(cx).value().trim().to_string(),
            self.description.read(cx).value().trim_end().to_string(),
        )
    }
}

impl Workspace {
    pub(super) fn render_card_editor(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let editor = self.editor.as_ref().expect("editor is open");
        let (column, day) = match editor.target {
            EditTarget::Existing(id) => self
                .store
                .get(id)
                .map(|c| (c.column, c.day))
                .unwrap_or((ColumnKey::Todo, None)),
            EditTarget::New { day, column } => (column, day),
        };
        let tint = theme.tint(self.settings.column_color(column));
        let existing = match editor.target {
            EditTarget::Existing(id) => Some(id),
            EditTarget::New { .. } => None,
        };
        let is_done = column == ColumnKey::Done;

        div()
            .id("editor-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .bg(theme.overlay)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_editor(true, window, cx);
                }),
            )
            .child(
                div()
                    .id("editor")
                    .w(px(600.))
                    .max_w(relative(0.94))
                    .max_h(relative(0.85))
                    .flex()
                    .flex_col()
                    .gap(px(space::L))
                    .p(px(space::L))
                    .rounded(px(14.))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_2xl()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(space::M))
                            .child(pill(column.title(), tint))
                            .when_some(day, |d, day| {
                                d.child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(theme.text_muted)
                                        .child(day.format("%a, %b %-d").to_string()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .child(Input::new(&editor.title).appearance(false)),
                    )
                    .child(div().h(px(1.)).bg(theme.border))
                    .child(
                        div()
                            .text_size(px(14.))
                            .child(Textarea::new(&editor.description).appearance(false)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(space::M))
                            .when_some(existing, |d, id| {
                                d.child(
                                    button("delete", "Delete", &theme)
                                        .text_color(
                                            theme.tint(crate::theme::PaletteColor::Red).accent,
                                        )
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.close_editor(false, window, cx);
                                            this.delete_card(id, cx);
                                        })),
                                )
                                .when(
                                    column != ColumnKey::Sidebar,
                                    |d| {
                                        d.child(
                                            button(
                                                "toggle-done",
                                                if is_done { "Reopen" } else { "Mark done" },
                                                &theme,
                                            )
                                            .on_click(
                                                cx.listener(move |this, _, window, cx| {
                                                    this.close_editor(true, window, cx);
                                                    let to = if is_done {
                                                        ColumnKey::Todo
                                                    } else {
                                                        ColumnKey::Done
                                                    };
                                                    this.drop_card(id, to, None, cx);
                                                }),
                                            ),
                                        )
                                        .child(
                                            button("tomorrow", "Tomorrow ›", &theme).on_click(
                                                cx.listener(move |this, _, window, cx| {
                                                    this.close_editor(true, window, cx);
                                                    this.send_to_next_day(id, cx);
                                                }),
                                            ),
                                        )
                                    },
                                )
                            })
                            .child(div().flex_1())
                            .child(kbd("↵", &theme))
                            .child(primary_button("save", "Done", &theme).on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.close_editor(true, window, cx);
                                },
                            ))),
                    ),
            )
    }
}
