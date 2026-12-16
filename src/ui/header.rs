//! The top row: sidebar toggle (when the sidebar is hidden), date, search
//! and day navigation.
//!
//! Wide windows use one row. Compact windows stack the date and day
//! navigation over a full-width search field. Every row is `TOP_ROW` tall
//! and starts at the outer margin, so it lines up with the traffic lights.

use gpui_kit::{prelude::*, *};

use super::Workspace;
use super::space::{self, L, M, S, TOP_ROW, TRAFFIC_LIGHT_X, TRAFFIC_LIGHTS};
use super::widgets::button;
use crate::keymap::Command;
use crate::theme::Theme;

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

impl Workspace {
    /// The button that shows or hides the long-running sidebar. It sits in
    /// the sidebar while the sidebar is open and in the header otherwise.
    pub(super) fn render_sidebar_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme: &Theme = &self.theme;
        let hover = theme.button_hover;
        let open = if self.compact {
            self.drawer_open
        } else {
            self.settings.sidebar_open
        };
        div()
            .id("toggle-sidebar")
            .size(px(28.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .child(sidebar_icon(if open {
                theme.text_muted
            } else {
                theme.text
            }))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
    }

    /// Whether the sidebar (docked or as a drawer) is on screen.
    pub(super) fn sidebar_visible(&self) -> bool {
        if self.compact {
            self.drawer_open
        } else {
            self.settings.sidebar_open
        }
    }

    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let compact = self.compact;
        let offset = (self.day - self.today).num_days();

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
            .gap(px(S))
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

        // Shown once a newer build has been installed over this one.
        let update = self.update_ready.then(|| {
            let hover = theme.primary.opacity(0.85);
            div()
                .id("restart-to-update")
                .flex_none()
                .px(px(M))
                .py(px(S))
                .rounded(px(6.))
                .bg(theme.primary)
                .text_color(gpui_kit::white())
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(if compact { "Update" } else { "Update ready · Restart" })
                .on_click(cx.listener(|this, _, window, cx| this.restart_to_update(window, cx)))
        });

        // With the sidebar docked, the header starts at the outer margin.
        // Otherwise the traffic lights sit at its left, then the toggle.
        let docked = self.sidebar_docked();
        let left = if docked {
            L
        } else {
            TRAFFIC_LIGHT_X + TRAFFIC_LIGHTS + M
        };
        let top_row = div()
            .h(px(TOP_ROW))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(M))
            .pl(px(left))
            .pr(px(L))
            .when(!self.sidebar_visible(), |d| {
                d.child(self.render_sidebar_toggle(cx))
            })
            .child(title);

        if compact {
            return div()
                .flex()
                .flex_col()
                .gap(px(M))
                .pt(px(L))
                .pb(px(L))
                .child(top_row.children(update).child(nav))
                .child(
                    div()
                        .h(px(TOP_ROW))
                        .px(px(L))
                        .flex()
                        .items_center()
                        .child(self.render_search_field(cx)),
                )
                .into_any_element();
        }

        div()
            .pt(px(L))
            .pb(px(L))
            .child(
                top_row
                    .children(update)
                    .child(self.render_search_field(cx))
                    .child(div().w(px(space::S)))
                    .child(nav),
            )
            .into_any_element()
    }
}
