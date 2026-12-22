use tundra_sdk::{
    Text,
    help::Key,
    install::{
        UpdateCheckResult, UpdatePhase, UpdateProgress, UpdateProgressDetail, UpdateRelation,
    },
    msg,
    settings::*,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meter {
    pub percent: Option<u16>,
    pub label: Text,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Activity {
    pub download: Option<Meter>,
    pub compilation: Option<Meter>,
    pub output: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub mode: LinuxUpdateMode,
    pub activity: Option<Activity>,
    pub check_result: Option<UpdateCheckResult>,
    pub git_selected: Option<usize>,
    pub git_offset: usize,
    pub phase: Option<UpdatePhase>,
    pub status: Text,
    pub error: Option<Text>,
    pub confirmed_sha: Option<String>,
    pub confirm_selected: bool,
    pub busy: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            mode: LinuxUpdateMode::default(),
            activity: None,
            check_result: None,
            git_selected: None,
            git_offset: 0,
            phase: None,
            status: msg!("app-settings-not-checked").into(),
            error: None,
            confirmed_sha: None,
            confirm_selected: true,
            busy: false,
        }
    }
}

impl State {
    pub fn graph_focused(&self) -> bool {
        self.git_selected
            .zip(self.check_result.as_ref())
            .is_some_and(|(selected, check)| selected < check.git_rows().len())
    }

    pub fn graph_target(&self, key: Key, capacity: usize) -> Option<usize> {
        let rows = self.check_result.as_ref()?.git_rows();
        let index = self.git_selected.filter(|index| *index < rows.len())?;
        let first = || rows.iter().position(|row| row.commit.is_some());
        let last = || rows.iter().rposition(|row| row.commit.is_some());
        match key {
            Key::Up => rows[..index].iter().rposition(|row| row.commit.is_some()),
            Key::Down => rows[index + 1..]
                .iter()
                .position(|row| row.commit.is_some())
                .map(|next| index + 1 + next),
            Key::Home => first(),
            Key::End => last(),
            Key::PageUp => rows[..=index.saturating_sub(capacity)]
                .iter()
                .rposition(|row| row.commit.is_some())
                .or_else(first),
            Key::PageDown => {
                let start = index.saturating_add(capacity).min(rows.len() - 1);
                rows[start..]
                    .iter()
                    .position(|row| row.commit.is_some())
                    .map(|next| start + next)
                    .or_else(last)
            }
            _ => None,
        }
    }

    pub fn busy(&self) -> bool {
        self.busy || self.phase == Some(UpdatePhase::WaitingForRestart)
    }

    pub fn next_mode(mode: LinuxUpdateMode) -> LinuxUpdateMode {
        match mode {
            LinuxUpdateMode::Release => LinuxUpdateMode::Beta,
            LinuxUpdateMode::Beta => LinuxUpdateMode::Release,
        }
    }

    pub fn begin_check(&mut self, supported: bool, worker_busy: bool) -> bool {
        self.confirmed_sha = None;
        if !supported {
            self.status = msg!("app-settings-update-unsupported").into();
            self.phase = None;
            return false;
        }
        if self.busy || worker_busy {
            self.status = msg!("app-settings-update-running").into();
            return false;
        }
        self.error = None;
        self.activity = None;
        self.check_result = None;
        self.git_selected = None;
        self.git_offset = 0;
        self.busy = true;
        self.phase = Some(UpdatePhase::Checking);
        self.status = msg!("app-settings-checking-github").into();
        true
    }

    pub fn checked(&mut self, result: UpdateCheckResult) {
        self.busy = false;
        self.phase = None;
        self.error = None;
        self.status = checked_update_label(&result);
        self.git_selected = result.git_rows().iter().position(|row| {
            row.commit
                .as_ref()
                .is_some_and(|commit| commit.sha == result.head_sha)
        });
        self.check_result = Some(result);
    }

    pub fn request_install(
        &mut self,
        worker_busy: bool,
        supported: bool,
        admin: bool,
        available: bool,
    ) -> Result<bool, Text> {
        if self.busy() || worker_busy {
            self.status = msg!("app-settings-update-wait").into();
            return Ok(false);
        }
        if !supported {
            return Err(msg!("app-settings-update-unsupported").into());
        }
        if !admin {
            return Err(msg!("app-settings-update-admin-required").into());
        }
        let Some(sha) = self.selected_build() else {
            return Err(msg!("app-settings-update-check-first").into());
        };
        if !available {
            self.status = msg!("app-settings-update-current-build").into();
            return Ok(false);
        }
        self.confirmed_sha = Some(sha.to_owned());
        self.confirm_selected = true;
        Ok(true)
    }

    pub fn cancel_confirmation(&mut self) {
        self.confirmed_sha = None;
        self.confirm_selected = true;
        self.status = msg!("app-settings-update-cancelled").into();
    }

    pub fn take_confirmed(&mut self, admin: bool) -> Result<Option<UpdateCheckResult>, Text> {
        let Some(sha) = self.confirmed_sha.take() else {
            return Ok(None);
        };
        if !admin {
            return Err(msg!("app-settings-update-admin-required").into());
        }
        let check = self
            .check_result
            .as_ref()
            .and_then(|check| check.for_selected_build(&sha))
            .ok_or_else(|| Text::from(msg!("app-settings-update-check-expired")))?;
        Ok(Some(check))
    }

    pub fn downloading(&mut self) {
        self.busy = true;
        self.error = None;
        self.activity = Some(Activity::default());
        self.phase = Some(UpdatePhase::Downloading);
        self.status = msg!("app-settings-update-downloading").into();
    }

    pub fn cancelling(&mut self) {
        self.error = None;
        self.confirmed_sha = None;
        self.busy = true;
        self.phase = Some(UpdatePhase::Cancelling);
        self.status = msg!("app-settings-update-cancelling").into();
    }

    pub fn cancelled(&mut self) {
        self.busy = false;
        self.phase = Some(UpdatePhase::Cancelled);
        self.error = None;
        self.status = msg!("app-settings-update-cancelled").into();
    }

    pub fn prepared(&mut self) {
        self.busy = false;
        self.phase = Some(UpdatePhase::WaitingForRestart);
        self.status = msg!("app-settings-progress-phase-restart").into();
    }

    pub fn restarting(&mut self) {
        self.status = msg!("app-settings-update-restarting").into();
    }

    pub fn failed(&mut self, message: Text) {
        // Keep the original diagnostic even after the language changes.
        let diagnostic = match &message {
            Text::Raw(raw) => raw.clone(),
            Text::Message(message) => format!("{} {:?}", message.id, message.args),
        };
        self.busy = false;
        self.phase = Some(UpdatePhase::Failed);
        self.status = msg!("app-settings-update-failed", reason = message.clone()).into();
        self.error = Some(message);
        self.append_output(&format!("ERROR: {diagnostic}"));
    }

    pub fn selected_build(&self) -> Option<&str> {
        let check = self.check_result.as_ref()?;
        Some(
            self.git_selected
                .and_then(|index| check.git_rows().get(index))
                .and_then(|row| row.commit.as_ref())
                .map_or(check.head_sha.as_str(), |commit| commit.sha.as_str()),
        )
    }

    pub fn append_output(&mut self, text: &str) {
        let activity = self.activity.get_or_insert_with(Default::default);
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

    pub fn apply_progress(&mut self, progress: UpdateProgress) -> bool {
        let changed = self.phase.as_ref() != Some(&progress.phase);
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
                self.append_output(&progress.message);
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
                self.activity.get_or_insert_with(Default::default).download =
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
                self.activity
                    .get_or_insert_with(Default::default)
                    .compilation = Some(Meter { percent, label });
            }
            Detail::Status => {
                if self.activity.is_some() {
                    self.append_output(&progress.message);
                }
            }
        }
        self.phase = Some(progress.phase.clone());
        self.status = msg!(match progress.phase {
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
    Update {
        groups: vec![Group::new("", items)],
        source,
        action,
        confirmation,
    }
}
