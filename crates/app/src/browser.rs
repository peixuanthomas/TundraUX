//! Address bar and user library policy shared by the browser controller and UI.
use reqwest::Url;
pub use storage::{Bookmark, BrowserData, SearchEngine};

pub fn web_url(text: &str) -> Option<String> {
    let url = Url::parse(text.trim()).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.into())
}

pub fn address(text: &str, engine: SearchEngine) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(url) = web_url(text) {
        return Some(url);
    }
    let host = text.split(['/', '?', '#']).next()?;
    if !host.contains(char::is_whitespace)
        && (host.contains('.')
            || host == "localhost"
            || host.starts_with("localhost:")
            || host.starts_with('['))
    {
        return web_url(&format!("https://{text}"));
    }
    // Never send a mistyped privileged URI or a URL with embedded credentials to search.
    if text.contains("://") || (!text.contains(char::is_whitespace) && text.contains(':')) {
        return None;
    }
    let mut url = Url::parse(match engine {
        SearchEngine::DuckDuckGo => "https://duckduckgo.com/",
        SearchEngine::Bing => "https://www.bing.com/search",
        SearchEngine::Google => "https://www.google.com/search",
    })
    .unwrap();
    url.query_pairs_mut().append_pair("q", text);
    Some(url.into())
}

pub fn record_visit(data: &mut BrowserData, url: &str, title: &str) {
    let Some(url) = web_url(url) else {
        return;
    };
    data.history.retain(|item| item.url != url);
    data.history.insert(
        0,
        Bookmark {
            title: title.to_owned(),
            url,
        },
    );
    data.history.truncate(500);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_never_forward_local_schemes_or_credentials() {
        let resolve = |input: &str| address(input, SearchEngine::default());
        for address in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "chrome://settings",
            "data:text/html,ok",
            "https://a:b@example.org",
            "  ",
        ] {
            assert_eq!(resolve(address), None);
        }
        assert_eq!(
            resolve("example.org/a b").unwrap(),
            "https://example.org/a%20b"
        );
        assert_eq!(resolve("x.com").unwrap(), "https://x.com/");
        assert_eq!(
            resolve("http://127.0.0.1:9876").unwrap(),
            "http://127.0.0.1:9876/"
        );
        let query = Url::parse(&resolve("中文 A&B").unwrap()).unwrap();
        assert_eq!(query.host_str(), Some("www.google.com"));
        assert_eq!(query.query_pairs().next().unwrap().1, "中文 A&B");
    }
    #[test]
    fn history_keeps_latest_title_and_omits_internal_pages() {
        let mut data = BrowserData::default();
        for (url, title) in [
            ("https://a.test", "a"),
            ("https://b.test", "b"),
            ("about:blank", "x"),
            ("https://a.test", "new"),
        ] {
            record_visit(&mut data, url, title);
        }
        assert_eq!(data.history.len(), 2);
        assert_eq!(data.history[0].title, "new");
    }
}
