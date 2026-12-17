use tundra_sdk::web::{Provider, search_url, web_url};

pub(super) fn address(text: &str, engine: Provider) -> Option<String> {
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
    let base = match engine {
        Provider::DuckDuckGo => "https://duckduckgo.com/",
        Provider::Bing => "https://www.bing.com/search",
        Provider::Google => "https://www.google.com/search",
    };
    search_url(base, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_never_forward_local_schemes_or_credentials() {
        let resolve = |input: &str| address(input, Provider::default());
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
        assert_eq!(
            resolve("中文 A&B").unwrap(),
            "https://www.google.com/search?q=%E4%B8%AD%E6%96%87+A%26B"
        );
        assert_eq!(
            address("a&b", Provider::Bing).unwrap(),
            "https://www.bing.com/search?q=a%26b"
        );
        assert_eq!(
            address("abc", Provider::DuckDuckGo).unwrap(),
            "https://duckduckgo.com/?q=abc"
        );
    }
}
