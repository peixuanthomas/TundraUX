use super::{BrowserView, Control, Page, tab_capacity};
use std::sync::Arc;

fn address(url: &str) -> &str {
    if url == "about:blank" { "" } else { url }
}

impl BrowserView {
    pub fn update_page(&mut self, next: Page, width: u16) {
        let old = &self.page;
        let switched = old.tab != next.tab;
        let replaced = switched || old.document != next.document;
        // Chromium may send its initial blank tab after the user has already typed a URL.
        let initial_blank =
            self.new_tab() && (old.tab == 0 || !switched) && next.url == "about:blank";
        if !self.page_only
            && (replaced || old.url != next.url)
            && !initial_blank
            && (self.focus != Control::Address || self.address.value() == address(&old.url))
        {
            self.address.set_value(address(&next.url));
        }
        if replaced {
            self.reading = false;
            self.frame = None;
            self.scroll = 0;
            self.selection = None;
            self.editing = None;
            if self.web() && matches!(self.focus, Control::Row(_) | Control::Shortcut(_)) {
                self.focus = Control::Canvas;
            }
            if !self.page_only && self.web() && next.url == "about:blank" && !initial_blank {
                self.focus = Control::Address;
            }
            if let Some(index) = self.tabs.iter().position(|tab| tab.id == next.tab) {
                let capacity = tab_capacity(width.saturating_add(1));
                self.first_tab = self
                    .first_tab
                    .clamp((index + 1).saturating_sub(capacity), index);
            }
        }
        if old.focused != next.focused && self.editing == old.focused {
            self.editing = None;
        }
        if !replaced && old.items == next.items && old.images == next.images {
            self.page = Arc::new(next);
            return;
        }
        // A rebuilt text layout can put a different action under the same row index.
        if self.web() && matches!(self.pressed, Some(Control::Row(_))) {
            self.pressed = None;
        }
        let focused = match self.focus {
            Control::Row(row) if self.web() => {
                self.lines.get(row).map(|line| old.items[line.index].id)
            }
            _ => None,
        };
        let anchor = (!replaced && self.scroll > 0)
            .then(|| {
                let index = self.lines.get(self.scroll)?.index;
                let start = self.lines.partition_point(|line| line.index < index);
                Some((old.items[index].id, self.scroll - start))
            })
            .flatten();
        self.wrap_width = 0;
        self.selection = None;
        self.editing = self
            .editing
            .filter(|id| next.items.iter().any(|item| item.id == *id));
        self.page = Arc::new(next);
        // Even a hidden page may be consulted when a file dialog restores focus.
        if self.graphics() {
            self.lines = Arc::default();
        } else {
            self.reflow(width);
            if let Some((id, offset)) = anchor
                && let Some(start) = self
                    .lines
                    .iter()
                    .position(|line| self.page.items[line.index].id == id)
            {
                self.scroll = (start + offset).min(self.lines.len().saturating_sub(1));
            }
            if let Some(id) = focused {
                self.focus = self
                    .lines
                    .iter()
                    .position(|line| self.page.items[line.index].id == id)
                    .map_or(Control::Canvas, Control::Row);
            }
        }
    }
}
