use tundra_sdk::{
    Text, msg,
    settings::{BrowserField, Field, Group, Item, Kind},
    web::{Engine, Progress, Request, Status},
};

pub(super) fn request(field: BrowserField, status: &Status) -> Request {
    match field {
        BrowserField::SearchEngine => {
            unreachable!("the provider picker submits its selected value")
        }
        BrowserField::RestoreTabs => Request::SetRestoreTabs(!status.restore_tabs),
        BrowserField::ClearSites => Request::ClearSites,
        BrowserField::DeleteData => Request::DeleteData,
        BrowserField::Install => Request::Install,
        BrowserField::Check => Request::Check,
        BrowserField::Restart => Request::Restart,
        BrowserField::Rollback => Request::Rollback,
        BrowserField::Uninstall => Request::Uninstall,
        BrowserField::CancelJob => Request::CancelJob,
    }
}

pub(super) fn confirmation(status: &Status, request: Request) -> Option<Text> {
    Some(
        match request {
            Request::ClearSites => msg!("app-settings-browser-clear-site-prompt"),
            Request::DeleteData => msg!("app-settings-browser-delete-data-prompt"),
            Request::Uninstall => msg!("app-settings-browser-uninstall-prompt"),
            Request::Install | Request::Rollback | Request::Restart if status.engine.running => {
                msg!("app-settings-browser-restart-prompt")
            }
            _ => return None,
        }
        .into(),
    )
}

pub(super) fn status(state: &Status) -> Text {
    let engine = &state.engine;
    if let Some(error) = &state.error {
        return error.clone().into();
    }
    if engine.busy {
        return progress(engine).into();
    }
    if engine.damaged {
        return if engine.can_reinstall {
            msg!("app-settings-browser-engine-repair").into()
        } else {
            msg!("app-settings-browser-engine-replace").into()
        };
    }
    if let Some(available) = &engine.available {
        if engine.installed.as_ref() == Some(available) {
            return msg!("app-settings-browser-latest").into();
        }
        return format!(
            "{}  {available}",
            msg!("app-settings-browser-available").render_current()
        )
        .into();
    }
    msg!("app-settings-browser-source").into()
}

fn progress(engine: &Engine) -> String {
    match engine.progress {
        Some(Progress::Checking) => msg!("app-settings-browser-checking").render_current(),
        Some(Progress::Downloading { downloaded, total }) => format!(
            "{}  {} / {}",
            msg!("app-settings-browser-downloading").render_current(),
            bytes(downloaded),
            bytes(total)
        ),
        Some(Progress::Verifying) => msg!("app-settings-browser-verifying").render_current(),
        Some(Progress::Extracting) => msg!("app-settings-browser-extracting").render_current(),
        None => msg!("app-settings-browser-busy").render_current(),
    }
}

fn bytes(n: u64) -> String {
    if n >= 1 << 20 {
        format!("{:.1} MiB", n as f64 / 1048576.)
    } else if n >= 1024 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}

pub(super) fn groups(state: &Status) -> Vec<Group> {
    let search = Item::new(
        Field::Browser(BrowserField::SearchEngine),
        msg!("app-settings-browser-search-engine").render_current(),
        state.provider.name(),
        msg!("app-settings-browser-search-help").render_current(),
        Kind::Picker,
    );
    let restore = Item::new(
        Field::Browser(BrowserField::RestoreTabs),
        msg!("app-settings-browser-restore-tabs").render_current(),
        if state.restore_tabs {
            msg!("app-settings-on").render_current()
        } else {
            msg!("app-settings-off").render_current()
        },
        msg!("app-settings-browser-restore-tabs-help").render_current(),
        Kind::Toggle,
    )
    .checked(state.restore_tabs);
    let mut engine = Vec::new();
    for action in [
        BrowserField::Install,
        BrowserField::Check,
        BrowserField::Restart,
        BrowserField::Rollback,
        BrowserField::Uninstall,
        BrowserField::CancelJob,
    ] {
        if !state.engine.permits(request(action, state)) {
            continue;
        }
        let label = match action {
            BrowserField::Install
                if state.engine.damaged || state.engine.installed == state.engine.available =>
            {
                msg!("app-settings-browser-reinstall").render_current()
            }
            BrowserField::Install if state.engine.installed.is_some() => {
                msg!("app-settings-browser-update").render_current()
            }
            BrowserField::Install => msg!("app-settings-browser-install").render_current(),
            BrowserField::Check => msg!("app-settings-browser-check").render_current(),
            BrowserField::Restart => msg!("app-settings-browser-restart").render_current(),
            BrowserField::Rollback => msg!("app-settings-browser-rollback").render_current(),
            BrowserField::Uninstall => msg!("app-settings-browser-uninstall").render_current(),
            BrowserField::CancelJob => msg!("app-settings-browser-cancel").render_current(),
            _ => unreachable!(),
        };
        let description = match action {
            BrowserField::CancelJob => progress(&state.engine),
            BrowserField::Install => state
                .engine
                .available
                .as_ref()
                .map(|r| {
                    format!(
                        "{}  {}",
                        msg!("app-settings-browser-available").render_current(),
                        r
                    )
                })
                .unwrap_or_default(),
            BrowserField::Uninstall => msg!("app-settings-browser-keep-data").render_current(),
            BrowserField::Rollback => msg!("app-settings-browser-rollback-help").render_current(),
            BrowserField::Restart => msg!("app-settings-browser-restart-help").render_current(),
            _ => msg!("app-settings-browser-source").render_current(),
        };
        let subject = match action {
            BrowserField::Uninstall => msg!("app-settings-browser-engine-files").render_current(),
            BrowserField::Rollback => msg!("app-settings-browser-engine-backup").render_current(),
            BrowserField::Restart => msg!("app-settings-browser-engine-session").render_current(),
            BrowserField::Check => msg!("app-settings-browser-engine-channel").render_current(),
            BrowserField::CancelJob => msg!("app-settings-browser-busy").render_current(),
            _ => description.clone(),
        };
        engine.push(Item::new(
            Field::Browser(action),
            subject,
            label,
            description,
            Kind::Action,
        ));
    }
    let title = match &state.engine.installed {
        Some(version) => format!(
            "{}  ·  {version}",
            msg!("app-settings-browser-engine").render_current()
        ),
        None => msg!("app-settings-browser-engine").render_current(),
    };
    vec![
        Group::new(
            msg!("app-settings-browser-general").render_current(),
            vec![search, restore],
        ),
        Group::new(title, engine),
        Group::new(
            msg!("app-settings-browser-privacy").render_current(),
            vec![
                Item::new(
                    Field::Browser(BrowserField::ClearSites),
                    msg!("app-settings-browser-clear-site").render_current(),
                    msg!("app-settings-browser-clear").render_current(),
                    msg!("app-settings-browser-sites-help").render_current(),
                    Kind::Action,
                )
                .enabled(state.engine.permits(Request::ClearSites)),
                Item::new(
                    Field::Browser(BrowserField::DeleteData),
                    msg!("app-settings-browser-delete-data").render_current(),
                    msg!("app-settings-browser-delete").render_current(),
                    msg!("app-settings-browser-delete-help").render_current(),
                    Kind::Action,
                ),
            ],
        ),
    ]
}
