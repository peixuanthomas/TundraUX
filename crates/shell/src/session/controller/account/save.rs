use std::io;

use crate::session_services::{SessionProfile, SessionServicesClient, client::service_error};
use identity::AuthSession;
use storage::{AppearanceConfig, StorageConfig, UserProfile};
use workspace_protocol::{ServiceError, ServiceOperation, ServiceValue};

pub(super) fn initial_profile(
    client: &SessionServicesClient,
    session: &AuthSession,
    previous: &StorageConfig,
    next: &mut StorageConfig,
    appearance: AppearanceConfig,
) -> io::Result<UserProfile> {
    let (authorization, actor) =
        client.read::<Option<AuthSession>>(ServiceOperation::ReadAuthorization)?;
    if actor.as_ref() != Some(session)
        || Some(authorization) != previous.session_authorization_revision
    {
        return Err(service_error(ServiceError::Forbidden));
    }
    let (revision, profile) = client.read::<SessionProfile>(ServiceOperation::ReadProfile)?;
    if profile != SessionProfile::default() {
        return Err(service_error(ServiceError::Conflict));
    }
    let patch = SessionProfile {
        appearance: Some(appearance),
        dashboard: None,
    };
    let request = ServiceOperation::WriteProfile {
        revision,
        profile: SessionServicesClient::encode(&patch)?,
    };
    let write =
        |operation| client.request(SessionServicesClient::authorized(operation, authorization));
    let save_config = |revision, config: &StorageConfig| {
        write(ServiceOperation::WriteConfig {
            revision,
            config: SessionServicesClient::encode(config)?,
        })
    };
    let changed = *next != *previous;
    if changed {
        let base = previous
            .session_revision
            .ok_or_else(|| service_error(ServiceError::Unavailable))?;
        let ServiceValue::Versioned { revision, value } = save_config(base, next)? else {
            return Err(service_error(ServiceError::Unavailable));
        };
        *next = serde_json::from_value(value)?;
        next.session_revision = Some(revision);
        next.session_authorization_revision = Some(authorization);
    }
    let result = write(request);
    if changed
        && result.is_err()
        && let Some(revision) = next.session_revision
    {
        // Only undo our own config version, never a more recent write from another window.
        let _ = save_config(revision, previous);
    }
    let ServiceValue::Versioned { value, .. } = result? else {
        return Err(service_error(ServiceError::Unavailable));
    };
    let profile: SessionProfile = serde_json::from_value(value)?;
    Ok(UserProfile {
        appearance: profile
            .appearance
            .ok_or_else(|| service_error(ServiceError::Unavailable))?,
        system_status_dashboard: profile
            .dashboard
            .ok_or_else(|| service_error(ServiceError::Unavailable))?,
    })
}
