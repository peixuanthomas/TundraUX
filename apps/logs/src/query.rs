use std::path::PathBuf;
use tundra_sdk::logs::{Filters, Source};

pub fn service(
    unit: &str,
    scope: &str,
    boot_id: Option<&str>,
    invocation_id: Option<&str>,
    since_usec: Option<u64>,
) -> Filters {
    Filters {
        source: Source::Linux,
        unit: Some(unit.to_owned()),
        scope: Some(scope.to_owned()),
        boot: Some(boot_id.unwrap_or("0").into()),
        invocation: invocation_id.map(String::from),
        since_usec,
        ..Default::default()
    }
}

pub fn form<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Filters {
    let value = |id: &str| {
        field(id)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(String::from)
    };
    Filters {
        source: Source::Linux,
        unit: value("unit"),
        scope: Some(value("scope").unwrap_or_default()),
        boot: value("boot"),
        invocation: value("invocation"),
        file: value("file").map(PathBuf::from),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_links_default_to_the_current_boot_and_preserve_explicit_ids() {
        let unit = service("one.service", "user", None, None, None);
        assert_eq!(unit.source, Source::Linux);
        assert_eq!(unit.boot.as_deref(), Some("0"));
        let invocation = "0123456789abcdef0123456789abcdef";
        let run = service(
            "one.service",
            "system",
            Some("-1"),
            Some(invocation),
            Some(24),
        );
        assert_eq!(run.boot.as_deref(), Some("-1"));
        assert_eq!(run.invocation.as_deref(), Some(invocation));
        assert_eq!(run.since_usec, Some(24));
    }

    #[test]
    fn blank_filter_fields_are_unset_and_scope_remains_required() {
        let filters = form(|id| match id {
            "unit" => Some(" a.service "),
            "file" => Some("  "),
            _ => None,
        });
        assert_eq!(filters.file, None);
        assert_eq!(filters.unit.as_deref(), Some("a.service"));
        assert!(super::super::validate(&filters).is_err());
    }
}
