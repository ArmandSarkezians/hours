//! Date title, sidebar toggle, search and day navigation.
//!
//! Wide windows use one row. Compact windows stack the date and day
//! navigation over a full-width search field.

use gpui_kit::{prelude::*, *};

use super::Workspace;
use super::widgets::button;
use crate::keymap::Command;
use crate::theme::Theme;

/// Room for the macOS traffic lights when nothing sits under them.
const TRAFFIC_LIGHT_INSET: f32 = 80.;

/// A small "sidebar" glyph: a rounded frame with a filled left panel.
fn sidebar_icon(color: Hsla) -> Div {
    div()
        .w(px(16.))
        .h(px(13.))
        .rounded(px(3.))
        .border(px(1.5))
        .border_color(color)
        .flex()
        .child(div().w(px(4.)).h_full().bg(color))
}

fn icon_button(id: &'static str, theme: &Theme) -> Stateful<Div> {
    let hover = theme.button_hover;
    div()
        .id(id)
        .size(px(28.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
}

impl Workspace {
    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let compact = self.compact;
        let offset = (self.day - self.today).num_days();
        let sidebar_shown = if compact {
            self.drawer_open
        } else {
            self.settings.sidebar_open
        };

        let toggle = icon_button("toggle-sidebar", &theme)
            .child(sidebar_icon(if sidebar_shown {
                theme.text
            } else {
                theme.text_muted
            }))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)));

        let title = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(px(if compact { 20. } else { 30. }))
            .font_weight(FontWeight::BOLD)
            .child(
                self.day
                    .format(if compact { "%a, %b %-d" } else { "%A, %B %-d" })
                    .to_string(),
            );

        let nav = div()
            .flex()
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .child(button("prev-day", "‹", &theme).on_click(
                cx.listener(|this, _, window, cx| this.run(Command::PrevDay, window, cx)),
            ))
            .child(
                button("today", "Today", &theme)
                    .when(offset == 0, |b| b.text_color(theme.text_faint))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.run(Command::Today, window, cx)),
                    ),
            )
            .child(button("next-day", "›", &theme).on_click(
                cx.listener(|this, _, window, cx| this.run(Command::NextDay, window, cx)),
            ));

        // Inset past the traffic lights unless the docked sidebar is under them.
        let left = if self.sidebar_docked() {
            16.
        } else {
            TRAFFIC_LIGHT_INSET
        };

        if compact {
            return div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .pl(px(12.))
                .pr(px(12.))
                .pt(px(8.))
                .pb(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .pl(px(TRAFFIC_LIGHT_INSET - 12.))
                        .child(toggle)
                        .child(title)
                        .child(nav),
                )
                .child(div().flex().child(self.render_search_field(cx)))
                .into_any_element();
        }

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .pl(px(left))
            .pr(px(20.))
            .pt(px(12.))
            .pb(px(16.))
            .child(toggle)
            .child(title)
            .child(self.render_search_field(cx))
            .child(div().w(px(6.)))
            .child(nav)
            .into_any_element()
    }
}
