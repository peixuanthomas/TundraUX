use std::path::PathBuf;
use tundra_sdk::logs::{Filters, ServiceLink, Source};

pub fn related_service<'a>(
    row: &str,
    row_scope: Option<&str>,
    value: impl Fn(&str) -> Option<&'a str>,
) -> ServiceLink {
    ServiceLink {
        unit: value("unit")
            .or_else(|| value("service"))
            .unwrap_or(row)
            .into(),
        scope: value("scope").or(row_scope).unwrap_or("system").into(),
        boot_id: value("boot_id").map(String::from),
        invocation_id: value("invocation_id").map(String::from),
        since_usec: value("since_usec").and_then(|s| s.parse().ok()),
    }
}

pub fn service(link: &ServiceLink) -> Filters {
    Filters {
        source: Source::Linux,
        unit: Some(link.unit.clone()),
        scope: Some(link.scope.clone()),
        boot: Some(link.boot_id.clone().unwrap_or_else(|| "0".into())),
        invocation: link.invocation_id.clone(),
        since_usec: link.since_usec,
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
        let unit = service(&related_service("one.service", Some("user"), |_| None));
        assert_eq!(unit.unit.as_deref(), Some("one.service"));
        assert_eq!(unit.scope.as_deref(), Some("user"));
        assert_eq!(unit.source, Source::Linux);
        assert_eq!(unit.boot.as_deref(), Some("0"));
        let invocation = "0123456789abcdef0123456789abcdef";
        let run = service(&related_service("record", None, |id| match id {
            "service" => Some("one.service"),
            "boot_id" => Some("-1"),
            "invocation_id" => Some(invocation),
            "since_usec" => Some("24"),
            _ => None,
        }));
        assert_eq!(run.unit.as_deref(), Some("one.service"));
        assert_eq!(run.scope.as_deref(), Some("system"));
        assert_eq!(run.boot.as_deref(), Some("-1"));
        assert_eq!(run.invocation.as_deref(), Some(invocation));
        assert_eq!(run.since_usec, Some(24));
    }

    #[test]
    fn process_links_take_the_unit_and_scope_from_the_requested_action() {
        let link = related_service("42", Some("system"), |id| match id {
            "unit" => Some("two.service"),
            "scope" => Some("user"),
            _ => None,
        });
        assert_eq!(link.unit, "two.service");
        assert_eq!(link.scope, "user");
        assert!(super::super::validate(&service(&link)).is_ok());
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
