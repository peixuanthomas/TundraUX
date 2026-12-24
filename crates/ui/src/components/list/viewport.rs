use std::ops::Range;

use crate::components::{Key, KeyInput};

/// Visible rows in an ordered list. The caller decides when to follow a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListViewport {
    len: usize,
    capacity: usize,
    start: usize,
}

impl ListViewport {
    pub fn new(len: usize, capacity: usize, offset: usize) -> Self {
        Self {
            len,
            capacity,
            start: offset.min(len.saturating_sub(capacity)),
        }
    }

    pub fn start(self) -> usize {
        self.start
    }

    pub fn max_start(self) -> usize {
        self.len.saturating_sub(self.capacity)
    }

    pub fn range(self) -> Range<usize> {
        self.start..self.start.saturating_add(self.capacity).min(self.len)
    }

    pub fn at(self, visible_row: usize) -> Option<usize> {
        let index = self.start.saturating_add(visible_row);
        self.range().contains(&index).then_some(index)
    }

    pub fn scroll(self, navigation: ListNavigation) -> usize {
        navigation.index(
            self.start,
            self.max_start().saturating_add(1),
            self.capacity,
        )
    }

    pub fn reveal(mut self, index: usize) -> Self {
        if self.capacity > 0 && index < self.len {
            self.start = self.start.clamp(
                index.saturating_sub(self.capacity - 1),
                index.min(self.max_start()),
            );
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListNavigation {
    Previous,
    Next,
    First,
    Last,
    PageUp,
    PageDown,
}

impl ListNavigation {
    /// Recognizes navigation. The enclosing control handles focus and modifiers.
    pub fn from_key(key: &KeyInput) -> Option<Self> {
        if !key.is_press_like() {
            return None;
        }
        Some(match key.key {
            Key::Up => Self::Previous,
            Key::Down => Self::Next,
            Key::Home => Self::First,
            Key::End => Self::Last,
            Key::PageUp => Self::PageUp,
            Key::PageDown => Self::PageDown,
            _ => return None,
        })
    }

    pub fn index(self, current: usize, len: usize, page: usize) -> usize {
        self.target(current, len, page, |_| true)
            .unwrap_or_else(|| current.min(len.saturating_sub(1)))
    }

    /// Finds the next selectable index, counting all visible rows for page steps.
    pub fn target(
        self,
        current: usize,
        len: usize,
        page: usize,
        selectable: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let last = len.checked_sub(1)?;
        let current = current.min(last);
        let page = page.max(1);
        let selectable = |&index: &usize| selectable(index);
        let first_selectable = || (0..len).find(&selectable);
        let last_selectable = || (0..len).rfind(&selectable);
        match self {
            Self::Previous => (0..current).rfind(selectable),
            Self::Next => (current + 1..len).find(selectable),
            Self::First => first_selectable(),
            Self::Last => last_selectable(),
            Self::PageUp => (0..=current.saturating_sub(page))
                .rfind(&selectable)
                .or_else(first_selectable),
            Self::PageDown => (current.saturating_add(page).min(last)..len)
                .find(&selectable)
                .or_else(last_selectable),
        }
    }
}
