//! Drawing the TUI: a date line, the long-running pane, the day's columns
//! stacked vertically, and a status line.

use chrono::Timelike as _;
use gpui_kit::Hsla;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize as _};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Padding, Paragraph};

use super::{App, Mode, Pane, Slot};
use crate::store::{Card, ColumnKey};
use crate::theme::{Theme, Tint};

const SIDEBAR_WIDTH: u16 = 32;
/// Below this width the sidebar takes the whole screen while focused.
const NARROW: u16 = 70;

fn rgb(c: Hsla) -> Color {
    let (h, s, l) = (c.h * 6., c.s, c.l);
    let chroma = (1. - (2. * l - 1.).abs()) * s;
    let x = chroma * (1. - (h % 2. - 1.).abs());
    let (r, g, b) = match h as u32 {
        0 => (chroma, x, 0.),
        1 => (x, chroma, 0.),
        2 => (0., chroma, x),
        3 => (0., x, chroma),
        4 => (x, 0., chroma),
        _ => (chroma, 0., x),
    };
    let m = l - chroma / 2.;
    let to = |v: f32| ((v + m).clamp(0., 1.) * 255.).round() as u8;
    Color::Rgb(to(r), to(g), to(b))
}

fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    // Terminals are dark far more often than not; the app's dark palette
    // reads well on both.
    let theme = Theme::new(true, app.settings.bold);
    let [header, _, main, status] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(frame.area().inner(ratatui::layout::Margin::new(1, 0)));

    draw_header(frame, app, header);

    let narrow = main.width < NARROW;
    let show_sidebar = app.sidebar_open && (!narrow || app.pane == Pane::Sidebar);
    let show_board = !(narrow && app.pane == Pane::Sidebar);
    let (side, board) = match (show_sidebar, show_board) {
        (true, true) => {
            let [a, _, b] = Layout::horizontal([
                Constraint::Length(SIDEBAR_WIDTH),
                Constraint::Length(1),
                Constraint::Fill(1),
            ])
            .areas(main);
            (Some(a), Some(b))
        }
        (true, false) => (Some(main), None),
        _ => (None, Some(main)),
    };
    if let Some(area) = side {
        draw_sidebar(frame, app, &theme, area, show_board);
    }
    if let Some(area) = board {
        draw_board(frame, app, &theme, area);
    }
    draw_status(frame, app, status);

    match &app.mode {
        Mode::Search { .. } => draw_search(frame, app, &theme),
        Mode::Help => draw_help(frame),
        _ => {}
    }
}

fn draw_header(frame: &mut Frame, app: &App, area: Rect) {
    let offset = (app.day - app.today).num_days();
    let relative = match offset {
        0 => "today".to_string(),
        1 => "tomorrow".into(),
        -1 => "yesterday".into(),
        n if n > 0 => format!("in {n} days"),
        n => format!("{} days ago", -n),
    };
    let narrow = area.width < NARROW;
    let left = Line::from(vec![
        Span::raw(
            app.day
                .format(if narrow { "%a, %b %-d" } else { "%A, %B %-d" })
                .to_string(),
        )
        .bold(),
        Span::styled(format!("  {relative}"), dim()),
    ]);
    frame.render_widget(Paragraph::new(left), area);
    let hint = if narrow {
        "? help"
    } else {
        "h ‹  t today  › l    ? help"
    };
    let right = Line::from(Span::styled(hint, dim())).right_aligned();
    frame.render_widget(Paragraph::new(right), area);
}

/// One card as a line: a colored bar, the title, and the description's
/// first line if there is room.
fn card_line(card: &Card, tint: Tint, selected: bool, focused: bool, width: u16) -> Line<'static> {
    let done = card.column == ColumnKey::Done;
    let mut title = Style::new();
    if done {
        title = title
            .fg(Color::DarkGray)
            .add_modifier(Modifier::CROSSED_OUT);
    }
    let mut spans = vec![
        Span::styled(
            if selected { "▌ " } else { "▏ " },
            Style::new().fg(rgb(tint.accent)),
        ),
        Span::styled(card.title.clone(), title),
    ];
    let used = 2 + card.title.chars().count();
    if let Some(desc) = card.description.lines().next().filter(|d| !d.is_empty()) {
        if used + 4 < width as usize {
            spans.push(Span::styled(format!("  {desc}"), dim()));
        }
    }
    let mut line = Line::from(spans);
    if selected && focused {
        line = line.style(
            Style::new()
                .bg(rgb(tint.card_hover))
                .add_modifier(Modifier::BOLD),
        );
    }
    line
}

fn draw_board(frame: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    let focused = app.pane == Pane::Board;
    let now_hour = (app.day == app.today).then(|| chrono::Local::now().hour() as u8);
    let mut lines: Vec<Line> = Vec::new();
    let mut selected_line = 0usize;

    for column in app.columns() {
        let tint = theme.tint(app.settings.column_color(column));
        let cards = app.cards(column);
        let header_selected = app.board_sel == Some(Slot { column, card: None });
        if !lines.is_empty() {
            lines.push(Line::raw(""));
        }
        if header_selected {
            selected_line = lines.len();
        }
        let mut header = vec![Span::styled(
            format!(" {} ", column.title()),
            Style::new()
                .bg(rgb(tint.pill_bg))
                .fg(rgb(tint.pill_text))
                .bold(),
        )];
        if !cards.is_empty() {
            header.push(Span::styled(format!(" {}", cards.len()), dim()));
        }
        if matches!(column, ColumnKey::Hour(h) if Some(h) == now_hour) {
            header.push(Span::styled(" ● now", Style::new().fg(rgb(tint.accent))));
        }
        if header_selected && focused {
            header.push(Span::styled("   n to add", dim()));
        }
        lines.push(Line::from(header));
        for card in &cards {
            let selected = app.board_sel
                == Some(Slot {
                    column,
                    card: Some(card.id),
                });
            if selected {
                selected_line = lines.len();
            }
            lines.push(card_line(card, tint, selected, focused, area.width));
        }
    }

    // Keep the selection in view, with a line of context above it.
    let height = area.height as usize;
    let mut scroll = app.scroll as usize;
    if selected_line < scroll + 1 {
        scroll = selected_line.saturating_sub(1);
    } else if selected_line + 2 > scroll + height {
        scroll = (selected_line + 2).saturating_sub(height);
    }
    app.scroll = scroll as u16;
    frame.render_widget(Paragraph::new(lines).scroll((app.scroll, 0)), area);
}

fn draw_sidebar(frame: &mut Frame, app: &App, theme: &Theme, area: Rect, beside_board: bool) {
    let focused = app.pane == Pane::Sidebar;
    let tint = theme.tint(app.settings.column_color(ColumnKey::Sidebar));
    let block = Block::new()
        .borders(if beside_board {
            Borders::RIGHT
        } else {
            Borders::NONE
        })
        .border_style(dim())
        .padding(Padding::right(1));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines = vec![Line::styled(
        "LONG-RUNNING",
        Style::new()
            .fg(if focused {
                Color::Gray
            } else {
                Color::DarkGray
            })
            .bold(),
    )];
    let cards = app.store.sidebar();
    if cards.is_empty() {
        lines.push(Line::styled("N to add one", dim()));
    }
    for card in cards {
        let selected = app.sidebar_sel == Some(card.id);
        lines.push(card_line(card, tint, selected, focused, inner.width));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    let line = match &app.mode {
        Mode::Input { edit, text } => {
            let label = match edit {
                super::Edit::NewCard { column, .. } => format!("New card in {}: ", column.title()),
                super::Edit::NewLong => "New long-running task: ".into(),
                super::Edit::Title(_) => "Title: ".into(),
                super::Edit::Description(_) => "Description: ".into(),
            };
            let (before, after) = text.split();
            let x = area.x + (label.chars().count() + before.chars().count()) as u16;
            frame.set_cursor_position(Position::new(x.min(area.right().saturating_sub(1)), area.y));
            Line::from(vec![
                Span::styled(label, Style::new().bold()),
                Span::raw(before.to_string()),
                Span::raw(after.to_string()),
                Span::styled("   enter save · esc cancel", dim()),
            ])
        }
        Mode::ConfirmDelete(id) => {
            let title = app
                .store
                .get(*id)
                .map(|c| c.title.clone())
                .unwrap_or_default();
            Line::from(vec![
                Span::styled(format!("Delete “{title}”? "), Style::new().bold()),
                Span::styled("y / n", dim()),
            ])
        }
        _ => match &app.message {
            Some(message) => Line::raw(message.clone()),
            None if area.width < NARROW => {
                Line::styled("n new · space done · J/K move · ? keys", dim())
            }
            None => Line::styled(
                "n new · enter edit · space done · J/K move · > tomorrow · m long-running · / search · ? keys",
                dim(),
            ),
        },
    };
    frame.render_widget(Paragraph::new(line), area);
}

fn popup(frame: &mut Frame, width: u16, height: u16, title: &str) -> Rect {
    let area = frame.area();
    let w = width.min(area.width.saturating_sub(2));
    let h = height.min(area.height.saturating_sub(2));
    let rect = Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 3,
        w,
        h,
    );
    frame.render_widget(Clear, rect);
    let block = Block::bordered()
        .title(format!(" {title} "))
        .border_style(dim())
        .padding(Padding::horizontal(1));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    inner
}

fn draw_search(frame: &mut Frame, app: &App, theme: &Theme) {
    let Mode::Search {
        text,
        results,
        selected,
    } = &app.mode
    else {
        return;
    };
    let inner = popup(frame, 72, 20, "Search");
    let [input, _, list] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(inner);

    let (before, after) = text.split();
    frame.render_widget(Paragraph::new(format!("{before}{after}")), input);
    frame.set_cursor_position(Position::new(
        input.x + before.chars().count() as u16,
        input.y,
    ));

    let height = list.height as usize;
    let start = selected.saturating_sub(height.saturating_sub(1));
    let lines: Vec<Line> = results
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(i, card)| {
            let tint = theme.tint(app.settings.column_color(card.column));
            let place = match card.day {
                Some(day) => format!("{} · {}", day.format("%a %b %-d"), card.column.title()),
                None => "Long-running".into(),
            };
            let mut line = card_line(card, tint, i == *selected, true, 0);
            line.spans.push(Span::styled(format!("   {place}"), dim()));
            line
        })
        .collect();
    let body = if lines.is_empty() && !text.value().trim().is_empty() {
        vec![Line::styled("No matches", dim())]
    } else if lines.is_empty() {
        vec![Line::styled(
            "Search every card, done ones included. enter opens it.",
            dim(),
        )]
    } else {
        lines
    };
    frame.render_widget(Paragraph::new(body), list);
}

fn draw_help(frame: &mut Frame) {
    const KEYS: &[(&str, &str)] = &[
        ("j k  ↓ ↑", "select"),
        ("J K  ⇧↓ ⇧↑", "move card to the next / previous column"),
        ("⌥j ⌥k", "reorder within the column"),
        ("h l  ← →  [ ]", "previous / next day"),
        ("t", "today"),
        ("n", "new card in the selected column"),
        ("N", "new long-running task"),
        ("enter  e", "edit title"),
        ("d", "edit description"),
        ("space  x", "mark done / reopen"),
        (">", "send to tomorrow's To-Do"),
        ("m", "to long-running / back to To-Do"),
        ("D  ⌫", "delete"),
        ("u  U", "undo / redo"),
        ("tab", "switch between board and long-running"),
        ("s  \\", "show / hide long-running"),
        ("/", "search"),
        ("q", "quit"),
    ];
    let inner = popup(frame, 64, KEYS.len() as u16 + 4, "Keys");
    let mut lines: Vec<Line> = KEYS
        .iter()
        .map(|(k, v)| {
            Line::from(vec![
                Span::styled(format!("{k:<16}"), Style::new().bold()),
                Span::raw(*v),
            ])
        })
        .collect();
    lines.push(Line::raw(""));
    lines.push(Line::styled("Any key closes this.", dim()));
    frame.render_widget(Paragraph::new(lines), inner);
}
