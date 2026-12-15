//! Date title and day navigation.

use gpui_kit::{prelude::*, *};

use super::Workspace;
use super::widgets::{button, kbd};
use crate::keymap::Command;

impl Workspace {
    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let offset = (self.day - self.today).num_days();
        let relative = match offset {
            0 => "Today".to_string(),
            1 => "Tomorrow".to_string(),
            -1 => "Yesterday".to_string(),
            n if n > 0 => format!("In {n} days"),
            n => format!("{} days ago", -n),
        };
        let shortcut = |c: Command| {
            self.settings
                .shortcuts
                .get(&c)
                .map(|s| s.display())
                .unwrap_or_default()
        };

        div()
            .flex()
            .flex_row()
            .items_end()
            .gap(px(16.))
            // Leave room for the traffic lights when the sidebar is hidden.
            .pl(px(if self.settings.sidebar_open { 24. } else { 88. }))
            .pr(px(20.))
            .pt(px(34.))
            .pb(px(18.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if offset == 0 {
                                theme.primary
                            } else {
                                theme.text_muted
                            })
                            .child(relative),
                    )
                    .child(
                        div()
                            .text_size(px(30.))
                            .font_weight(FontWeight::BOLD)
                            .child(self.day.format("%A, %B %-d").to_string()),
                    ),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .pb(px(4.))
                    .child(button("prev-day", "‹", &theme).on_click(
                        cx.listener(|this, _, window, cx| this.run(Command::PrevDay, window, cx)),
                    ))
                    .child(
                        button("today", "Today", &theme)
                            .when(offset == 0, |b| b.text_color(theme.text_faint))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run(Command::Today, window, cx)
                            })),
                    )
                    .child(button("next-day", "›", &theme).on_click(
                        cx.listener(|this, _, window, cx| this.run(Command::NextDay, window, cx)),
                    ))
                    .child(div().w(px(8.)))
                    .child(
                        button("settings", "Settings", &theme)
                            .flex()
                            .gap(px(6.))
                            .child(kbd(shortcut(Command::OpenSettings), &theme))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run(Command::OpenSettings, window, cx)
                            })),
                    ),
            )
    }
}
