use tundra_sdk::web::Event;

#[derive(Clone, Copy)]
pub struct Document<'a> {
    pub tab: u64,
    pub document: u64,
    pub url: &'a str,
    pub title: &'a str,
    pub loading: bool,
}

pub fn visit(old: Document<'_>, next: Document<'_>) -> Option<Event> {
    let moved = old.tab != next.tab || old.document != next.document || old.url != next.url;
    let titled = old.title.is_empty() && !next.title.is_empty();
    (!next.loading && (moved || old.loading || titled)).then(|| Event::Visit {
        tab: next.tab,
        document: next.document,
        url: next.url.into(),
        title: next.title.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_waits_for_loading_and_records_late_titles_once() {
        let blank = Document {
            tab: 1,
            document: 0,
            url: "about:blank",
            title: "",
            loading: false,
        };
        let loading = Document {
            document: 1,
            url: "https://example.org/",
            loading: true,
            ..blank
        };
        assert_eq!(visit(blank, loading), None);
        let loaded = Document {
            loading: false,
            ..loading
        };
        assert!(visit(loading, loaded).is_some());
        let titled = Document {
            title: "Example",
            ..loaded
        };
        assert!(matches!(visit(loaded,titled), Some(Event::Visit {title,..}) if title=="Example"));
        assert_eq!(visit(titled, titled), None);
        let switched = Document { tab: 2, ..titled };
        assert!(matches!(
            visit(titled, switched),
            Some(Event::Visit { tab: 2, .. })
        ));
    }
}
