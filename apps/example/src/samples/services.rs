use super::Outcome;
use tundra_sdk::{
    Command, PackageOperation, Record, ServiceResult, SystemRequest, clock, dashboard, install,
    logs, management, msg, settings, terminal,
};

pub(super) fn form(missing: bool) -> Outcome {
    let mut wizard = management::Wizard {
        fields: vec![management::Field {
            id: "zone".into(),
            label: "app-example-form",
            control: management::Control::Choice,
            choices: tundra_sdk::wizard::setup_timezone_options()
                .into_iter()
                .map(|zone| zone.id)
                .collect(),
            required: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    if !missing {
        wizard.values.insert("zone".into(), "Asia/Shanghai".into());
    }
    let field = &wizard.fields[0];
    let value = wizard.get(&field.id);
    if field.required && !field.choices.contains(&value) {
        return Err(msg!("app-example-form-required").into());
    }
    Ok(msg!("app-example-form-result", zone = value).into())
}

pub(super) fn open_config(personal: bool) -> Outcome {
    use settings::{Field, Item, Kind};
    let action = Item::new(
        Field::OpenConfigFile,
        msg!("app-example-open-config").render_current(),
        "config.toml",
        msg!("app-example-open-config-help").render_current(),
        Kind::Action,
    )
    .enabled(!personal);
    if !action.enabled {
        return Err(msg!("app-example-open-config-locked").into());
    }
    Ok(msg!("app-example-open-config-preview", file = action.value).into())
}

pub(super) fn access(personal: bool) -> Outcome {
    use settings::{forms::PickerAccess, system_time::Change};
    let access = if personal {
        PickerAccess::Personal
    } else {
        PickerAccess::Global
    };
    let change = Change::ToggleAutomatic;
    match (access, change) {
        (PickerAccess::Global, Change::ToggleAutomatic) => {
            Ok(msg!("app-example-access-global").into())
        }
        _ => Err(msg!("app-example-access-personal").into()),
    }
}

pub(super) fn alarm(invalid: bool) -> Outcome {
    let time = [if invalid { 24 } else { 7 }, 30, 0];
    if time.iter().zip(clock::TIME_LIMITS).any(|(&n, max)| n > max) {
        return Err(msg!("app-example-clock-invalid", max = clock::TIME_LIMITS[0]).into());
    }
    let [h, m, s] = time;
    let alarm = clock::Entry {
        id: 1,
        kind: clock::Kind::Alarm,
        time: format!("{h:02}:{m:02}:{s:02}"),
        strong: false,
        snoozed: false,
    };
    Ok(msg!("app-example-clock-result", time = alarm.time).into())
}

pub(super) fn management(revoked: bool) -> Outcome {
    const ACTIONS: &[management::Action] =
        &[management::Action::new("restart", "app-example-management-default").batch()];
    let mut records = management::Records::default();
    for id in ["alpha", "beta"] {
        records.rows.push(Record {
            id: id.into(),
            ..Default::default()
        });
        if !revoked || id != "beta" {
            records.actions.insert(
                id.into(),
                vec![Command::new(
                    "restart",
                    msg!("app-example-management-default"),
                )],
            );
        }
    }
    let mut state = management::State::default();
    state.update(management::Event::Loaded {
        records: records.into(),
        fallback: 0,
    });
    state.update(management::Event::Range {
        id: "beta".into(),
        records: vec!["alpha".into(), "beta".into()],
        additive: false,
    });
    let mut page = management::Page::new("demo", msg!("app-example-management"), &state);
    page.actions = ACTIONS;
    if page.unavailable(&management::Event::Submit("restart".into())) {
        Err(msg!("app-example-management-blocked").into())
    } else {
        Ok(msg!("app-example-management-result").into())
    }
}

pub(super) fn logs(only_errors: bool) -> Outcome {
    let link = logs::ServiceLink {
        unit: "demo.service".into(),
        scope: "user".into(),
        ..Default::default()
    };
    let filters = logs::Filters {
        unit: Some(link.unit.clone()),
        scope: Some(link.scope),
        minimum: only_errors.then_some(logs::Level::Error),
        ..Default::default()
    };
    let records = [
        ("demo.service", logs::Level::Info),
        ("sync.service", logs::Level::Error),
        ("demo.service", logs::Level::Error),
    ];
    let count = records
        .iter()
        .filter(|(unit, level)| {
            filters.unit.as_deref() == Some(*unit) && filters.minimum.is_none_or(|v| v == *level)
        })
        .count();
    Ok(msg!("app-example-logs-result", unit = link.unit, count = count).into())
}

pub(super) fn layout(narrow: bool) -> Outcome {
    use dashboard::{
        DashboardProfile, Metric, SystemStatusDashboardConfig, SystemStatusWidgetSize,
    };
    let profile = if narrow {
        DashboardProfile::Narrow
    } else {
        DashboardProfile::Wide
    };
    let mut layout = SystemStatusDashboardConfig::default();
    layout.resize_widget(profile, Metric::Cpu, SystemStatusWidgetSize::Wide);
    let cpu = layout.placement(profile, Metric::Cpu).unwrap();
    Ok(msg!(
        "app-example-dashboard-result",
        columns = profile.columns(),
        x = cpu.column,
        y = cpu.row,
        width = cpu.size.columns()
    )
    .into())
}

pub(super) fn metrics(memory: bool) -> Outcome {
    use dashboard::metrics::Process;
    let mut rows = [
        Process {
            pid: 1,
            name: "alpha",
            cpu_percent: 50.0,
            memory_bytes: 4096,
        },
        Process {
            pid: 2,
            name: "beta",
            cpu_percent: 10.0,
            memory_bytes: 8192,
        },
    ];
    if memory {
        rows.sort_by_key(|p| std::cmp::Reverse(p.memory_bytes));
    } else {
        rows.sort_by(|a, b| b.cpu_percent.total_cmp(&a.cpu_percent));
    }
    let top = rows[0];
    Ok(msg!(
        "app-example-metrics-result",
        name = top.name,
        cpu = top.cpu_percent.to_string(),
        size = tundra_sdk::files::format_bytes(top.memory_bytes)
    )
    .into())
}

pub(super) fn diagnostics(busy: bool) -> Outcome {
    use dashboard::{
        CheckStatus,
        diagnostics::Jobs,
        report::{Category, Check},
    };
    let jobs = Jobs {
        busy,
        ..Default::default()
    };
    if jobs.busy() {
        return Err(msg!("app-example-diagnostics-busy").into());
    }
    let check = Check {
        category: Category::Storage,
        status: CheckStatus::Pass,
        status_label: "app-example-diagnostics-pass",
        label: "demo",
        detail: None,
    };
    Ok(msg!(
        "app-example-diagnostics-result",
        name = check.label,
        status = msg!(check.status_label)
    )
    .into())
}

pub(super) fn install(deny: bool) -> Outcome {
    let request = SystemRequest::Execute {
        list: 1,
        operation: PackageOperation::Install,
        targets: vec!["demo-kit".into()],
    };
    let result = match request {
        SystemRequest::Execute { targets, .. } if !deny => {
            ServiceResult::Completed(msg!("app-example-system-result", name = &targets[0]).into())
        }
        _ => ServiceResult::Denied(msg!("app-example-system-denied").into()),
    };
    match result {
        ServiceResult::Completed(text) => Ok(text),
        ServiceResult::Denied(reason) => Err(reason),
        _ => unreachable!(),
    }
}

pub(super) fn revision(stale: bool) -> Outcome {
    use install::{UpdateCheckResult, UpdateGitCommit, UpdateGitRow, UpdateRelation};
    let check = UpdateCheckResult {
        release: None,
        default_branch: "main".into(),
        head_sha: "ab12cd3".into(),
        relation: UpdateRelation::Behind { remote_ahead: 2 },
        commits: vec![],
        git_tree: Some(Ok(vec![UpdateGitRow {
            graph: "*".into(),
            commit: Some(UpdateGitCommit {
                sha: "bc34ef5".into(),
                branches: String::new(),
                subject: String::new(),
            }),
        }]
        .into())),
    };
    let sha = if stale { "fffffff" } else { "bc34ef5" };
    check
        .for_selected_build(sha)
        .map(|target| msg!("app-example-install-result", sha = target.head_sha).into())
        .ok_or_else(|| msg!("app-example-install-missing", sha = sha).into())
}

pub(super) fn progress(unknown: bool) -> Outcome {
    let progress = install::Progress {
        phase: install::Phase::Downloading,
        downloaded: 512,
        total: if unknown { 0 } else { 2048 },
    };
    let meter = settings::update::Meter {
        percent: (progress.downloaded * 100)
            .checked_div(progress.total)
            .map(|n| n as u16),
        label: msg!("app-example-progress-bytes", bytes = progress.downloaded).into(),
    };
    Ok(match meter.percent {
        Some(value) => msg!(
            "app-example-progress-result",
            label = meter.label,
            percent = value
        )
        .into(),
        None => meter.label,
    })
}

pub(super) fn terminal(failed: bool) -> Outcome {
    let code = if failed { 2 } else { 0 };
    let status = terminal::Status::Exited(code);
    let primary = if status == terminal::Status::Exited(0) {
        terminal::Effect::Return
    } else {
        terminal::Effect::Restart
    };
    match primary {
        terminal::Effect::Return => Ok(msg!("app-example-terminal-return").into()),
        terminal::Effect::Restart => Err(msg!("app-example-terminal-retry", code = code).into()),
    }
}
