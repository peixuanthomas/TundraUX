mod documents;
mod playback;
mod services;

use super::Outcome;
use tundra_sdk::{Choice, Selection, associations, grid, help, msg, wizard};

pub(super) struct Demo {
    pub id: &'static str,
    pub group: &'static str,
    pub api: &'static str,
    pub run: fn(bool) -> Outcome,
}

impl Demo {
    pub fn name(&self) -> String {
        msg!(format!("app-example-{}", self.id)).render_current()
    }

    pub fn description(&self) -> String {
        msg!(format!("app-example-{}-help", self.id)).render_current()
    }

    pub fn input(&self, alternate: bool) -> String {
        let key = if alternate { "alternate" } else { "default" };
        msg!(format!("app-example-{}-{key}", self.id)).render_current()
    }

    pub fn choice(&self) -> Choice {
        Choice {
            title: msg!("app-example-choose", demo = self.name()).into(),
            items: vec![
                ("default".into(), self.input(false)),
                ("alternate".into(), self.input(true)),
            ],
        }
    }
}

const fn demo(
    id: &'static str,
    group: &'static str,
    api: &'static str,
    run: fn(bool) -> Outcome,
) -> Demo {
    Demo {
        id,
        group,
        api,
        run,
    }
}

pub(super) const DEMOS: &[Demo] = &[
    demo("list", "interface", "Selection::choose_range", selection),
    demo(
        "grid",
        "interface",
        "grid::ShortcutDefaults::resolve",
        shortcuts,
    ),
    demo(
        "launcher",
        "interface",
        "Launch::can_add_to_launcher · list::Effect::AddLauncherCommand",
        launcher,
    ),
    demo("help", "interface", "help::bind · Help::bindings", binding),
    demo(
        "wizard",
        "interface",
        "wizard::Page::permits",
        wizard_choice,
    ),
    demo(
        "settings",
        "interface",
        "associations::normalize_extension",
        extension,
    ),
    demo(
        "open-config",
        "interface",
        "settings::Field::OpenConfigFile · settings::Item::enabled",
        services::open_config,
    ),
    demo(
        "form",
        "interface",
        "management::Wizard · wizard::setup_timezone_options",
        services::form,
    ),
    demo(
        "access",
        "interface",
        "settings::forms::PickerAccess · settings::system_time::Change",
        services::access,
    ),
    demo(
        "picker",
        "documents",
        "files::PickMode · media::Player::enabled",
        documents::picker,
    ),
    demo(
        "files",
        "documents",
        "files::valid_child_name",
        documents::filename,
    ),
    demo(
        "associations",
        "documents",
        "associations::FileHandler · associations::match_extension",
        documents::associations,
    ),
    demo(
        "archive",
        "documents",
        "files::archive::ArchiveFormat",
        documents::archive,
    ),
    demo(
        "transfer",
        "documents",
        "files::Selected · ExplorerQuickLocation · properties::Attributes",
        documents::transfer,
    ),
    demo(
        "document",
        "documents",
        "document::Session::request_close",
        documents::close,
    ),
    demo(
        "editing",
        "documents",
        "document::Snapshot::allows · commands::EditorMenuAction",
        documents::editing,
    ),
    demo(
        "search",
        "documents",
        "document::search::Preview::current",
        documents::search,
    ),
    demo(
        "text",
        "documents",
        "document::dialog::Change · text::TextEncoding",
        documents::text,
    ),
    demo(
        "cursor",
        "documents",
        "document::cursor::Preferences::normalized",
        documents::cursor,
    ),
    demo(
        "script",
        "documents",
        "document::script::ScriptHeader · ScriptSources",
        documents::script,
    ),
    demo(
        "breakpoint",
        "documents",
        "document::text::SourceLineChange::remap_line",
        documents::breakpoint,
    ),
    demo(
        "config",
        "documents",
        "document::config::ConfigDraft",
        documents::config,
    ),
    demo(
        "recovery",
        "documents",
        "document::recovery::Schedule",
        documents::recovery,
    ),
    demo(
        "clock",
        "services",
        "clock::Entry · TIME_LIMITS",
        services::alarm,
    ),
    demo(
        "management",
        "services",
        "management::Page::unavailable",
        services::management,
    ),
    demo(
        "logs",
        "services",
        "logs::ServiceLink · Filters",
        services::logs,
    ),
    demo(
        "dashboard",
        "services",
        "dashboard::SystemStatusDashboardConfig",
        services::layout,
    ),
    demo(
        "metrics",
        "services",
        "dashboard::metrics::Process",
        services::metrics,
    ),
    demo(
        "diagnostics",
        "services",
        "dashboard::diagnostics::Jobs · report::Check",
        services::diagnostics,
    ),
    demo(
        "system",
        "services",
        "SystemRequest::Execute · ServiceResult · list::Effect::Cancel",
        services::install,
    ),
    demo(
        "install",
        "services",
        "install::UpdateCheckResult::for_selected_build",
        services::revision,
    ),
    demo(
        "progress",
        "services",
        "install::Progress · settings::update::Meter",
        services::progress,
    ),
    demo(
        "terminal",
        "services",
        "terminal::Status · Effect",
        services::terminal,
    ),
    demo(
        "media",
        "playback",
        "media::Player::replace · Control::Seek",
        playback::seek,
    ),
    demo(
        "output",
        "playback",
        "media::Player::cursor · Control::Device",
        playback::output,
    ),
    demo(
        "video",
        "playback",
        "document::video::Playback::output_volume",
        playback::video,
    ),
    demo(
        "web",
        "playback",
        "web::web_url · search_url",
        playback::url,
    ),
    demo(
        "tabs",
        "playback",
        "web::Library::limit_records",
        playback::tabs,
    ),
    demo(
        "download",
        "playback",
        "web::Transfer::can_choose_path",
        playback::download,
    ),
    demo(
        "engine",
        "playback",
        "web::Engine::permits",
        playback::engine,
    ),
];

fn selection(additive: bool) -> Outcome {
    let mut selected = Selection::default();
    selected.choose("A".into(), None, true);
    selected.choose_range("D".into(), vec!["C".into(), "D".into()], additive);
    let ids = selected.batch.unwrap().into_iter().collect::<Vec<_>>();
    Ok(msg!(
        "app-example-list-result",
        ids = ids.join(", "),
        count = ids.len()
    )
    .into())
}

fn shortcuts(remove: bool) -> Outcome {
    let defaults = grid::ShortcutDefaults {
        initial: &["launcher", "editor"],
        required: "launcher",
    };
    let saved = vec!["editor".into(), "editor".into()];
    let keys = defaults.resolve(Some(saved));
    let Some(grid::Effect::SaveShortcuts(next)) =
        grid::change_shortcut(&keys, "clock".into(), !remove)
    else {
        return Ok(msg!("app-example-grid-unchanged", ids = keys.join(", ")).into());
    };
    Ok(msg!("app-example-grid-result", ids = next.join(", ")).into())
}

fn launcher(restricted: bool) -> Outcome {
    use tundra_sdk::{Launch, list::Effect};
    let launch = Launch {
        can_add_to_launcher: !restricted,
    };
    // Inspect the proposed command locally so the host never saves it.
    let proposal = launch
        .can_add_to_launcher
        .then(|| Effect::<()>::AddLauncherCommand {
            name: "demo-kit".into(),
            command: "demo-kit --preview".into(),
        });
    match proposal {
        Some(Effect::AddLauncherCommand { name, command }) => Ok(msg!(
            "app-example-launcher-result",
            name = name,
            command = command
        )
        .into()),
        _ => Err(msg!("app-example-launcher-denied").into()),
    }
}

fn binding(primary: bool) -> Outcome {
    let key = if primary {
        help::Key::Primary('r')
    } else {
        help::Key::function(5)
    };
    let row = help::bind("run", &[key], msg!("app-example-run"));
    let help = help::Help::new(
        msg!("app-example-name"),
        vec![help::group(msg!("app-example-help"), vec![row])],
    );
    let binding = &help.bindings()[0];
    Ok(msg!(
        "app-example-help-result",
        key = binding.keys[0].label(),
        id = binding.id
    )
    .into())
}

fn wizard_choice(locked: bool) -> Outcome {
    let mut page = wizard::Page::new(
        "demo",
        msg!("app-example-name"),
        "icons",
        msg!("app-example-wizard"),
    );
    page.fields.push(wizard::Field {
        id: "icons",
        label: msg!("app-example-wizard").into(),
        kind: wizard::FieldKind::List,
        choices: vec![wizard::Choice {
            value: "image".into(),
            automation_id: "example.image".into(),
            label: msg!("app-example-wizard-default").into(),
            enabled: !locked,
        }],
        selected: None,
        note: None,
    });
    if page.permits(&wizard::Event::Choose {
        field: "icons",
        value: "image".into(),
    }) {
        Ok(msg!("app-example-wizard-allowed").into())
    } else {
        Err(msg!("app-example-wizard-locked").into())
    }
}

fn extension(invalid: bool) -> Outcome {
    let input = if invalid { "a..b" } else { " .MD " };
    associations::normalize_extension(input)
        .map(|value| msg!("app-example-settings-result", value = value).into())
        .ok_or_else(|| msg!("app-example-settings-invalid").into())
}
