use std::time::Duration;
use tundra_sdk::{
    Text, msg,
    web::{Engine, Job, Label, Request},
};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct EngineOperation {
    pub requested: Job,
    pub automatic: bool,
}

const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) fn startup(operation: EngineOperation) -> bool {
    matches!(operation.requested, Job::Start | Job::DeleteData)
}

pub(crate) fn next(
    pending: &mut Option<Job>,
    saving: bool,
    settings_pending: bool,
    since_check: Option<Duration>,
) -> Option<EngineOperation> {
    if *pending == Some(Job::CancelJob) {
        *pending = None;
    }
    let automatic = pending.is_none();
    let requested = match *pending {
        Some(Job::DeleteData) if saving => return None,
        Some(job) => job,
        None if !settings_pending
            && since_check.is_none_or(|elapsed| elapsed >= CHECK_INTERVAL) =>
        {
            Job::Check
        }
        None => return None,
    };
    *pending = None;
    Some(EngineOperation {
        requested,
        automatic,
    })
}

/// Returns whether to cancel the worker. A first install can reuse a running version check.
pub(crate) fn handle_pending(
    operation: &mut EngineOperation,
    pending: &mut Option<Job>,
    offer_install: bool,
) -> bool {
    match *pending {
        Some(Job::CancelJob) => {
            *pending = None;
            true
        }
        Some(Job::Install) if operation.requested == Job::Check && offer_install => {
            operation.requested = Job::Install;
            operation.automatic = false;
            *pending = None;
            false
        }
        Some(_) => operation.requested == Job::Check,
        None => false,
    }
}

pub(crate) fn action(
    operation: EngineOperation,
    engine: &Engine,
    offer_install: bool,
) -> Result<Job, Text> {
    match operation.requested {
        Job::Install if !engine.permits(Request::Install) => {
            if offer_install {
                Ok(Job::Check)
            } else {
                Err(msg!("app-browser-engine-unavailable").into())
            }
        }
        Job::Rollback if !engine.can_rollback => Err(msg!("app-browser-engine-no-backup").into()),
        job => Ok(job),
    }
}

pub(crate) fn checked(operation: EngineOperation, pending: &mut Option<Job>, cancelled: bool) {
    if operation.requested == Job::Install && !cancelled && pending.is_none() {
        *pending = Some(Job::Install);
    }
}

pub(crate) fn report_error(
    operation: EngineOperation,
    engine_visible: bool,
    outstanding_error: bool,
) -> bool {
    !operation.automatic || engine_visible && !outstanding_error
}

pub fn version_notice(
    installed: Option<&str>,
    available: &str,
    engine_visible: bool,
) -> Option<Label> {
    match (installed? == available, engine_visible) {
        (true, true) => Some(Label::Latest),
        (false, false) => Some(Label::UpdateReady),
        _ => None,
    }
}

pub fn error_message(error: String) -> Text {
    (if error.ends_with("_TIMEOUT") || error.ends_with("_TIMED_OUT") {
        msg!("app-browser-timeout", error = error)
    } else if error.starts_with("net::ERR_CERT_") || error.contains("_CERTIFICATE_") {
        msg!("app-browser-certificate-error", error = error)
    } else if error == "net::ERR_NAME_NOT_RESOLVED" || error.starts_with("net::ERR_DNS_") {
        msg!("app-browser-dns-error", error = error)
    } else if error == "net::ERR_HTTP_RESPONSE_CODE_FAILURE" {
        msg!("app-browser-http-error", error = error)
    } else if error == "HTTP_403" {
        msg!("app-browser-forbidden")
    } else if error == "HTTP_429" {
        msg!("app-browser-rate-limited")
    } else if error.starts_with("net::") {
        msg!("app-browser-network-error", error = error)
    } else if error == "RENDERER_CRASHED" || error.starts_with("CHROMIUM_") {
        msg!("app-browser-crashed", error = error)
    } else {
        msg!("app-browser-failed", error = error)
    })
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_retain_native_codes_in_both_languages() {
        for language in ["en-US", "zh-CN"] {
            super::super::RESOURCES
                .with_language(language, || {
                    for code in [
                        "net::ERR_CERT_DATE_INVALID",
                        "net::ERR_CONNECTION_TIMED_OUT",
                        "net::ERR_CONNECTION_RESET",
                        "net::ERR_NAME_NOT_RESOLVED",
                        "net::ERR_HTTP_RESPONSE_CODE_FAILURE",
                        "RENDERER_CRASHED",
                    ] {
                        assert!(error_message(code.into()).render_current().contains(code));
                    }
                    assert!(
                        error_message("HTTP_403".into())
                            .render_current()
                            .contains("403")
                    );
                    assert!(
                        error_message("HTTP_429".into())
                            .render_current()
                            .contains("429")
                    );
                })
                .unwrap();
        }
    }

    #[test]
    fn manual_requests_win_over_timed_checks_and_deletion_waits_for_saves() {
        let mut pending = None;
        assert!(
            next(
                &mut pending,
                false,
                false,
                Some(CHECK_INTERVAL - Duration::from_secs(1))
            )
            .is_none()
        );
        assert!(next(&mut pending, false, true, None).is_none());
        let plan = next(&mut pending, false, false, Some(CHECK_INTERVAL)).unwrap();
        assert!(plan.automatic);
        assert_eq!(plan.requested, Job::Check);
        assert!(!report_error(plan, true, true));
        pending = Some(Job::DeleteData);
        assert!(next(&mut pending, true, false, None).is_none());
        let plan = next(&mut pending, false, false, None).unwrap();
        assert_eq!(plan.requested, Job::DeleteData);
        assert!(pending.is_none());
        assert!(!plan.automatic);
    }

    #[test]
    fn first_install_reuses_a_check_without_resurrecting_cancelled_work() {
        let mut check = EngineOperation {
            requested: Job::Check,
            automatic: true,
        };
        let mut pending = Some(Job::Install);
        assert!(!handle_pending(&mut check, &mut pending, true));
        assert!(pending.is_none() && !check.automatic);
        assert_eq!(action(check, &Engine::default(), true), Ok(Job::Check));
        assert!(action(check, &Engine::default(), false).is_err());
        let ready = Engine {
            available: Some("v2".into()),
            ..Default::default()
        };
        assert_eq!(action(check, &ready, false), Ok(Job::Install));
        checked(check, &mut pending, false);
        assert_eq!(pending, Some(Job::Install));
        pending = Some(Job::CancelJob);
        assert!(handle_pending(&mut check, &mut pending, true));
        checked(check, &mut pending, true);
        assert!(pending.is_none());
        pending = Some(Job::Uninstall);
        checked(check, &mut pending, false);
        assert_eq!(pending, Some(Job::Uninstall));
    }

    #[test]
    fn only_a_changed_installed_version_prompts_during_browsing() {
        assert_eq!(version_notice(None, "2", false), None);
        assert_eq!(
            version_notice(Some("1"), "2", false),
            Some(Label::UpdateReady)
        );
        assert_eq!(version_notice(Some("1"), "2", true), None);
        assert_eq!(version_notice(Some("2"), "2", false), None);
        assert_eq!(version_notice(Some("2"), "2", true), Some(Label::Latest));
    }
}
