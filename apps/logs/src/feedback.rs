use super::Logs;
use tundra_sdk::logs::{Effect, SourceState, WriterHealth};
use tundra_sdk::{Notification, msg};

impl Logs {
    pub(super) fn feedback(
        &mut self,
        state: SourceState,
        notices: &[String],
        writer: Option<WriterHealth>,
        background: bool,
    ) -> Vec<Effect> {
        let mut parts = Vec::new();
        if state != SourceState::Ready {
            parts.push(log_state_label(state));
        }
        if !notices.is_empty() {
            parts.push(
                notices
                    .iter()
                    .map(|notice| log_notice_label(notice))
                    .collect::<Vec<_>>()
                    .join("; "),
            );
        }
        let mut notice = parts.join(" — ");
        if let Some(health) = writer
            && (health.dropped_events > 0 || health.write_failures > 0)
        {
            notice = msg!(
                "app-logs-writer-health",
                notice = notice,
                dropped = health.dropped_events,
                failures = health.write_failures,
                error = health
                    .last_error
                    .map(|error| format!(" ({error})"))
                    .unwrap_or_default()
            )
            .render_current();
        }
        let notice = (!notice.is_empty()).then_some(notice);
        if background && self.last_notice == notice {
            return Vec::new();
        }
        self.last_notice = notice.clone();
        let failed = matches!(
            state,
            SourceState::PermissionDenied | SourceState::Unavailable | SourceState::Unsupported
        );
        vec![Effect::Notify(match notice {
            Some(message) if failed => Notification::Error(message.into()),
            Some(message) => Notification::Status(message.into()),
            None => Notification::Status(msg!("app-logs-name").into()),
        })]
    }
}

fn log_state_label(state: SourceState) -> String {
    msg!(match state {
        SourceState::Ready => "app-logs-state-ready",
        SourceState::Partial => "app-logs-state-partial",
        SourceState::PermissionDenied => "app-logs-state-permission",
        SourceState::Unavailable => "app-logs-state-unavailable",
        SourceState::Unsupported => "app-logs-state-unsupported",
        SourceState::Cancelled => "app-logs-state-cancelled",
    })
    .render_current()
}
fn log_notice_label(notice: &str) -> String {
    let key = match notice {
        "The log file is missing. Check the path or wait for rotation to finish." => {
            "app-logs-file-missing"
        }
        "Log access denied. Check the file permissions." => "app-logs-file-denied",
        "The log file could not be read. Check the file and refresh." => "app-logs-file-unreadable",
        "Showing a bounded tail of the file. Earlier records remain in the log file." => {
            "app-logs-file-tail"
        }
        "The log file was replaced. Refresh to read the new file." => "app-logs-file-replaced",
        "Raw file records have no parsed event time or level. Clear event filters to inspect the file." => {
            "app-logs-file-unparsed"
        }
        "Permission denied reading the system journal" => "app-logs-journal-denied",
        _ => return notice.to_string(),
    };
    msg!(key).render_current()
}
