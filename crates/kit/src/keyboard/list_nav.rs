//! Moving through a list or table with the keyboard, as one Tab stop: Up and Down,
//! Home and End, Page Up and Page Down move the active row; typing the first letters
//! of a row jumps to it; Enter opens the active row and Space selects it.
//!
//! [`ListNav`] is the logic alone; [`crate::parts::RowList`] and
//! [`crate::parts::Table`] put it to work.

use std::time::{Duration, Instant};

use crate::gpui::{Keystroke, SharedString};

/// Letters typed within this long of each other search together ("ma" for Mango);
/// after it, a letter starts a new search.
pub const TYPE_AHEAD_PAUSE: Duration = Duration::from_millis(1000);

/// What a key did to a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKey {
    /// The active row moved here.
    Moved(usize),
    /// Space: select the active row.
    Select(usize),
    /// Enter: open the active row.
    Open(usize),
}

/// The active row of a list and what has been typed to find one.
#[derive(Clone, Debug, Default)]
pub struct ListNav {
    active: Option<usize>,
    typed: String,
    typed_at: Option<Instant>,
}

impl ListNav {
    pub fn new() -> Self {
        Self::default()
    }

    /// The active row: where the keys act, ringed while the list has keyboard focus.
    pub fn active(&self) -> Option<usize> {
        self.active
    }

    /// Make `row` the active row (a click, or the selection changed elsewhere).
    pub fn set_active(&mut self, row: Option<usize>) {
        self.active = row;
    }

    /// Keep the active row inside a list that now has `count` rows.
    pub fn clamp(&mut self, count: usize) {
        if count == 0 {
            self.active = None;
        } else if let Some(active) = self.active {
            self.active = Some(active.min(count - 1));
        }
    }

    /// Act on `keystroke` in a list of `count` rows, `page` of which show at once;
    /// `label(row)` is the row's text for type-ahead. `None`: the key is not the
    /// list's (let it go on).
    pub fn key(
        &mut self,
        keystroke: &Keystroke,
        count: usize,
        page: usize,
        label: impl Fn(usize) -> SharedString,
    ) -> Option<ListKey> {
        self.key_at(keystroke, count, page, label, Instant::now())
    }

    /// [`Self::key`] at a given time (type-ahead depends on it).
    pub fn key_at(
        &mut self,
        keystroke: &Keystroke,
        count: usize,
        page: usize,
        label: impl Fn(usize) -> SharedString,
        now: Instant,
    ) -> Option<ListKey> {
        if count == 0 {
            return None;
        }
        let m = keystroke.modifiers;
        if m.control || m.alt || m.platform || m.function {
            return None;
        }
        let page = page.max(1) as isize;
        let last = count - 1;
        let step = |delta: isize, active: Option<usize>| -> usize {
            match active {
                None if delta < 0 => last,
                None => 0,
                Some(at) => (at as isize + delta).clamp(0, last as isize) as usize,
            }
        };
        let moved = match keystroke.key.as_str() {
            "up" => step(-1, self.active),
            "down" => step(1, self.active),
            "pageup" => step(-page, self.active),
            "pagedown" => step(page, self.active),
            "home" => 0,
            "end" => last,
            "enter" if !m.shift => {
                return self.active.map(ListKey::Open);
            }
            "space" if !m.shift => {
                let row = self.active.unwrap_or(0);
                self.active = Some(row);
                return Some(ListKey::Select(row));
            }
            _ => {
                let typed = typed_char(keystroke)?;
                let row = self.type_ahead(typed, count, label, now)?;
                self.active = Some(row);
                return Some(ListKey::Moved(row));
            }
        };
        self.typed.clear();
        self.active = Some(moved);
        Some(ListKey::Moved(moved))
    }

    /// Add `c` to what has been typed and find the row it names: the next row from the
    /// active one whose label starts with it. One letter typed again steps through the
    /// rows starting with it.
    fn type_ahead(
        &mut self,
        c: char,
        count: usize,
        label: impl Fn(usize) -> SharedString,
        now: Instant,
    ) -> Option<usize> {
        let fresh = self
            .typed_at
            .is_none_or(|at| now.saturating_duration_since(at) > TYPE_AHEAD_PAUSE);
        if fresh {
            self.typed.clear();
        }
        self.typed_at = Some(now);
        self.typed.extend(c.to_lowercase());
        // "aaa" is stepping through the a's, not looking for "aaa".
        let mut chars = self.typed.chars();
        let first = chars.next()?;
        let repeated = chars.all(|c| c == first);
        let (needle, from_next) = if repeated {
            (first.to_string(), true)
        } else {
            (self.typed.clone(), false)
        };
        let start = match (self.active, from_next) {
            (Some(at), true) => at + 1,
            (Some(at), false) => at,
            (None, _) => 0,
        };
        (0..count)
            .map(|i| (start + i) % count)
            .find(|&row| label(row).to_lowercase().starts_with(&needle))
    }
}

/// The character a plain keystroke types, if it types one that can start a label.
fn typed_char(keystroke: &Keystroke) -> Option<char> {
    let text = keystroke
        .key_char
        .as_deref()
        .unwrap_or(keystroke.key.as_str());
    let mut chars = text.chars();
    let c = chars.next()?;
    (chars.next().is_none() && !c.is_whitespace() && !c.is_control()).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(s: &str) -> Keystroke {
        super::super::keys::parse(s).unwrap()
    }

    const FRUIT: [&str; 6] = ["Apple", "Apricot", "Banana", "Blueberry", "Cherry", "Mango"];

    fn label(row: usize) -> SharedString {
        FRUIT[row].into()
    }

    #[test]
    fn arrows_home_end_and_pages_move() {
        let mut nav = ListNav::new();
        let n = FRUIT.len();
        assert_eq!(nav.key(&key("down"), n, 3, label), Some(ListKey::Moved(0)));
        assert_eq!(nav.key(&key("down"), n, 3, label), Some(ListKey::Moved(1)));
        assert_eq!(
            nav.key(&key("pagedown"), n, 3, label),
            Some(ListKey::Moved(4))
        );
        assert_eq!(
            nav.key(&key("pagedown"), n, 3, label),
            Some(ListKey::Moved(5))
        );
        assert_eq!(nav.key(&key("down"), n, 3, label), Some(ListKey::Moved(5)));
        assert_eq!(nav.key(&key("home"), n, 3, label), Some(ListKey::Moved(0)));
        assert_eq!(nav.key(&key("up"), n, 3, label), Some(ListKey::Moved(0)));
        assert_eq!(nav.key(&key("end"), n, 3, label), Some(ListKey::Moved(5)));
        assert_eq!(
            nav.key(&key("pageup"), n, 3, label),
            Some(ListKey::Moved(2))
        );
        assert_eq!(nav.key(&key("enter"), n, 3, label), Some(ListKey::Open(2)));
        assert_eq!(
            nav.key(&key("space"), n, 3, label),
            Some(ListKey::Select(2))
        );
        // Not the list's: a shortcut, Tab.
        assert_eq!(nav.key(&key("ctrl-k"), n, 3, label), None);
        assert_eq!(nav.key(&key("tab"), n, 3, label), None);
    }

    #[test]
    fn up_from_nowhere_starts_at_the_end() {
        let mut nav = ListNav::new();
        assert_eq!(nav.key(&key("up"), 4, 3, label), Some(ListKey::Moved(3)));
        let mut nav = ListNav::new();
        assert_eq!(nav.key(&key("enter"), 4, 3, label), None);
    }

    #[test]
    fn typing_finds_rows_by_their_first_letters() {
        let mut nav = ListNav::new();
        let n = FRUIT.len();
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        assert_eq!(
            nav.key_at(&key("b"), n, 3, label, at(0)),
            Some(ListKey::Moved(2))
        );
        assert_eq!(
            nav.key_at(&key("l"), n, 3, label, at(100)),
            Some(ListKey::Moved(3))
        );
        // After a pause a letter starts over.
        assert_eq!(
            nav.key_at(&key("m"), n, 3, label, at(2000)),
            Some(ListKey::Moved(5))
        );
        // The same letter again steps through the rows starting with it, wrapping.
        assert_eq!(
            nav.key_at(&key("a"), n, 3, label, at(4000)),
            Some(ListKey::Moved(0))
        );
        assert_eq!(
            nav.key_at(&key("a"), n, 3, label, at(4100)),
            Some(ListKey::Moved(1))
        );
        assert_eq!(
            nav.key_at(&key("a"), n, 3, label, at(4200)),
            Some(ListKey::Moved(0))
        );
        // Nothing starts with it: the key is not the list's.
        assert_eq!(nav.key_at(&key("z"), n, 3, label, at(9000)), None);
        assert_eq!(nav.active(), Some(0));
    }
}
