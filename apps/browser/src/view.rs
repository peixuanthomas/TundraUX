use tundra_sdk::web::{Event, ViewMode};

pub struct Display {
    pub new_tab: bool,
    pub reading: bool,
    pub image_support: bool,
    pub prefers_graphics: bool,
}

impl Display {
    pub fn toggle_reading(&self) -> Option<bool> {
        (!self.new_tab).then_some(!self.reading)
    }

    pub fn mode(&self) -> ViewMode {
        if self.new_tab {
            ViewMode::Text
        } else if self.reading {
            ViewMode::Reading {
                images: self.image_support,
            }
        } else if self.prefers_graphics {
            ViewMode::Graphics
        } else {
            ViewMode::Text
        }
    }
}

#[derive(Clone, Copy)]
pub struct Document<'a> {
    pub tab: u64,
    pub document: u64,
    pub url: &'a str,
    pub title: &'a str,
    pub loading: bool,
}

pub struct Change<'a> {
    pub replaced: bool,
    pub address: Option<&'a str>,
    pub focus_address: bool,
    pub visit: Option<Event>,
}

fn address(url: &str) -> &str {
    if url == "about:blank" { "" } else { url }
}

pub fn change<'a>(
    old: Document<'_>,
    next: Document<'a>,
    new_tab: bool,
    editing: Option<&str>,
) -> Change<'a> {
    let switched = old.tab != next.tab;
    let replaced = switched || old.document != next.document;
    let moved = replaced || old.url != next.url;
    // Chromium can report its startup tab after the user has submitted an address.
    let initial_blank = new_tab && (old.tab == 0 || !switched) && next.url == "about:blank";
    let replace_address =
        moved && !initial_blank && editing.is_none_or(|text| text == address(old.url));
    let visit =
        !next.loading && (moved || old.loading || (old.title.is_empty() && !next.title.is_empty()));
    Change {
        replaced,
        address: replace_address.then(|| address(next.url)),
        focus_address: replaced && next.url == "about:blank" && !initial_blank,
        visit: visit.then(|| Event::Visit {
            tab: next.tab,
            document: next.document,
            url: next.url.into(),
            title: next.title.into(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_is_document_only_and_follows_terminal_picture_support() {
        let mut display = Display {
            new_tab: true,
            reading: false,
            image_support: true,
            prefers_graphics: true,
        };
        assert_eq!(display.toggle_reading(), None);
        assert_eq!(display.mode(), ViewMode::Text);
        display.new_tab = false;
        assert_eq!(display.mode(), ViewMode::Graphics);
        display.reading = display.toggle_reading().unwrap();
        assert_eq!(display.mode(), ViewMode::Reading { images: true });
        display.image_support = false;
        assert_eq!(display.mode(), ViewMode::Reading { images: false });
        assert_eq!(display.toggle_reading(), Some(false));
    }

    #[test]
    fn startup_loading_and_late_titles_have_distinct_address_and_visit_rules() {
        let empty = Document {
            tab: 0,
            document: 0,
            url: "",
            title: "",
            loading: false,
        };
        let blank = Document {
            tab: 1,
            url: "about:blank",
            ..empty
        };
        let startup = change(empty, blank, true, None);
        assert!(startup.replaced);
        assert!(!startup.focus_address);
        assert_eq!(startup.address, None);
        let loading = Document {
            document: 1,
            url: "https://example.org/",
            loading: true,
            ..blank
        };
        let typed = change(blank, loading, false, Some("draft"));
        assert_eq!(typed.address, None);
        assert_eq!(typed.visit, None);
        let loaded = Document {
            loading: false,
            ..loading
        };
        assert!(change(loading, loaded, false, None).visit.is_some());
        let titled = Document {
            title: "Example",
            ..loaded
        };
        let update = change(loaded, titled, false, None);
        assert!(!update.replaced);
        assert!(matches!(update.visit, Some(Event::Visit {title,..}) if title=="Example"));
        assert_eq!(change(titled, titled, false, None).visit, None);
        let new_tab = change(titled, blank, false, None);
        assert!(new_tab.focus_address);
        assert_eq!(new_tab.address, Some(""));
    }
}
