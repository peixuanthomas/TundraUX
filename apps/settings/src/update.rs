use tundra_sdk::{
    Text,
    install::{
        UpdateCheckResult, UpdatePhase, UpdateProgress, UpdateProgressDetail, UpdateRelation,
    },
    msg,
    settings::{
        update::{Activity, Meter, State, UpdateRules},
        *,
    },
};

fn new_state(mode: LinuxUpdateMode) -> State {
    State {
        mode,
        activity: None,
        check_result: None,
        selected_sha: None,
        phase: None,
        status: msg!("app-settings-not-checked").into(),
        error: None,
        confirmed_sha: None,
        busy: false,
    }
}
pub fn select_build(state: &mut State, sha: String) -> bool {
    if busy(state)
        || state.confirmed_sha.is_some()
        || !state.check_result.as_ref().is_some_and(|check| {
            check.release.is_none()
                && check
                    .git_rows()
                    .iter()
                    .any(|row| row.commit.as_ref().is_some_and(|commit| commit.sha == sha))
        })
    {
        return false;
    }
    state.selected_sha = Some(sha);
    true
}

pub fn busy(state: &State) -> bool {
    state.busy || state.phase == Some(UpdatePhase::WaitingForRestart)
}

pub fn next_mode(mode: LinuxUpdateMode) -> LinuxUpdateMode {
    match mode {
        LinuxUpdateMode::Release => LinuxUpdateMode::Beta,
        LinuxUpdateMode::Beta => LinuxUpdateMode::Release,
    }
}

pub fn begin_check(state: &mut State, supported: bool, worker_busy: bool) -> bool {
    state.confirmed_sha = None;
    if !supported {
        state.status = msg!("app-settings-update-unsupported").into();
        state.phase = None;
        return false;
    }
    if state.busy || worker_busy {
        state.status = msg!("app-settings-update-running").into();
        return false;
    }
    state.error = None;
    state.activity = None;
    state.check_result = None;
    state.selected_sha = None;
    state.busy = true;
    state.phase = Some(UpdatePhase::Checking);
    state.status = msg!("app-settings-checking-github").into();
    true
}

pub fn checked(state: &mut State, result: UpdateCheckResult) {
    state.busy = false;
    state.phase = None;
    state.error = None;
    state.status = checked_update_label(&result);
    state.selected_sha = None;
    state.check_result = Some(result);
}

pub fn request_install(
    state: &mut State,
    worker_busy: bool,
    supported: bool,
    admin: bool,
    available: bool,
) -> Result<bool, Text> {
    if busy(state) || worker_busy {
        state.status = msg!("app-settings-update-wait").into();
        return Ok(false);
    }
    if !supported {
        return Err(msg!("app-settings-update-unsupported").into());
    }
    if !admin {
        return Err(msg!("app-settings-update-admin-required").into());
    }
    let Some(sha) = selected_build(state) else {
        return Err(msg!("app-settings-update-check-first").into());
    };
    if !available {
        state.status = msg!("app-settings-update-current-build").into();
        return Ok(false);
    }
    state.confirmed_sha = Some(sha.to_owned());
    Ok(true)
}

pub fn cancel_confirmation(state: &mut State) {
    state.confirmed_sha = None;
    state.status = msg!("app-settings-update-cancelled").into();
}

pub fn take_confirmed(state: &mut State, admin: bool) -> Result<Option<UpdateCheckResult>, Text> {
    let Some(sha) = state.confirmed_sha.take() else {
        return Ok(None);
    };
    if !admin {
        return Err(msg!("app-settings-update-admin-required").into());
    }
    let check = state
        .check_result
        .as_ref()
        .and_then(|check| check.for_selected_build(&sha))
        .ok_or_else(|| Text::from(msg!("app-settings-update-check-expired")))?;
    Ok(Some(check))
}

pub fn downloading(state: &mut State) {
    state.busy = true;
    state.error = None;
    state.activity = Some(Activity::default());
    state.phase = Some(UpdatePhase::Downloading);
    state.status = msg!("app-settings-update-downloading").into();
}

pub fn cancelling(state: &mut State) {
    state.error = None;
    state.confirmed_sha = None;
    state.busy = true;
    state.phase = Some(UpdatePhase::Cancelling);
    state.status = msg!("app-settings-update-cancelling").into();
}

pub fn cancelled(state: &mut State) {
    state.busy = false;
    state.phase = Some(UpdatePhase::Cancelled);
    state.error = None;
    state.status = msg!("app-settings-update-cancelled").into();
}

pub fn prepared(state: &mut State) {
    state.busy = false;
    state.phase = Some(UpdatePhase::WaitingForRestart);
    state.status = msg!("app-settings-progress-phase-restart").into();
}

pub fn restarting(state: &mut State) {
    state.status = msg!("app-settings-update-restarting").into();
}

pub fn failed(state: &mut State, message: Text) {
    // Keep the original diagnostic even after the language changes.
    let diagnostic = match &message {
        Text::Raw(raw) => raw.clone(),
        Text::Message(message) => format!("{} {:?}", message.id, message.args),
    };
    state.busy = false;
    state.phase = Some(UpdatePhase::Failed);
    state.status = msg!("app-settings-update-failed", reason = message.clone()).into();
    state.error = Some(message);
    append_output(state, &format!("ERROR: {diagnostic}"));
}

pub fn selected_build(state: &State) -> Option<&str> {
    let check = state.check_result.as_ref()?;
    Some(state.selected_sha.as_deref().unwrap_or(&check.head_sha))
}

pub fn append_output(state: &mut State, text: &str) {
    let activity = state.activity.get_or_insert_with(Default::default);
    for line in text.lines() {
        activity.output.push(
            line.chars()
                .filter(|ch| !ch.is_control() || *ch == '\t')
                .take(4096)
                .collect(),
        );
    }
    let excess = activity.output.len().saturating_sub(200);
    activity.output.drain(..excess);
}

pub fn apply_progress(state: &mut State, progress: UpdateProgress) -> bool {
    let changed = state.phase.as_ref() != Some(&progress.phase);
    use UpdateProgressDetail as Detail;
    let percent = |done: u64, total: Option<u64>, finished: bool| {
        if finished {
            Some(100)
        } else {
            total
                .filter(|total| *total > 0)
                .map(|total| ((u128::from(done) * 100 / u128::from(total)).min(99)) as u16)
        }
    };
    match progress.detail {
        Detail::Output => {
            append_output(state, &progress.message);
            return false;
        }
        Detail::Download {
            received,
            total,
            finished,
        } => {
            let percent = percent(received, total, finished);
            let size = format!("{:.2} MiB", received as f64 / 1048576.0);
            let label = match percent {
                Some(value) => msg!(
                    "app-settings-progress-download-known",
                    percent = value,
                    size = size
                )
                .into(),
                None => msg!("app-settings-progress-download-unknown", size = size).into(),
            };
            state.activity.get_or_insert_with(Default::default).download =
                Some(Meter { percent, label });
        }
        Detail::Compilation {
            completed,
            total,
            finished,
        } => {
            let percent = percent(completed, total, finished);
            let label = if finished {
                msg!("app-settings-progress-compile-complete").into()
            } else if let Some(total) = total {
                msg!(
                    "app-settings-progress-compile-known",
                    percent = percent.unwrap_or(0),
                    completed = completed,
                    total = total
                )
                .into()
            } else {
                msg!("app-settings-progress-compile-preparing").into()
            };
            state
                .activity
                .get_or_insert_with(Default::default)
                .compilation = Some(Meter { percent, label });
        }
        Detail::Status => {
            if state.activity.is_some() {
                append_output(state, &progress.message);
            }
        }
    }
    state.phase = Some(progress.phase.clone());
    state.status = msg!(match progress.phase {
        UpdatePhase::Checking => "app-settings-progress-phase-checking",
        UpdatePhase::Downloading => "app-settings-progress-phase-downloading",
        UpdatePhase::CheckingToolchain => "app-settings-progress-phase-toolchain",
        UpdatePhase::Compiling => "app-settings-progress-phase-compiling",
        UpdatePhase::Staging => "app-settings-progress-phase-staging",
        UpdatePhase::PreparingReplacement => "app-settings-progress-phase-replacing",
        UpdatePhase::WaitingForRestart => "app-settings-progress-phase-restart",
        UpdatePhase::Failed => "app-settings-progress-phase-failed",
        UpdatePhase::Cancelling => "app-settings-progress-phase-cancelling",
        UpdatePhase::Cancelled => "app-settings-progress-phase-cancelled",
    })
    .into();
    changed
}
fn checked_update_label(result: &UpdateCheckResult) -> Text {
    if result.release.is_some() {
        match result.relation {
            UpdateRelation::Identical => msg!("app-settings-up-to-date"),
            UpdateRelation::Behind { .. } => {
                msg!("app-settings-release-available")
            }
            _ => msg!("app-settings-release-different"),
        }
        .into()
    } else {
        update_relation_label(&result.relation)
    }
}

pub fn update_relation_label(relation: &UpdateRelation) -> Text {
    match relation {
        UpdateRelation::Identical => msg!("app-settings-up-to-date"),
        UpdateRelation::Behind { remote_ahead } => {
            msg!("app-settings-update-behind", count = *remote_ahead)
        }
        UpdateRelation::Ahead { local_ahead } => {
            msg!("app-settings-update-ahead", count = *local_ahead)
        }
        UpdateRelation::Diverged {
            remote_ahead,
            local_ahead,
        } => msg!(
            "app-settings-update-diverged",
            remote = *remote_ahead,
            local = *local_ahead
        ),
        UpdateRelation::Unknown => msg!("app-settings-unknown-commit"),
    }
    .into()
}

pub(super) fn available(build: &Build<'_>) -> bool {
    build.remote.as_ref().is_some_and(|remote| {
        build.dirty
            || if remote.version.is_some() {
                !remote.identical
            } else {
                build.selected != build.revision
            }
    })
}

pub(super) fn page(build: &Build<'_>) -> Update {
    let short = |revision: &str| revision.chars().take(7).collect::<String>();
    let source = matches!(build.channel, Channel::Source | Channel::Beta);
    let available = available(build);
    let revision = build
        .revision
        .map(short)
        .unwrap_or_else(|| msg!("app-settings-unknown").render_current());
    let mut installed = format!("{} ({revision})", build.version);
    let remote = build.remote.as_ref();
    if !source
        && available
        && let Some(remote) = remote
        && let Some(version) = remote.version
    {
        installed = format!("{installed} → {version} ({})", short(remote.revision));
    }
    let mut items = Vec::new();
    if build.channel != Channel::Unsupported {
        let fixed = build.channel == Channel::Source;
        items.push(
            Item::new(
                Field::UpdateMode,
                msg!("app-settings-update-mode").render_current(),
                match build.channel {
                    Channel::Source => msg!("app-settings-update-mode-source").render_current(),
                    Channel::Beta => msg!("app-settings-update-mode-beta").render_current(),
                    _ => msg!("app-settings-update-mode-release").render_current(),
                },
                msg!("app-settings-update-mode-help").render_current(),
                if fixed { Kind::ReadOnly } else { Kind::Action },
            )
            .enabled(fixed || build.admin && !build.busy),
        );
    }
    items.push(Item::new(
        Field::InstalledVersion,
        msg!("app-settings-current-build").render_current(),
        installed,
        "",
        Kind::ReadOnly,
    ));
    if source {
        items.push(Item::new(
            Field::RemoteVersion,
            msg!("app-settings-remote-build").render_current(),
            remote
                .map(|remote| format!("{} @ {}", remote.branch, short(remote.revision)))
                .unwrap_or_else(|| msg!("app-settings-not-checked").render_current()),
            "",
            Kind::ReadOnly,
        ));
    }
    let release = remote.is_some_and(|remote| remote.version.is_some());
    let action = (source || available && release).then(|| {
        Item::new(
            Field::StartUpdate,
            if source {
                msg!("app-settings-build-selected").render_current()
            } else {
                msg!("app-settings-start-update").render_current()
            },
            "",
            "",
            Kind::Action,
        )
        .enabled(build.supported && build.admin && available && !build.busy)
    });
    let confirmation = build.confirmed.zip(remote).map(|(sha, remote)| {
        let replace = build.dirty || !remote.behind || sha != remote.revision;
        Confirmation {
            title: if replace {
                msg!("app-settings-replace-github").render_current()
            } else {
                msg!("app-settings-install-update").render_current()
            },
            message: if release {
                msg!("app-settings-release-install-body").render_current()
            } else {
                msg!("app-settings-build-selected-body", sha = sha.to_owned()).render_current()
            },
            accept: msg!("app-settings-confirm").render_current(),
        }
    });
    let history = source.then(|| UpdateHistory {
        rows: build
            .git_tree
            .and_then(|tree| tree.as_ref().ok())
            .cloned()
            .unwrap_or_default(),
        selected: build.selected.map(str::to_owned),
        unavailable: match build.git_tree {
            Some(Err(reason)) => {
                Some(msg!("app-settings-git-tree-unavailable", reason = reason.clone()).into())
            }
            _ => None,
        },
        selection_enabled: !build.busy,
    });
    Update {
        groups: vec![Group::new("", items)],
        history,
        action,
        confirmation,
    }
}

pub const RULES: UpdateRules = UpdateRules {
    new_state,
    select_build,
    selected_build,
    busy,
    next_mode,
    begin_check,
    checked,
    request_install,
    cancel_confirmation,
    take_confirmed,
    downloading,
    cancelling,
    cancelled,
    prepared,
    restarting,
    failed,
    apply_progress,
    update_relation_label,
};
