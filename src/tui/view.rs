//! Drawing the TUI: a date line, the long-running pane, the day's columns
//! stacked vertically, and a status line.

use chrono::Timelike as _;
use gpui_kit::Hsla;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize as _};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Padding, Paragraph};
use unicode_width::{UnicodeWidthChar as _, UnicodeWidthStr as _};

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
    let screen = frame.area().inner(ratatui::layout::Margin::new(1, 0));
    // The status line grows while you type, so long text stays visible.
    let (status_lines, cursor) = status_lines(app, screen.width);
    let status_height = (status_lines.len() as u16).clamp(1, MAX_INPUT_LINES);
    let [header, _, main, status] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(status_height),
    ])
    .areas(screen);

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
    draw_status(frame, status, status_lines, cursor);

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
/// Splits text into lines of at most `width` columns, breaking between
/// words, and inside a word only when it alone is too long.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut line_w = 0;
    for word in text.split_whitespace() {
        let word_w = word.width();
        let gap = usize::from(line_w > 0);
        if line_w + gap + word_w <= width {
            if gap == 1 {
                line.push(' ');
            }
            line.push_str(word);
            line_w += gap + word_w;
            continue;
        }
        if line_w > 0 {
            lines.push(std::mem::take(&mut line));
            line_w = 0;
        }
        // A word longer than the line: hard-break it.
        for ch in word.chars() {
            let ch_w = ch.width().unwrap_or(0);
            if line_w + ch_w > width && line_w > 0 {
                lines.push(std::mem::take(&mut line));
                line_w = 0;
            }
            line.push(ch);
            line_w += ch_w;
        }
    }
    if line_w > 0 || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// Most lines a description gets under its card's title.
const DESCRIPTION_LINES: usize = 2;

/// A card as lines: a colored bar down the left, the title wrapped to the
/// width, and the description's first line (dim, at most two lines) below.
fn card_lines(
    card: &Card,
    tint: Tint,
    selected: bool,
    focused: bool,
    width: u16,
) -> Vec<Line<'static>> {
    const BAR: usize = 2;
    let text_width = (width as usize).saturating_sub(BAR).max(8);
    let bar = Style::new().fg(rgb(tint.accent));
    let bar_text = if selected { "▌ " } else { "▏ " };
    let mut title_style = Style::new();
    if card.column == ColumnKey::Done {
        title_style = title_style
            .fg(Color::DarkGray)
            .add_modifier(Modifier::CROSSED_OUT);
    }

    let mut lines: Vec<Line<'static>> = wrap(&card.title, text_width)
        .into_iter()
        .map(|text| {
            Line::from(vec![
                Span::styled(bar_text, bar),
                Span::styled(text, title_style),
            ])
        })
        .collect();

    if let Some(desc) = card
        .description
        .lines()
        .map(str::trim)
        .find(|d| !d.is_empty())
    {
        let mut desc_lines = wrap(desc, text_width);
        if desc_lines.len() > DESCRIPTION_LINES {
            desc_lines.truncate(DESCRIPTION_LINES);
            let last = desc_lines.last_mut().unwrap();
            while last.width() + 1 > text_width {
                last.pop();
            }
            last.push('…');
        }
        lines.extend(
            desc_lines.into_iter().map(|text| {
                Line::from(vec![Span::styled(bar_text, bar), Span::styled(text, dim())])
            }),
        );
    }

    if selected && focused {
        let style = Style::new()
            .bg(rgb(tint.card_hover))
            .add_modifier(Modifier::BOLD);
        for line in &mut lines {
            *line = std::mem::take(line).style(style);
        }
    }
    lines
}

fn draw_board(frame: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    let focused = app.pane == Pane::Board;
    let now_hour = (app.day == app.today).then(|| chrono::Local::now().hour() as u8);
    let mut lines: Vec<Line> = Vec::new();
    // The selected row's first and last line, to keep all of it in view.
    let mut selected_lines = (0usize, 0usize);

    for column in app.columns() {
        let tint = theme.tint(app.settings.column_color(column));
        let cards = app.cards(column);
        let header_selected = app.board_sel == Some(Slot { column, card: None });
        if !lines.is_empty() {
            lines.push(Line::raw(""));
        }
        if header_selected {
            selected_lines = (lines.len(), lines.len());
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
            let card_lines = card_lines(card, tint, selected, focused, area.width);
            if selected {
                selected_lines = (lines.len(), lines.len() + card_lines.len() - 1);
            }
            lines.extend(card_lines);
        }
    }

    // Keep the selection in view, with a line of context above it.
    let height = area.height as usize;
    let mut scroll = app.scroll as usize;
    let (first, last) = selected_lines;
    if last + 2 > scroll + height {
        scroll = (last + 2).saturating_sub(height);
    }
    if first < scroll + 1 {
        scroll = first.saturating_sub(1);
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
        lines.extend(card_lines(card, tint, selected, focused, inner.width));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

/// Most lines the input grows to; past that it scrolls with the cursor.
const MAX_INPUT_LINES: u16 = 8;

/// Lays styled text out across lines of `width` columns, breaking anywhere
/// (like a text field), and finds where the character at `cursor` lands.
fn flow(parts: &[(&str, Style)], cursor: usize, width: u16) -> (Vec<Line<'static>>, (u16, u16)) {
    let width = width.max(2) as usize;
    let chars: Vec<(char, Style)> = parts
        .iter()
        .flat_map(|(t, style)| t.chars().map(move |c| (c, *style)))
        .collect();
    let mut lines = vec![Line::default()];
    let mut col = 0usize;
    let mut at = (0u16, 0u16);
    for (ix, &(ch, style)) in chars.iter().enumerate() {
        let w = ch.width().unwrap_or(0);
        // At the start of a word, move the whole word down if it does not
        // fit here but would fit on a line of its own.
        let word_start = ch != ' ' && (ix == 0 || chars[ix - 1].0 == ' ');
        if word_start && col > 0 {
            let word: usize = chars[ix..]
                .iter()
                .take_while(|(c, _)| *c != ' ')
                .map(|(c, _)| c.width().unwrap_or(0))
                .sum();
            if col + word > width && word <= width {
                lines.push(Line::default());
                col = 0;
            }
        }
        if col + w > width {
            lines.push(Line::default());
            col = 0;
        }
        if ix == cursor {
            at = (col as u16, lines.len() as u16 - 1);
        }
        lines
            .last_mut()
            .unwrap()
            .spans
            .push(Span::styled(ch.to_string(), style));
        col += w;
    }
    if chars.len() <= cursor {
        // Cursor after the last character; wrap if the line is full.
        if col >= width {
            lines.push(Line::default());
            col = 0;
        }
        at = (col as u16, lines.len() as u16 - 1);
    }
    (lines, at)
}

/// The status line's content, and where the cursor goes if it holds an
/// input (column and row within it).
fn status_lines(app: &App, width: u16) -> (Vec<Line<'static>>, Option<(u16, u16)>) {
    match &app.mode {
        Mode::Input { edit, text } => {
            let label = match edit {
                super::Edit::NewCard { column, .. } => format!("New card in {}: ", column.title()),
                super::Edit::NewLong => "New long-running task: ".into(),
                super::Edit::Title(_) => "Title: ".into(),
                super::Edit::Description(_) => "Description: ".into(),
            };
            let (before, after) = text.split();
            let cursor = label.chars().count() + before.chars().count();
            let (mut lines, at) = flow(
                &[
                    (&label, Style::new().bold()),
                    (before, Style::new()),
                    (after, Style::new()),
                ],
                cursor,
                width,
            );
            // The hint goes on the last line if it fits, otherwise its own.
            const HINT: &str = "   enter save · esc cancel";
            let last = lines.last_mut().unwrap();
            if last.width() + HINT.width() <= width as usize {
                last.spans.push(Span::styled(HINT, dim()));
            }
            (lines, Some(at))
        }
        Mode::ConfirmDelete(id) => {
            let title = app
                .store
                .get(*id)
                .map(|c| c.title.clone())
                .unwrap_or_default();
            let line = Line::from(vec![
                Span::styled(format!("Delete “{title}”? "), Style::new().bold()),
                Span::styled("y / n", dim()),
            ]);
            (vec![line], None)
        }
        _ => {
            let line = match &app.message {
                Some(message) => Line::raw(message.clone()),
                None if width < NARROW => {
                    Line::styled("n new · space done · J/K move · ? keys", dim())
                }
                None => Line::styled(
                    "n new · enter edit · space done · J/K move · > tomorrow · m long-running · / search · ? keys",
                    dim(),
                ),
            };
            (vec![line], None)
        }
    }
}

fn draw_status(
    frame: &mut Frame,
    area: Rect,
    lines: Vec<Line<'static>>,
    cursor: Option<(u16, u16)>,
) {
    // Taller than the space: scroll so the cursor's line is the last shown.
    let scroll = cursor.map_or(0, |(_, row)| (row + 1).saturating_sub(area.height));
    if let Some((col, row)) = cursor {
        frame.set_cursor_position(Position::new(area.x + col, area.y + row - scroll));
    }
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), area);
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

    // One row: past the edge, show the row of text the cursor is on.
    let (before, after) = text.split();
    let (lines, (col, row)) = flow(
        &[(before, Style::new()), (after, Style::new())],
        before.chars().count(),
        input.width,
    );
    let shown = lines.into_iter().nth(row as usize).unwrap_or_default();
    frame.render_widget(Paragraph::new(shown), input);
    frame.set_cursor_position(Position::new(input.x + col, input.y));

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
            // One line per result: the title, then where it lives.
            let mut line = card_lines(card, tint, i == *selected, true, u16::MAX)
                .into_iter()
                .next()
                .unwrap_or_default();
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

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn wraps_between_words_and_breaks_long_ones() {
        assert_eq!(wrap("one two three four", 9), ["one two", "three", "four"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("", 5), [""]);
        assert_eq!(wrap("short", 40), ["short"]);
    }

    #[test]
    fn flow_keeps_the_cursor_on_screen() {
        use ratatui::style::Style;
        let text = "abcdefghij";
        // Width 4: "Ti: " fills the first row, text runs on below.
        let (lines, at) = super::flow(&[("Ti: ", Style::new()), (text, Style::new())], 4 + 10, 4);
        assert_eq!(lines.len(), 4);
        assert_eq!(at, (2, 3));
        let (_, at) = super::flow(&[("abcd", Style::new())], 4, 4);
        assert_eq!(at, (0, 1));
        let (_, at) = super::flow(&[("abcd", Style::new())], 1, 4);
        assert_eq!(at, (1, 0));
    }
}
