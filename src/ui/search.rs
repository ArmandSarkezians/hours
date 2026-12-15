//! Header search over every card: today, upcoming, past, done and
//! long-running. Queries SQLite on each keystroke; results open the card.

use chrono::NaiveDate;
use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::{prelude::*, *};

use super::space;

use super::Workspace;
use super::card_editor::EditTarget;
use super::widgets::pill;
use crate::store::{Card, CardId, ColumnKey};

const RESULT_LIMIT: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bucket {
    Today,
    Upcoming,
    LongRunning,
    Done,
    Past,
}

impl Bucket {
    pub const ALL: [Bucket; 5] = [
        Self::Today,
        Self::Upcoming,
        Self::LongRunning,
        Self::Done,
        Self::Past,
    ];

    pub fn of(card: &Card, today: NaiveDate) -> Self {
        match (card.column, card.day) {
            (ColumnKey::Sidebar, _) | (_, None) => Self::LongRunning,
            (ColumnKey::Done, _) => Self::Done,
            (_, Some(day)) if day < today => Self::Past,
            (_, Some(day)) if day == today => Self::Today,
            _ => Self::Upcoming,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Upcoming => "Upcoming",
            Self::LongRunning => "Long-running",
            Self::Done => "Done",
            Self::Past => "Past",
        }
    }
}

pub struct Search {
    pub input: Entity<InputState>,
    /// Every match, sorted by bucket then date.
    results: Vec<(Bucket, Card)>,
    /// `None` shows all buckets.
    filter: Option<Bucket>,
    highlighted: usize,
    pub open: bool,
    _subscription: Subscription,
}

impl Search {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search all tasks"));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => this.refresh_search(cx),
                InputEvent::PressEnter { .. } => this.open_highlighted(window, cx),
                InputEvent::Focus => {
                    this.search.open = !this.search.results.is_empty();
                    cx.notify();
                }
                InputEvent::Blur => {}
            },
        );
        Self {
            input,
            results: Vec::new(),
            filter: None,
            highlighted: 0,
            open: false,
            _subscription: subscription,
        }
    }

    fn visible(&self) -> Vec<&(Bucket, Card)> {
        self.results
            .iter()
            .filter(|(b, _)| self.filter.is_none_or(|f| f == *b))
            .collect()
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.input.read(cx).focus_handle(cx).is_focused(window)
    }
}

impl Workspace {
    pub(super) fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .input
            .update(cx, |state, cx| state.focus(window, cx));
        self.search.open = !self.search.results.is_empty();
        cx.notify();
    }

    pub(super) fn refresh_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search.input.read(cx).value().to_string();
        let today = self.today;
        let mut results: Vec<(Bucket, Card)> = self
            .store
            .search(&query, RESULT_LIMIT)
            .into_iter()
            .map(|c| (Bucket::of(&c, today), c))
            .collect();
        // Upcoming soonest first; history most recent first.
        results.sort_by(|(ba, a), (bb, b)| {
            ba.cmp(bb).then_with(|| match ba {
                Bucket::Upcoming => a.day.cmp(&b.day),
                Bucket::Done | Bucket::Past => {
                    b.day.cmp(&a.day).then(b.completed_at.cmp(&a.completed_at))
                }
                _ => a.position.total_cmp(&b.position),
            })
        });
        self.search.results = results;
        self.search.highlighted = 0;
        self.search.open = !query.trim().is_empty();
        cx.notify();
    }

    fn move_highlight(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.search.visible().len();
        if len == 0 {
            return;
        }
        let ix = self.search.highlighted as isize + delta;
        self.search.highlighted = ix.clamp(0, len as isize - 1) as usize;
        cx.notify();
    }

    fn open_highlighted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self
            .search
            .visible()
            .get(self.search.highlighted)
            .map(|(_, c)| c.id);
        if let Some(id) = id {
            self.open_search_result(id, window, cx);
        }
    }

    /// Escape: clear the query, or leave the field when it is already empty.
    fn dismiss_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let empty = self.search.input.read(cx).value().is_empty();
        if empty || !self.search.open {
            self.search.open = false;
            self.focus.focus(window, cx);
        } else {
            self.search
                .input
                .update(cx, |s, cx| s.set_value("", window, cx));
            self.search.results.clear();
            self.search.open = false;
        }
        cx.notify();
    }

    /// Jumps to the card's day, scrolls to its column and opens it.
    fn open_search_result(&mut self, id: CardId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self
            .search
            .results
            .iter()
            .map(|(_, c)| c)
            .find(|c| c.id == id)
            .cloned()
        else {
            return;
        };
        self.search.open = false;
        if let Some(day) = card.day {
            self.go_to_day(day, cx);
            self.selected = Some(id);
            self.selected_column = card.column;
            self.scroll_to_column(card.column);
        }
        self.open_editor(EditTarget::Existing(id), window, cx);
    }

    pub(super) fn render_search_field(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        div()
            .id("search-field")
            .when(self.compact, |d| d.flex_1())
            .when(!self.compact, |d| d.w(px(260.)))
            .rounded(px(8.))
            .bg(theme.button_bg)
            .border_1()
            .border_color(theme.border)
            // The input binds these keys itself; take them first while
            // results are showing.
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                if this.search.open {
                    this.move_highlight(1, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if this.search.open {
                    this.move_highlight(-1, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                this.dismiss_search(window, cx);
                cx.stop_propagation();
            }))
            .child(
                Input::new(&self.search.input)
                    .appearance(false)
                    .small()
                    .cleanable(true),
            )
    }

    pub(super) fn render_search_results(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme;
        let visible = self.search.visible();
        let counts: Vec<(Bucket, usize)> = Bucket::ALL
            .into_iter()
            .map(|b| {
                (
                    b,
                    self.search.results.iter().filter(|(x, _)| *x == b).count(),
                )
            })
            .filter(|(_, n)| *n > 0)
            .collect();
        let total = self.search.results.len();
        let filter = self.search.filter;

        let chip = |id: SharedString, label: String, active: bool| {
            div()
                .id(id)
                .px(px(space::M))
                .py(px(space::S))
                .rounded_full()
                .text_size(px(12.))
                .cursor_pointer()
                .when(active, |d| d.bg(theme.primary).text_color(white()))
                .when(!active, |d| {
                    d.bg(theme.button_bg).text_color(theme.text_muted)
                })
                .child(label)
        };

        let mut rows: Vec<AnyElement> = Vec::new();
        let mut last_bucket = None;
        for (ix, (bucket, card)) in visible.iter().enumerate().take(80) {
            if last_bucket != Some(*bucket) && filter.is_none() {
                rows.push(
                    div()
                        .px(px(space::M))
                        .pt(px(space::M))
                        .pb(px(space::S))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_faint)
                        .child(bucket.label().to_uppercase())
                        .into_any_element(),
                );
                last_bucket = Some(*bucket);
            }
            rows.push(
                self.render_search_row(ix, *bucket, card, cx)
                    .into_any_element(),
            );
        }

        div()
            .id("search-results")
            .absolute()
            .occlude()
            // Just under the search field: one top row in wide windows,
            // two (date, then search) in compact ones.
            .top(px(if self.compact {
                space::L + 2. * space::TOP_ROW + space::M + space::S
            } else {
                space::L + space::TOP_ROW + space::S
            }))
            .right(px(space::L))
            .when(self.compact, |d| d.left(px(space::L)))
            .when(!self.compact, |d| d.w(px(480.)))
            .max_h(relative(0.7))
            .flex()
            .flex_col()
            .rounded(px(12.))
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .shadow_2xl()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.search.open = false;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(space::M))
                    .p(px(space::M))
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        chip(
                            "filter-all".into(),
                            format!("All {total}"),
                            filter.is_none(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.search.filter = None;
                            this.search.highlighted = 0;
                            cx.notify();
                        })),
                    )
                    .children(counts.into_iter().map(|(bucket, n)| {
                        chip(
                            SharedString::from(format!("filter-{}", bucket.label())),
                            format!("{} {n}", bucket.label()),
                            filter == Some(bucket),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.search.filter = Some(bucket);
                            this.search.highlighted = 0;
                            cx.notify();
                        }))
                    })),
            )
            .child(
                div()
                    .id("search-rows")
                    .flex_shrink(1.)
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(px(space::M))
                    .children(rows)
                    .when(visible.is_empty(), |d| {
                        d.child(
                            div()
                                .p(px(space::L))
                                .text_size(px(13.))
                                .text_color(theme.text_faint)
                                .child("No matching tasks"),
                        )
                    }),
            )
    }

    fn render_search_row(
        &self,
        ix: usize,
        bucket: Bucket,
        card: &Card,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme;
        let id = card.id;
        let highlighted = ix == self.search.highlighted;
        let tint = theme.tint(self.settings.column_color(card.column));
        let when = match card.day {
            Some(day) if day == self.today => "Today".to_string(),
            Some(day) if Some(day) == self.today.succ_opt() => "Tomorrow".to_string(),
            Some(day) => day.format("%a, %b %-d %Y").to_string(),
            None => String::new(),
        };
        let description = card.description.lines().next().unwrap_or("").to_string();

        div()
            .id(("search-row", id as u64))
            .mx(px(space::M))
            .px(px(space::M))
            .py(px(space::M))
            .rounded(px(8.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(space::M))
            .cursor_pointer()
            .when(highlighted, |d| d.bg(theme.button_hover))
            .hover(move |s| s.bg(theme.button_hover))
            .on_click(
                cx.listener(move |this, _, window, cx| this.open_search_result(id, window, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(14.))
                            .truncate()
                            .when(bucket == Bucket::Done, |d| {
                                d.line_through().text_color(theme.text_muted)
                            })
                            .child(card.title.clone()),
                    )
                    .when(!description.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.text_faint)
                                .truncate()
                                .child(description),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(space::S))
                    .child(pill(card.column.title(), tint).text_size(px(11.)))
                    .when(!when.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme.text_faint)
                                .child(when),
                        )
                    }),
            )
    }
}
