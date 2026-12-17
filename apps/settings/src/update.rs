use tundra_sdk::{msg, settings::*};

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
