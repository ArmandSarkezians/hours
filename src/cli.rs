//! `hours` on the command line: add, list and move cards from a terminal.
//!
//! Made for scripts and coding agents. It writes to the same SQLite file as
//! the app, and a running app picks the change up within a second.
//! Output is plain text, or JSON with `--json`.

use anyhow::{Context as _, Result, bail};
use chrono::{Datelike as _, Duration, NaiveDate, Weekday};

use crate::store::Store;
use crate::store::model::{Card, CardId, ColumnKey, hour_label};

pub const HELP: &str = "\
hours: an hour-by-hour daily planner

USAGE
  hours open                    Open the app
  hours tui                     The planner in this terminal (? for keys)
  hours add TITLE [options]     Add a card (to today's To-Do by default)
      -d, --desc TEXT             Description
      --day DAY                   today, tomorrow, yesterday, +N, -N, mon..sun, or YYYY-MM-DD
      --at SLOT                   An hour (9, 14, 2pm, 9am), todo or done
      --long                      Add to the long-running sidebar instead
  hours list [--day DAY] [--long] [--json]
                                Cards for a day (today by default), or the sidebar
  hours search QUERY [--json]   Search every card, done ones included
  hours show ID [--json]        One card
  hours done ID                 Mark done
  hours move ID [--day DAY] [--at SLOT | --long]
                                Move a card (another hour, day, or the sidebar)
  hours edit ID [--title TEXT] [-d TEXT]
  hours rm ID                   Delete a card
  hours help

Cards print as `#ID`; use that id with done, move, edit and rm.
Set HOURS_DB to use another database file.";

pub fn run(args: Vec<String>, store: &mut Store, today: NaiveDate) -> Result<()> {
    let mut args = Args::new(args);
    let command = args.positional().unwrap_or_else(|| "help".into());
    match command.as_str() {
        "help" | "-h" | "--help" => {
            println!("{HELP}");
            Ok(())
        }
        "add" => add(args, store, today),
        "list" | "ls" => list(args, store, today),
        "search" | "find" => search(args, store),
        "show" => show(args, store),
        "done" => done(args, store),
        "move" | "mv" => move_card(args, store, today),
        "edit" => edit(args, store),
        "rm" | "delete" => remove(args, store),
        other => bail!("unknown command `{other}`; run `hours help`"),
    }
}

fn add(mut args: Args, store: &mut Store, today: NaiveDate) -> Result<()> {
    let desc = args.option(&["-d", "--desc"])?.unwrap_or_default();
    let day = args
        .option(&["--day"])?
        .map(|d| parse_day(&d, today))
        .transpose()?;
    let at = args
        .option(&["--at", "--hour"])?
        .map(|s| parse_slot(&s))
        .transpose()?;
    let long = args.flag("--long");
    let json = args.flag("--json");
    let title = args
        .rest_joined()
        .context("add needs a title: hours add \"Call the bank\"")?;

    let column = if long {
        ColumnKey::Sidebar
    } else {
        at.unwrap_or(ColumnKey::Todo)
    };
    let id = store.create(title, desc, Some(day.unwrap_or(today)), column);
    if id == 0 {
        bail!("could not save the card");
    }
    print_one(store, id, json, "added")
}

fn list(mut args: Args, store: &mut Store, today: NaiveDate) -> Result<()> {
    let day = args
        .option(&["--day"])?
        .map(|d| parse_day(&d, today))
        .transpose()?;
    let long = args.flag("--long");
    let json = args.flag("--json");
    args.finish()?;

    let cards: Vec<Card> = if long {
        store.sidebar().to_vec()
    } else {
        let day = day.unwrap_or(today);
        let mut cards = store.db().cards_for_day(day)?;
        cards.sort_by_key(|c| (column_order(c.column), (c.position * 1e6) as i64));
        cards
    };
    if json {
        println!(
            "[{}]",
            cards.iter().map(card_json).collect::<Vec<_>>().join(",")
        );
        return Ok(());
    }
    if cards.is_empty() {
        println!("(nothing)");
    }
    let mut last = None;
    for card in &cards {
        if !long && last != Some(card.column) {
            println!("{}", card.column.title());
            last = Some(card.column);
        }
        println!("  {}", card_line(card, false));
    }
    Ok(())
}

fn search(mut args: Args, store: &mut Store) -> Result<()> {
    let json = args.flag("--json");
    let query = args.rest_joined().context("search needs a query")?;
    let cards = store.db().search(&query, 200)?;
    if json {
        println!(
            "[{}]",
            cards.iter().map(card_json).collect::<Vec<_>>().join(",")
        );
    } else if cards.is_empty() {
        println!("(no matches)");
    } else {
        for card in &cards {
            println!("{}", card_line(card, true));
        }
    }
    Ok(())
}

fn show(mut args: Args, store: &mut Store) -> Result<()> {
    let json = args.flag("--json");
    let id = args.id()?;
    args.finish()?;
    load(store, id)?;
    print_one(store, id, json, "")
}

fn done(mut args: Args, store: &mut Store) -> Result<()> {
    let id = args.id()?;
    args.finish()?;
    let card = load(store, id)?;
    store.move_card(id, card.day, ColumnKey::Done, None);
    print_one(store, id, false, "done")
}

fn move_card(mut args: Args, store: &mut Store, today: NaiveDate) -> Result<()> {
    let day = args
        .option(&["--day"])?
        .map(|d| parse_day(&d, today))
        .transpose()?;
    let at = args
        .option(&["--at", "--hour"])?
        .map(|s| parse_slot(&s))
        .transpose()?;
    let long = args.flag("--long");
    let id = args.id()?;
    args.finish()?;
    let card = load(store, id)?;

    let column = if long {
        ColumnKey::Sidebar
    } else if let Some(at) = at {
        at
    } else if card.column == ColumnKey::Sidebar {
        ColumnKey::Todo
    } else if day.is_some() {
        // Moving to another day without a slot lands in that day's To-Do,
        // like the app's next-day drop.
        ColumnKey::Todo
    } else {
        bail!("move needs --day, --at or --long");
    };
    let day = day.or(card.day).unwrap_or(today);
    store.move_card(id, Some(day), column, None);
    print_one(store, id, false, "moved")
}

fn edit(mut args: Args, store: &mut Store) -> Result<()> {
    let title = args.option(&["--title", "-t"])?;
    let desc = args.option(&["-d", "--desc"])?;
    let id = args.id()?;
    args.finish()?;
    if title.is_none() && desc.is_none() {
        bail!("edit needs --title or --desc");
    }
    let card = load(store, id)?;
    store.update_text(
        id,
        title.unwrap_or(card.title),
        desc.unwrap_or(card.description),
    );
    print_one(store, id, false, "edited")
}

fn remove(mut args: Args, store: &mut Store) -> Result<()> {
    let id = args.id()?;
    args.finish()?;
    let card = load(store, id)?;
    store.delete(id);
    println!("deleted {}", card_line(&card, true));
    Ok(())
}

// ---- helpers ---------------------------------------------------------------

/// Reads a card from disk and makes sure the store has its day loaded, so
/// store mutations can find it.
fn load(store: &mut Store, id: CardId) -> Result<Card> {
    let card = store
        .db()
        .card(id)?
        .with_context(|| format!("no card #{id}"))?;
    if let Some(day) = card.day {
        store.ensure_day(day);
    }
    Ok(card)
}

fn print_one(store: &Store, id: CardId, json: bool, verb: &str) -> Result<()> {
    let card = store
        .db()
        .card(id)?
        .with_context(|| format!("no card #{id}"))?;
    if json {
        println!("{}", card_json(&card));
    } else if verb.is_empty() {
        println!("{}", card_line(&card, true));
        if !card.description.is_empty() {
            println!("\n{}", card.description);
        }
    } else {
        println!("{verb} {}", card_line(&card, true));
    }
    Ok(())
}

fn column_order(column: ColumnKey) -> u16 {
    match column {
        ColumnKey::Todo => 0,
        ColumnKey::Hour(h) => 1 + h as u16,
        ColumnKey::Done => 100,
        ColumnKey::Sidebar => 200,
    }
}

fn card_line(card: &Card, with_place: bool) -> String {
    let mut line = format!("#{:<4} {}", card.id, card.title);
    if with_place {
        let place = match card.day {
            Some(day) => format!("{} · {}", day.format("%a %b %-d"), card.column.title()),
            None => card.column.title(),
        };
        line.push_str(&format!("  [{place}]"));
    }
    line
}

fn card_json(card: &Card) -> String {
    let slot = match card.column {
        ColumnKey::Hour(h) => format!("\"{}\"", hour_label(h)),
        _ => "null".into(),
    };
    format!(
        "{{\"id\":{},\"title\":{},\"description\":{},\"day\":{},\"column\":{},\"hour\":{},\"done\":{}}}",
        card.id,
        json_str(&card.title),
        json_str(&card.description),
        card.day
            .map(|d| json_str(&d.to_string()))
            .unwrap_or("null".into()),
        json_str(&card.column.as_db()),
        slot,
        card.column == ColumnKey::Done,
    )
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn parse_day(s: &str, today: NaiveDate) -> Result<NaiveDate> {
    let lower = s.trim().to_lowercase();
    let day = match lower.as_str() {
        "today" => today,
        "tomorrow" | "tmr" => today + Duration::days(1),
        "yesterday" => today - Duration::days(1),
        _ if lower.starts_with('+') || lower.starts_with('-') => {
            let n: i64 = lower.parse().with_context(|| format!("bad day `{s}`"))?;
            today + Duration::days(n)
        }
        _ => {
            if let Some(weekday) = parse_weekday(&lower) {
                // The next such day, today excluded.
                let ahead = (weekday.num_days_from_monday() as i64
                    - today.weekday().num_days_from_monday() as i64)
                    .rem_euclid(7);
                today + Duration::days(if ahead == 0 { 7 } else { ahead })
            } else {
                NaiveDate::parse_from_str(&lower, "%Y-%m-%d").with_context(|| {
                    format!("bad day `{s}`: use today, tomorrow, +N, a weekday, or YYYY-MM-DD")
                })?
            }
        }
    };
    Ok(day)
}

fn parse_weekday(s: &str) -> Option<Weekday> {
    Some(match s.get(..3)? {
        "mon" => Weekday::Mon,
        "tue" => Weekday::Tue,
        "wed" => Weekday::Wed,
        "thu" => Weekday::Thu,
        "fri" => Weekday::Fri,
        "sat" => Weekday::Sat,
        "sun" => Weekday::Sun,
        _ => return None,
    })
}

/// `9`, `14`, `9am`, `2pm`, `todo`, `done`.
pub fn parse_slot(s: &str) -> Result<ColumnKey> {
    let lower = s.trim().to_lowercase();
    match lower.as_str() {
        "todo" | "to-do" => return Ok(ColumnKey::Todo),
        "done" => return Ok(ColumnKey::Done),
        _ => {}
    }
    let (digits, pm) = if let Some(n) = lower.strip_suffix("pm") {
        (n, Some(true))
    } else if let Some(n) = lower.strip_suffix("am") {
        (n, Some(false))
    } else {
        (lower.as_str(), None)
    };
    let h: u8 = digits
        .trim()
        .parse()
        .ok()
        .filter(|h| *h < 24)
        .with_context(|| format!("bad slot `{s}`: use an hour like 9, 14 or 2pm, or todo/done"))?;
    let h = match pm {
        Some(true) if (1..12).contains(&h) => h + 12,
        Some(false) if h == 12 => 0,
        Some(_) if h > 12 || h == 0 => bail!("bad slot `{s}`"),
        _ => h,
    };
    Ok(ColumnKey::Hour(h))
}

/// A tiny argument reader: options may come in any order.
struct Args(Vec<String>);

impl Args {
    fn new(args: Vec<String>) -> Self {
        Self(args)
    }

    fn positional(&mut self) -> Option<String> {
        let ix = self
            .0
            .iter()
            .position(|a| !a.starts_with('-') || a.len() == 1)?;
        Some(self.0.remove(ix))
    }

    fn flag(&mut self, name: &str) -> bool {
        match self.0.iter().position(|a| a == name) {
            Some(ix) => {
                self.0.remove(ix);
                true
            }
            None => false,
        }
    }

    fn option(&mut self, names: &[&str]) -> Result<Option<String>> {
        let Some(ix) = self.0.iter().position(|a| names.contains(&a.as_str())) else {
            return Ok(None);
        };
        if ix + 1 >= self.0.len() {
            bail!("{} needs a value", self.0[ix]);
        }
        let value = self.0.remove(ix + 1);
        self.0.remove(ix);
        Ok(Some(value))
    }

    fn id(&mut self) -> Result<CardId> {
        let raw = self
            .positional()
            .context("needs a card id, like 12 or #12")?;
        raw.trim_start_matches('#')
            .parse()
            .with_context(|| format!("bad card id `{raw}`"))
    }

    /// The remaining words as one string (so quotes are optional).
    fn rest_joined(&mut self) -> Option<String> {
        if let Some(unknown) = self.0.iter().find(|a| a.starts_with("--")) {
            eprintln!("hours: ignoring unknown option {unknown}");
        }
        let words: Vec<_> = self.0.drain(..).filter(|a| !a.starts_with("--")).collect();
        let text = words.join(" ").trim().to_string();
        (!text.is_empty()).then_some(text)
    }

    fn finish(&self) -> Result<()> {
        match self.0.first() {
            Some(extra) => bail!("unexpected argument `{extra}`"),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_and_days() {
        assert_eq!(parse_slot("2pm").unwrap(), ColumnKey::Hour(14));
        assert_eq!(parse_slot("12pm").unwrap(), ColumnKey::Hour(12));
        assert_eq!(parse_slot("12am").unwrap(), ColumnKey::Hour(0));
        assert_eq!(parse_slot("9").unwrap(), ColumnKey::Hour(9));
        assert_eq!(parse_slot("todo").unwrap(), ColumnKey::Todo);
        assert!(parse_slot("25").is_err());
        assert!(parse_slot("13pm").is_err());

        let tue = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        assert_eq!(parse_day("tomorrow", tue).unwrap(), tue + Duration::days(1));
        assert_eq!(parse_day("+3", tue).unwrap(), tue + Duration::days(3));
        assert_eq!(parse_day("-1", tue).unwrap(), tue - Duration::days(1));
        assert_eq!(parse_day("tue", tue).unwrap(), tue + Duration::days(7));
        assert_eq!(parse_day("friday", tue).unwrap(), tue + Duration::days(3));
        assert_eq!(
            parse_day("2027-01-02", tue).unwrap(),
            NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()
        );
    }

    #[test]
    fn json_escapes() {
        assert_eq!(json_str("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }
}
