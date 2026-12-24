//! Settings for a system-managed clock. The host supplies currently advertised actions.
use tundra_sdk::{
    management::ManagementField as Field,
    settings::{
        TimeSync,
        system_time::{Change, ServerPicker, TimeRules},
    },
};

pub const TIMEZONE: &str = "set_system_timezone";
pub const AUTOMATIC: &str = "set_system_ntp";
pub const SERVERS: &str = "set_system_ntp_servers";
const INSPECT: &str = "inspect_system_settings";

pub fn form_help(action: &str, general: String, server_hint: String) -> String {
    if action == SERVERS {
        format!("{general}\n{server_hint}")
    } else {
        general
    }
}

pub fn servers(fields: Option<&[Field]>) -> ServerPicker {
    match fields {
        None => ServerPicker::Inspect(INSPECT),
        Some(fields) => ServerPicker::Choose(
            fields
                .iter()
                .map(|field| (field.label.clone(), field.value.clone()))
                .collect(),
        ),
    }
}

fn enabled(fields: &[Field]) -> Option<bool> {
    fields
        .iter()
        .find(|field| field.id == "enabled")
        .map(|field| field.value == "true")
}

pub fn summary<'a>(
    busy: bool,
    loading: bool,
    fields: impl Fn(&str) -> Option<&'a [Field]>,
    unavailable: impl Fn(&str) -> Option<String>,
) -> TimeSync {
    let automatic = fields(AUTOMATIC).and_then(enabled);
    let remote = fields(SERVERS);
    let servers = remote
        .into_iter()
        .flatten()
        .filter(|field| field.id.starts_with("source_") && !field.value.is_empty())
        .map(|field| field.value.clone())
        .collect();
    TimeSync::System {
        automatic,
        loading: busy || loading,
        busy,
        servers,
        source_unavailable: unavailable(AUTOMATIC),
        servers_unavailable: unavailable(if remote.is_some() { SERVERS } else { INSPECT }),
    }
}

fn action(change: &Change) -> &'static str {
    match change {
        Change::Timezone(_) => TIMEZONE,
        Change::ToggleAutomatic => AUTOMATIC,
        Change::Server { .. } => SERVERS,
    }
}

fn value(change: Change, current: &[Field]) -> Option<(String, String)> {
    match change {
        Change::Timezone(zone) => Some(("timezone".into(), zone)),
        Change::ToggleAutomatic => {
            let enabled = enabled(current).unwrap_or_default();
            Some(("enabled".into(), (!enabled).to_string()))
        }
        Change::Server { id, value } => current
            .iter()
            .any(|field| field.id == id)
            .then_some((id, value)),
    }
}

pub const RULES: TimeRules = TimeRules {
    timezone_action: TIMEZONE,
    servers_action: SERVERS,
    form_help,
    servers,
    summary: |busy, loading, fields, unavailable| summary(busy, loading, fields, unavailable),
    action,
    value,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn field(id: &str, value: &str) -> Field {
        Field {
            id: id.into(),
            value: value.into(),
            ..Field::default()
        }
    }

    #[test]
    fn only_server_edits_show_the_service_restart_hint() {
        let help = |action| form_help(action, "System".into(), "Restart".into());
        assert_eq!(help(TIMEZONE), "System");
        assert_eq!(help(AUTOMATIC), "System");
        assert_eq!(help(SERVERS), "System\nRestart");
    }

    #[test]
    fn server_details_are_requested_only_until_inspected() {
        assert!(matches!(
            servers(None),
            ServerPicker::Inspect("inspect_system_settings")
        ));
        let TimeSync::System {
            automatic,
            servers_unavailable,
            loading,
            ..
        } = summary(false, true, |_| None, |id| Some(id.into()))
        else {
            panic!()
        };
        assert_eq!(automatic, None);
        assert!(loading);
        assert_eq!(
            servers_unavailable.as_deref(),
            Some("inspect_system_settings")
        );
        let status = [field("enabled", "true")];
        let options = [
            field("source_0", "pool"),
            field("source_1", ""),
            field("fallback_0", "other"),
        ];
        assert!(matches!(servers(Some(&options)), ServerPicker::Choose(rows) if rows.len() == 3));
        let TimeSync::System {
            automatic,
            servers,
            servers_unavailable,
            ..
        } = summary(
            false,
            false,
            |id| match id {
                AUTOMATIC => Some(&status),
                SERVERS => Some(&options),
                _ => None,
            },
            |id| Some(id.into()),
        )
        else {
            panic!()
        };
        assert_eq!(automatic, Some(true));
        assert_eq!(servers, ["pool"]);
        assert_eq!(
            servers_unavailable.as_deref(),
            Some("set_system_ntp_servers")
        );
    }

    #[test]
    fn edits_target_only_the_selected_setting() {
        let current = [field("enabled", "true"), field("source_0", "old")];
        assert_eq!(
            value(Change::ToggleAutomatic, &current),
            Some(("enabled".into(), "false".into()))
        );
        assert_eq!(
            value(Change::Timezone("UTC".into()), &current),
            Some(("timezone".into(), "UTC".into()))
        );
        assert_eq!(
            value(
                Change::Server {
                    id: "source_0".into(),
                    value: "".into()
                },
                &current
            ),
            Some(("source_0".into(), "".into()))
        );
        assert_eq!(
            value(
                Change::Server {
                    id: "source_1".into(),
                    value: "unknown".into()
                },
                &current
            ),
            None
        );
    }
}
