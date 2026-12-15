//! Settings modal: hours, appearance, colors and shortcuts.

use gpui_kit::{prelude::*, *};

use super::space;

use super::Workspace;
use super::widgets::{button, kbd};
use crate::keymap::Command;
use crate::settings::Appearance;
use crate::store::hour_label;
use crate::theme::Theme;

fn segment(
    id: impl Into<ElementId>,
    label: &'static str,
    active: bool,
    theme: &Theme,
) -> Stateful<Div> {
    button(id, label, theme).when(active, |b| b.bg(theme.primary).text_color(white()))
}

fn row(label: &'static str, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(space::M))
        .min_h(px(30.))
        .child(div().w(px(150.)).text_color(theme.text_muted).child(label))
}

fn section(title: &'static str, theme: &Theme) -> Div {
    div()
        .mt(px(space::M))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_faint)
        .child(title)
}

impl Workspace {
    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let s = &self.settings;

        let hour_stepper = |id: &'static str, value: u8, is_start: bool, cx: &mut Context<Self>| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(space::M))
                .child(button((id, 0usize), "−", &theme).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.step_hour(is_start, -1);
                        cx.notify();
                    },
                )))
                .child(
                    div()
                        .w(px(44.))
                        .text_center()
                        .child(hour_label((value % 24) as u8)),
                )
                .child(button((id, 1usize), "+", &theme).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.step_hour(is_start, 1);
                        cx.notify();
                    },
                )))
        };

        div()
            .id("settings-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .bg(theme.overlay)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.settings_open = false;
                    this.recording = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("settings")
                    .w(px(560.))
                    .max_w(relative(0.94))
                    .max_h(relative(0.85))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(space::M))
                    .p(px(space::L))
                    .rounded(px(14.))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_2xl()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child("Settings"),
                    )
                    .child(section("DAY", &theme))
                    .child(row("First hour", &theme).child(hour_stepper(
                        "start",
                        s.start_hour,
                        true,
                        cx,
                    )))
                    .child(
                        row("Last hour ends", &theme)
                            .child(hour_stepper("end", s.end_hour, false, cx)),
                    )
                    .child(section("APPEARANCE", &theme))
                    .child(
                        row("Theme", &theme).children(Appearance::ALL.into_iter().map(|a| {
                            segment(
                                SharedString::from(format!("appearance-{}", a.name())),
                                a.label(),
                                s.appearance == a,
                                &theme,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.settings.appearance = a;
                                    this.save_settings();
                                    this.apply_theme(window, cx);
                                },
                            ))
                        })),
                    )
                    .child(
                        row("Colors", &theme)
                            .child(segment("pastel", "Pastel", !s.bold, &theme).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.settings.bold = false;
                                    this.save_settings();
                                    this.apply_theme(window, cx);
                                }),
                            ))
                            .child(
                                segment("bold", "Bold", s.bold, &theme).on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.settings.bold = true;
                                        this.save_settings();
                                        this.apply_theme(window, cx);
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.text_faint)
                            .child("Column colors: click the dot in a column header."),
                    )
                    .child(section("SHORTCUTS", &theme))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.text_faint)
                            .child("Click a shortcut, then press the new keys. Esc cancels."),
                    )
                    .children(Command::ALL.into_iter().map(|command| {
                        let recording = self.recording == Some(command);
                        let label = match (recording, s.shortcuts.get(&command)) {
                            (true, _) => "Press keys…".to_string(),
                            (false, Some(sc)) => sc.display(),
                            (false, None) => "—".to_string(),
                        };
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .min_h(px(28.))
                            .child(div().flex_1().child(command.label()))
                            .child(
                                div()
                                    .id(SharedString::from(format!("shortcut-{}", command.name())))
                                    .cursor_pointer()
                                    .child(kbd(label, &theme).when(recording, |k| {
                                        k.border_color(theme.primary).text_color(theme.primary)
                                    }))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.recording = Some(command);
                                        this.focus.focus(window, cx);
                                        cx.notify();
                                    })),
                            )
                    }))
                    .child(
                        div()
                            .mt(px(space::M))
                            .flex()
                            .flex_row()
                            .child(div().flex_1())
                            .child(
                                button("reset-shortcuts", "Reset shortcuts", &theme).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.settings.shortcuts = Command::ALL
                                            .iter()
                                            .map(|c| (*c, c.default_shortcut()))
                                            .collect();
                                        this.recording = None;
                                        this.save_settings();
                                        cx.notify();
                                    }),
                                ),
                            ),
                    ),
            )
    }

    fn step_hour(&mut self, is_start: bool, delta: i8) {
        let s = &mut self.settings;
        if is_start {
            let v = (s.start_hour as i8 + delta).clamp(0, 23) as u8;
            if v < s.end_hour {
                s.start_hour = v;
            }
        } else {
            let v = (s.end_hour as i8 + delta).clamp(1, 24) as u8;
            if v > s.start_hour {
                s.end_hour = v;
            }
        }
        self.save_settings();
    }
}
