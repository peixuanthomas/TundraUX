use super::*;
use crate::session::*;

pub(super) fn launch_locked(field: ui::SettingsField) -> bool {
    use ui::SettingsField::*;
    storage::fields::locked(match field {
        ColorScheme => "appearance.color_scheme",
        Theme => "appearance.icon_display_mode",
        CommandLineShell => "command_line.shell",
        LauncherShell => "command_line.launcher_shell",
        AutoAdmin => "auto_admin",
        AutomationEnabled => "automation.enabled",
        ScreenTimeout => "screen_timeout_seconds",
        TopBarStatusAlignment => "top_bar.status_alignment",
        TopBarHelp => "top_bar.show_help",
        TopBarTime => "top_bar.show_time",
        TopBarEsc => "top_bar.show_esc",
        BorderShape => "appearance.border_shape",
        BorderColor => "appearance.border_color",
        AccentColor => "appearance.accent_color",
        ColorMode => "appearance.color_mode",
        MotionPreference => "appearance.motion_preference",
        AnimationSpeed | ResetAnimationSpeed => "appearance.animation_speed_percent",
        PageAcceleration | PageCruise | PageDeceleration => "appearance.animation_timings.page",
        DialogAcceleration | DialogCruise | DialogDeceleration => {
            "appearance.animation_timings.dialog"
        }
        MenuAcceleration | MenuCruise | MenuDeceleration => "appearance.animation_timings.menu",
        Language => "language",
        Timezone => "timezone",
        TimeSyncSource => "time_sync.source",
        TimeSyncServer => "time_sync.server_url",
        WeatherLocation => "weather_location",
        SystemLowAvailable => "system_status.low_available_gib",
        SystemLowPercentage => "system_status.low_percentage",
        SystemCriticalAvailable => "system_status.critical_available_gib",
        SystemCriticalPercentage => "system_status.critical_percentage",
        ExplorerOpenExtensions => "editor.explorer_open_extensions",
        CursorAcceleration => "editor.cursor_acceleration_enabled",
        CursorDelay => "editor.cursor_acceleration_delay_ms",
        CursorRamp => "editor.cursor_acceleration_ramp_ms",
        CursorHorizontalStep => "editor.cursor_horizontal_max_step",
        CursorVerticalStep => "editor.cursor_vertical_max_step",
        UpdateMode => "linux_update_mode",
        ReopenLastDirectory => "explorer.reopen_last_directory",
        ShowHidden => "explorer.show_hidden",
        ShowSystem => "explorer.show_system",
        ShowExtensions => "explorer.show_extensions",
        FoldersFirst => "explorer.folders_first",
        ShowSidebar => "explorer.show_sidebar",
        CaseSensitiveSort => "explorer.case_sensitive_sort",
        SizeFormat => "explorer.size_format",
        DateZone => "explorer.date_zone",
        SortField => "explorer.sort_field",
        SortDirection => "explorer.sort_direction",
        ConfirmDelete => "explorer.confirm_delete",
        ConfirmNameConflicts => "explorer.confirm_name_conflicts",
        _ => return false,
    })
}

impl ShellSession {
    pub(in crate::session) fn notify_settings_selection(&mut self) {
        let _language = i18n::enter_snapshot(self.language.clone());
        let Some(model) = self.to_settings_view_model() else {
            return;
        };
        let category = model.selected_category;
        let item = model
            .cards
            .iter()
            .flat_map(|card| &card.items)
            .find(|item| item.field == model.selected_field);
        if let Some(reason) = item.and_then(|item| item.unavailable_reason.as_ref()) {
            self.notify_status(reason.clone());
        } else if category == ui::SettingsCategory::Applications
            && model.selected_application == ui::SettingsApplication::Browser
            && let Some(page) = self.pages.settings.browser_page()
            && let Some(browser) = page.browser
        {
            if let Some(item) = item
                && browser.error.is_none()
                && !browser.engine.busy
                && !browser.engine.damaged
                && item.field
                    != ui::SettingsField::Browser(tundra_sdk::settings::BrowserField::Check)
            {
                self.notify_status(item.description.clone());
            } else {
                self.notify_status(page.status);
            }
        } else if !self.can_change_global_settings()
            && category != ui::SettingsCategory::Appearance
            && !category.is_system_device()
        {
            self.notify_status(i18n::msg!("settings-locked"));
        } else if category == ui::SettingsCategory::Update {
            self.notify_status(self.settings_update_state.status.clone());
        } else if category == ui::SettingsCategory::Applications {
            self.notify_status(i18n::msg!(
                "settings-category-status",
                category = model
                    .applications
                    .iter()
                    .find(|(owner, _)| *owner == model.selected_application)
                    .map(|(_, label)| label.clone())
                    .unwrap_or_default()
            ));
        } else {
            self.notify_status(i18n::msg!(
                "settings-category-status",
                category = category.label()
            ));
        }
    }

    pub fn to_settings_view_model(&self) -> Option<ui::SettingsViewModel> {
        let _language = i18n::enter_snapshot(self.language.clone());
        let state = self.pages.settings.settings_state.as_ref()?;
        let config = self.app.storage_config();
        let appearance = self.app.active_appearance()?;
        let global_enabled = self.can_change_global_settings();
        let settings = self.pages.settings.model();
        let (mut cards, update) = if state.category == ui::SettingsCategory::Applications
            && state.application == ui::SettingsApplication::Browser
        {
            (settings.groups, None)
        } else if state.category == ui::SettingsCategory::Update {
            let identity = update_service::current_build_identity();
            let build = self.settings_build(&identity);
            let (cards, update) =
                update_settings_view(settings.sections, &self.settings_update_state, &build);
            (cards, Some(update))
        } else {
            let cards = if state.category.is_system_device() {
                use tundra_sdk::settings::{Device, Section};
                let device = match state.category {
                    ui::SettingsCategory::Sound => Device::Sound,
                    ui::SettingsCategory::Display => Device::Display,
                    ui::SettingsCategory::Wifi => Device::Wifi,
                    ui::SettingsCategory::Bluetooth => Device::Bluetooth,
                    _ => unreachable!(),
                };
                settings.sections.groups(
                    Section::Device {
                        device,
                        linux: self.platform_kind == PlatformKind::Linux,
                    },
                    global_enabled,
                )
            } else {
                settings_cards(
                    settings.sections,
                    state,
                    config,
                    appearance,
                    global_enabled,
                    self.ascii_assets.theme_id(),
                    self.terminal_capabilities,
                    &self.language_options(),
                    (self.platform_kind == PlatformKind::Linux).then_some(&state.system_time),
                )
            };
            (cards, None)
        };
        for item in cards.iter_mut().flat_map(|card| &mut card.items) {
            if launch_locked(item.field) {
                item.enabled = false;
                item.unavailable_reason = Some(i18n::tr!("launch-locked"));
            }
        }
        let picker = state.picker.as_ref().map(|picker| {
            let options = settings_picker_options(picker, &self.language_options());
            ui::SettingsPickerViewModel {
                editing: picker.editing.clone(),
                kind: picker.kind,
                title: picker_title(picker.kind),
                query: picker.query.clone(),
                selected_index: picker.selected_index.min(options.len().saturating_sub(1)),
                window_start: picker.window_start,
                searchable: true,
                options,
            }
        });
        let color_editor =
            state
                .color_editor
                .as_ref()
                .map(|editor| ui::SettingsColorEditorViewModel {
                    editing: editor.editing.clone(),
                    title: i18n::tr!("settings-custom-label", label = picker_label(editor.kind)),
                    value: editor.value.clone(),
                    error: editor
                        .error
                        .as_ref()
                        .map(i18n::LocalizedText::render_current),
                });
        let weather_location_editor = state.weather_location_editor.as_ref().map(|editor| {
            ui::SettingsWeatherLocationEditorViewModel {
                editing: editor.editing.clone(),
                value: editor.value.clone(),
                error: editor
                    .error
                    .as_ref()
                    .map(i18n::LocalizedText::render_current),
            }
        });
        let file_extensions_editor = state.file_extensions_editor.as_ref().map(|editor| {
            ui::SettingsFileExtensionsEditorViewModel {
                editing: editor.editing.clone(),
                value: editor.value.clone(),
                error: editor
                    .error
                    .as_ref()
                    .map(i18n::LocalizedText::render_current),
            }
        });
        let time_sync_server_editor = state.time_sync_server_editor.as_ref().map(|editor| {
            ui::SettingsTimeSyncServerEditorViewModel {
                editing: editor.editing.clone(),
                system_server_label: state.system_time.server_field.as_ref().and_then(|id| {
                    state
                        .system_time
                        .action("set_system_ntp_servers")
                        .and_then(|(_, action)| action.fields.iter().find(|field| &field.id == id))
                        .map(|field| field.label.clone())
                }),
                value: editor.value.clone(),
                error: editor
                    .error
                    .as_ref()
                    .map(i18n::LocalizedText::render_current),
                validating: editor.validating,
            }
        });
        Some(ui::SettingsViewModel {
            focus: state.focus,
            form_selected: state.form_selected,
            form_interaction: state.form_interaction.clone(),
            applications: settings
                .applications
                .iter()
                .map(|app| (app.owner, app.label()))
                .collect(),
            selected_application: state.application,
            selected_category: state.category,
            selected_field: state.selected_field,
            cards,
            scroll_offset: state.scroll_offset,
            animation_editor: state
                .animation_editor
                .as_ref()
                .map(|editor| editor.form.clone()),
            number_editor: state.number_editor.as_ref().map(|editor| {
                ui::SettingsNumberEditorViewModel {
                    field: editor.field,
                    title: editor.title.clone(),
                    input: editor.input.clone(),
                    minimum: editor.minimum,
                    maximum: editor.maximum,
                    error: editor
                        .error
                        .as_ref()
                        .map(i18n::LocalizedText::render_current),
                    selected_index: editor.selected_index,
                }
            }),
            picker,
            color_editor,
            weather_location_editor,
            file_extensions_editor,
            time_sync_server_editor,
            update,
        })
    }
}

impl ShellSession {
    pub(super) fn settings_build<'a>(
        &'a self,
        identity: &'a update_service::BuildIdentity,
    ) -> tundra_sdk::settings::Build<'a> {
        settings_build(
            identity,
            &self.settings_update_state,
            if cfg!(target_os = "linux") {
                PlatformKind::Linux
            } else if cfg!(windows) {
                PlatformKind::Windows
            } else {
                PlatformKind::Unsupported
            },
            self.settings_task_runtime.update_supported(),
            self.can_change_global_settings(),
        )
    }
}

pub(super) fn settings_build<'a>(
    identity: &'a update_service::BuildIdentity,
    update: &'a SettingsUpdateState,
    platform: PlatformKind,
    supported: bool,
    admin: bool,
) -> tundra_sdk::settings::Build<'a> {
    use tundra_sdk::settings::{Build, Channel, RemoteBuild};
    use update_service::{UpdatePhase, UpdateRelation};
    Build {
        channel: match platform {
            PlatformKind::Windows => Channel::Source,
            PlatformKind::Linux if update.mode == storage::LinuxUpdateMode::Beta => Channel::Beta,
            PlatformKind::Linux => Channel::Release,
            _ => Channel::Unsupported,
        },
        version: &identity.package_version,
        revision: identity.commit_sha.as_deref(),
        remote: update.check_result.as_ref().map(|check| RemoteBuild {
            branch: &check.default_branch,
            revision: &check.head_sha,
            version: check
                .release
                .as_ref()
                .map(|release| release.version.as_str()),
            identical: check.relation == UpdateRelation::Identical,
            behind: matches!(check.relation, UpdateRelation::Behind { .. }),
        }),
        selected: update.selected_build(),
        confirmed: update.confirmed_sha.as_deref(),
        dirty: identity.dirty,
        busy: update.busy || update.phase == Some(UpdatePhase::WaitingForRestart),
        supported,
        admin,
    }
}

pub(super) fn update_settings_view(
    sections: &dyn tundra_sdk::settings::Sections,
    update: &SettingsUpdateState,
    build: &tundra_sdk::settings::Build<'_>,
) -> (Vec<ui::SettingsCardViewModel>, ui::SettingsUpdateViewModel) {
    use ui::SettingsUpdatePanel as Panel;
    let check = update.check_result.as_ref();
    let tundra_sdk::settings::Update {
        groups,
        source,
        action,
        confirmation,
    } = sections.update(build);
    let mut activity = update.activity.clone().unwrap_or_default();
    activity.show_build_details = source;
    let panel = if source {
        let tree = check.and_then(|check| check.git_tree.as_ref());
        let message = match tree {
            Some(Err(reason)) => {
                i18n::tr!("settings-git-tree-unavailable", reason = reason.clone())
            }
            _ => String::new(),
        };
        Panel::Source {
            rows: tree
                .and_then(|tree| tree.as_ref().ok())
                .cloned()
                .unwrap_or_default(),
            message,
            selected: update.git_selected,
            offset: update.git_offset,
            selectable: !build.busy,
            activity,
        }
    } else if action.is_some() {
        Panel::Release {
            notes: check
                .and_then(|check| check.commits.first())
                .map(|notes| notes.message.clone())
                .unwrap_or_default(),
            activity,
        }
    } else {
        Panel::Idle
    };
    let confirmation = confirmation.map(|prompt| ui::SettingsUpdateConfirmationViewModel {
        title: prompt.title,
        body: prompt.message,
        confirm_label: prompt.accept,
        confirm_selected: update.confirm_selected,
    });
    (
        groups,
        ui::SettingsUpdateViewModel {
            panel,
            action,
            confirmation,
        },
    )
}

pub(super) fn checked_update_label(
    result: &update_service::UpdateCheckResult,
) -> i18n::LocalizedMessage {
    if result.release.is_some() {
        match result.relation {
            update_service::UpdateRelation::Identical => i18n::msg!("settings-up-to-date"),
            update_service::UpdateRelation::Behind { .. } => {
                i18n::msg!("settings-release-available")
            }
            _ => i18n::msg!("settings-release-different"),
        }
    } else {
        update_relation_label(&result.relation)
    }
}

pub(super) fn update_relation_label(
    relation: &update_service::UpdateRelation,
) -> i18n::LocalizedMessage {
    match relation {
        update_service::UpdateRelation::Identical => i18n::msg!("settings-up-to-date"),
        update_service::UpdateRelation::Behind { remote_ahead } => {
            i18n::msg!("settings-update-behind", count = *remote_ahead)
        }
        update_service::UpdateRelation::Ahead { local_ahead } => {
            i18n::msg!("settings-update-ahead", count = *local_ahead)
        }
        update_service::UpdateRelation::Diverged {
            remote_ahead,
            local_ahead,
        } => i18n::msg!(
            "settings-update-diverged",
            remote = *remote_ahead,
            local = *local_ahead
        ),
        update_service::UpdateRelation::Unknown => i18n::msg!("settings-unknown-commit"),
    }
}

pub(in crate::session) fn settings_cards(
    sections: &dyn tundra_sdk::settings::Sections,
    state: &SettingsState,
    config: &storage::StorageConfig,
    appearance: &storage::AppearanceConfig,
    global_enabled: bool,
    asset_theme_id: &str,
    terminal: ui::RenderCapabilities,
    languages: &[tundra_sdk::wizard::SetupLanguageOption],
    native_time: Option<&SystemTimeSettings>,
) -> Vec<ui::SettingsCardViewModel> {
    use tundra_sdk::settings::{Section, TimeSync};
    let section = match state.category {
        ui::SettingsCategory::Reset => Section::Reset,
        ui::SettingsCategory::Appearance => {
            let supports_full_color = terminal.color == ui::ColorCapability::TrueColor;
            let full_color =
                supports_full_color && appearance.color_mode == storage::ColorMode::Full;
            let palette = crate::startup::appearance_theme(appearance)
                .tokens()
                .for_capability(if full_color {
                    ui::ColorCapability::TrueColor
                } else {
                    ui::ColorCapability::Ansi
                });
            let scheme = match appearance.color_scheme.as_deref() {
                None if appearance.border_color
                    != storage::AppearanceConfig::default().border_color
                    || appearance.accent_color
                        != storage::AppearanceConfig::default().accent_color =>
                {
                    None
                }
                id => Some(color_scheme_label(id.unwrap_or("tundra"))),
            };
            Section::Appearance {
                custom_theme: (asset_theme_id != ui::DEFAULT_THEME_ID)
                    .then(|| asset_theme_id.to_string()),
                image_icons: terminal.image_protocol
                    && appearance.icon_display_mode == storage::IconDisplayMode::Image,
                supports_full_color,
                full_color,
                scheme,
                rounded: appearance.border_shape == storage::BorderShape::Rounded,
                border: terminal.terminal_colors.color_code(palette.border, true),
                accent: terminal.terminal_colors.color_code(palette.accent, true),
                background: terminal.terminal_colors.color_code(palette.canvas, false),
                motion: !appearance.motion_preference.reduced(),
                speed: appearance.normalized_animation_speed_percent(),
            }
        }
        ui::SettingsCategory::RegionTime => {
            let system_zone = native_time.filter(|_| !storage::selected_at_launch("timezone"));
            let sync = if let Some(time) =
                native_time.filter(|_| !storage::selected_at_launch("time_sync"))
            {
                let automatic = time
                    .action("set_system_ntp")
                    .and_then(|(_, action)| {
                        action.fields.iter().find(|field| field.id == "enabled")
                    })
                    .map(|field| field.value == "true");
                let remote = time.action("set_system_ntp_servers");
                let servers = remote
                    .into_iter()
                    .flat_map(|(_, action)| &action.fields)
                    .filter(|field| field.id.starts_with("source_") && !field.value.is_empty())
                    .map(|field| field.value.clone())
                    .collect();
                TimeSync::System {
                    automatic,
                    loading: time.busy() || (time.snapshot.is_none() && time.error.is_none()),
                    busy: time.busy(),
                    servers,
                    source_unavailable: time.unavailable_reason("set_system_ntp"),
                    servers_unavailable: time.unavailable_reason(if remote.is_some() {
                        "set_system_ntp_servers"
                    } else {
                        "inspect_system_settings"
                    }),
                }
            } else {
                TimeSync::Local {
                    network: config.time_sync.source == storage::TimeSyncSource::NetworkServer,
                    server: config.time_sync.server_url.clone(),
                }
            };
            Section::RegionTime {
                language: language_label(&config.language, languages),
                system_zone: system_zone.is_some(),
                zone: match system_zone {
                    Some(time) => time.timezone().map(timezone_label),
                    None => Some(timezone_label(&config.timezone)),
                },
                zone_unavailable: system_zone
                    .and_then(|time| time.unavailable_reason("set_system_timezone")),
                weather: config.weather_location.clone(),
                sync,
            }
        }
        ui::SettingsCategory::System => Section::System {
            policy: crate::session::controller::auto_admin::policy_label(config.auto_admin),
            automation: config.automation.enabled,
            timeout: config.screen_timeout_seconds,
            low_available_gib: config.system_status.low_available_gib,
            low_percentage: config.system_status.low_percentage,
            critical_available_gib: config.system_status.critical_available_gib,
            critical_percentage: config.system_status.critical_percentage,
            alignment: status_alignment_label(config.top_bar.status_alignment),
            show_help: config.top_bar.show_help,
            show_time: config.top_bar.show_time,
            show_esc: config.top_bar.show_esc,
        },
        ui::SettingsCategory::Applications => match state.application {
            ui::SettingsApplication::Browser => return Vec::new(),
            ui::SettingsApplication::FileExplorer => Section::Explorer(config.explorer.clone()),
            ui::SettingsApplication::CommandLine => Section::CommandLine {
                shell: command_line_shell_label(config.command_line.shell.for_current_platform()),
                launcher: launcher_shell_label(
                    config.command_line.launcher_shell.for_current_platform(),
                ),
            },
            ui::SettingsApplication::Editor => Section::Editor {
                extensions: config.editor.explorer_open_extensions.clone(),
                accelerated: config.editor.cursor_acceleration_enabled,
                delay: config.editor.cursor_acceleration_delay_ms,
                ramp: config.editor.cursor_acceleration_ramp_ms,
                horizontal_step: config.editor.cursor_horizontal_max_step,
                vertical_step: config.editor.cursor_vertical_max_step,
            },
        },
        ui::SettingsCategory::Update
        | ui::SettingsCategory::Sound
        | ui::SettingsCategory::Display
        | ui::SettingsCategory::Wifi
        | ui::SettingsCategory::Bluetooth => return Vec::new(),
    };
    sections.groups(section, global_enabled)
}

pub(in crate::session) fn color_scheme_label(id: &str) -> String {
    let id = ascii_assets::color_scheme(id).map_or("tundra", |scheme| &scheme.id);
    i18n::tr!(format!("color-scheme-{id}"))
}

pub(in crate::session) fn settings_picker_options(
    picker: &SettingsPickerState,
    languages: &[tundra_sdk::wizard::SetupLanguageOption],
) -> Vec<ui::SettingsPickerOptionViewModel> {
    let options: Vec<ui::SettingsPickerOptionViewModel> = match picker.kind {
        ui::SettingsPickerKind::AutoAdmin => AUTO_ADMIN_POLICIES
            .into_iter()
            .map(|policy| {
                ui::SettingsPickerOptionViewModel::new(
                    crate::session::controller::auto_admin::policy_label(policy),
                    "",
                )
            })
            .collect(),
        ui::SettingsPickerKind::ScreenTimeout => SCREEN_TIMEOUT_OPTIONS
            .iter()
            .map(|seconds| {
                let label = match *seconds {
                    0 => i18n::tr!("settings-screen-timeout-never"),
                    seconds if seconds % 60 == 0 => {
                        i18n::tr!("settings-screen-timeout-minutes", value = seconds / 60)
                    }
                    seconds => i18n::tr!("settings-screen-timeout-seconds", value = seconds),
                };
                ui::SettingsPickerOptionViewModel::new(label, "")
            })
            .collect(),
        ui::SettingsPickerKind::TopBarStatusAlignment => TOP_BAR_ALIGNMENTS
            .into_iter()
            .map(|alignment| {
                ui::SettingsPickerOptionViewModel::new(status_alignment_label(alignment), "")
            })
            .collect(),
        ui::SettingsPickerKind::BrowserSearchEngine => tundra_sdk::web::Provider::ALL
            .into_iter()
            .map(|provider| ui::SettingsPickerOptionViewModel::new(provider.name(), ""))
            .collect(),
        ui::SettingsPickerKind::CommandLineShell | ui::SettingsPickerKind::LauncherShell => {
            SystemCommandShell::choices()
                .iter()
                .map(|&shell| {
                    ui::SettingsPickerOptionViewModel::new(
                        if picker.kind == ui::SettingsPickerKind::LauncherShell {
                            launcher_shell_label(shell)
                        } else {
                            command_line_shell_label(shell)
                        },
                        shell.program().unwrap_or_default(),
                    )
                })
                .collect()
        }
        ui::SettingsPickerKind::SystemTimeServers => picker
            .options
            .iter()
            .map(|(label, value)| {
                ui::SettingsPickerOptionViewModel::new(label.clone(), value.clone())
            })
            .collect(),
        ui::SettingsPickerKind::ColorScheme => ascii_assets::color_schemes()
            .iter()
            .map(|scheme| {
                ui::SettingsPickerOptionViewModel::new(color_scheme_label(&scheme.id), "")
                    .with_keywords([scheme.id.clone(), scheme.id.replace('-', " ")])
            })
            .collect(),
        ui::SettingsPickerKind::Theme => vec![ui::SettingsPickerOptionViewModel::new(
            i18n::tr!("settings-default-theme"),
            i18n::tr!("settings-built-in-theme"),
        )],
        ui::SettingsPickerKind::DefaultThemeIcons => vec![
            ui::SettingsPickerOptionViewModel::new(
                i18n::tr!("settings-ascii-icons"),
                i18n::tr!("settings-ascii-icons-help"),
            ),
            ui::SettingsPickerOptionViewModel::new(
                i18n::tr!("settings-image-icons"),
                i18n::tr!("settings-image-icons-help"),
            )
            .enabled(picker.image_icons_supported),
        ],
        ui::SettingsPickerKind::Language => languages
            .iter()
            .cloned()
            .map(|option| ui::SettingsPickerOptionViewModel::new(option.label, option.code))
            .collect(),
        ui::SettingsPickerKind::Timezone => tundra_sdk::wizard::setup_timezone_options()
            .into_iter()
            .map(|option| {
                ui::SettingsPickerOptionViewModel::new(
                    option.localized_label().render_current(),
                    option.localized_description().render_current(),
                )
                .with_keywords([option.label.clone(), option.description.clone()])
                .timezone(option.id, option.longitude, option.latitude)
            })
            .collect(),
        ui::SettingsPickerKind::BorderColor | ui::SettingsPickerKind::AccentColor => {
            let mut options = ui::setup_standard_color_options()
                .iter()
                .map(|option| {
                    ui::SettingsPickerOptionViewModel::new(option.label.clone(), option.value)
                })
                .collect::<Vec<_>>();
            options.push(ui::SettingsPickerOptionViewModel::new(
                i18n::tr!("settings-custom-color"),
                "#RRGGBB",
            ));
            options
        }
    };
    options
        .into_iter()
        .enumerate()
        .filter_map(|(index, mut option)| {
            option.source_index = Some(index);
            ui::components::selection_matches(
                &picker.query,
                [
                    option.label.as_str(),
                    option.detail.as_str(),
                    option.timezone_id.as_deref().unwrap_or(""),
                ]
                .into_iter()
                .chain(option.keywords.iter().map(String::as_str)),
            )
            .then_some(option)
        })
        .collect()
}

pub(in crate::session) fn color_picker_initial_index(color: storage::BorderColor) -> usize {
    ui::setup_standard_color_options()
        .iter()
        .position(|option| option.value == color.to_string())
        .unwrap_or_else(|| ui::setup_standard_color_options().len())
}

pub(in crate::session) fn picker_title(kind: ui::SettingsPickerKind) -> String {
    match kind {
        ui::SettingsPickerKind::AutoAdmin => i18n::tr!("aa-policy"),
        ui::SettingsPickerKind::ScreenTimeout => i18n::tr!("settings-screen-timeout"),
        ui::SettingsPickerKind::TopBarStatusAlignment => {
            i18n::tr!("settings-top-bar-status-alignment")
        }
        ui::SettingsPickerKind::BrowserSearchEngine => {
            i18n::tr!("app-settings-browser-search-engine")
        }
        ui::SettingsPickerKind::CommandLineShell => i18n::tr!("settings-command-line-shell"),
        ui::SettingsPickerKind::LauncherShell => i18n::tr!("settings-launcher-shell"),
        ui::SettingsPickerKind::SystemTimeServers => i18n::tr!("system-settings-edit-servers"),
        ui::SettingsPickerKind::ColorScheme => i18n::tr!("settings-color-scheme"),
        ui::SettingsPickerKind::Theme => i18n::tr!("settings-choose-theme"),
        ui::SettingsPickerKind::DefaultThemeIcons => i18n::tr!("settings-default-theme"),
        ui::SettingsPickerKind::Language => i18n::tr!("settings-choose-language"),
        ui::SettingsPickerKind::Timezone => i18n::tr!("settings-choose-timezone"),
        ui::SettingsPickerKind::BorderColor => i18n::tr!("settings-choose-border-color"),
        ui::SettingsPickerKind::AccentColor => i18n::tr!("settings-choose-accent-color"),
    }
}

pub(in crate::session) fn picker_label(kind: ui::SettingsPickerKind) -> String {
    match kind {
        ui::SettingsPickerKind::AutoAdmin => i18n::tr!("aa-policy"),
        ui::SettingsPickerKind::ScreenTimeout => i18n::tr!("settings-screen-timeout"),
        ui::SettingsPickerKind::TopBarStatusAlignment => {
            i18n::tr!("settings-top-bar-status-alignment")
        }
        ui::SettingsPickerKind::BrowserSearchEngine => {
            i18n::tr!("app-settings-browser-search-engine")
        }
        ui::SettingsPickerKind::CommandLineShell => i18n::tr!("settings-command-line-shell"),
        ui::SettingsPickerKind::LauncherShell => i18n::tr!("settings-launcher-shell"),
        ui::SettingsPickerKind::SystemTimeServers => i18n::tr!("system-settings-servers"),
        ui::SettingsPickerKind::ColorScheme => i18n::tr!("settings-color-scheme"),
        ui::SettingsPickerKind::Theme => i18n::tr!("settings-theme"),
        ui::SettingsPickerKind::DefaultThemeIcons => i18n::tr!("settings-default-icon-mode"),
        ui::SettingsPickerKind::BorderColor => i18n::tr!("settings-border-color"),
        ui::SettingsPickerKind::AccentColor => i18n::tr!("settings-accent-color"),
        ui::SettingsPickerKind::Language => i18n::tr!("settings-language"),
        ui::SettingsPickerKind::Timezone => i18n::tr!("settings-timezone"),
    }
}

pub(in crate::session) fn language_label(
    code: &str,
    languages: &[tundra_sdk::wizard::SetupLanguageOption],
) -> String {
    languages
        .iter()
        .find(|option| option.code == code)
        .map(|option| format!("{} ({})", option.label, option.code))
        .unwrap_or_else(|| code.to_string())
}

pub(in crate::session) fn timezone_label(id: &str) -> String {
    tundra_sdk::wizard::setup_timezone_options()
        .into_iter()
        .find(|option| option.id == id)
        .map(|option| {
            format!(
                "{} ({})",
                option.localized_label().render_current(),
                option.id
            )
        })
        .unwrap_or_else(|| id.to_string())
}

fn launcher_shell_label(shell: SystemCommandShell) -> String {
    match shell {
        SystemCommandShell::Default => i18n::tr!("settings-launcher-shell-follow"),
        _ => command_line_shell_label(shell),
    }
}

fn command_line_shell_label(shell: SystemCommandShell) -> String {
    match shell {
        SystemCommandShell::Default => i18n::tr!("settings-command-line-shell-default"),
        SystemCommandShell::Cmd => i18n::tr!("settings-command-line-shell-cmd"),
        SystemCommandShell::WindowsPowerShell => {
            i18n::tr!("settings-command-line-shell-powershell")
        }
        SystemCommandShell::Pwsh => i18n::tr!("settings-command-line-shell-pwsh"),
        SystemCommandShell::Sh => i18n::tr!("settings-command-line-shell-sh"),
        SystemCommandShell::Bash => i18n::tr!("settings-command-line-shell-bash"),
        SystemCommandShell::Zsh => i18n::tr!("settings-command-line-shell-zsh"),
        SystemCommandShell::Fish => i18n::tr!("settings-command-line-shell-fish"),
    }
}

fn status_alignment_label(alignment: storage::StatusTextAlignment) -> String {
    match alignment {
        storage::StatusTextAlignment::Left => i18n::tr!("settings-top-bar-align-left"),
        storage::StatusTextAlignment::Center => i18n::tr!("settings-top-bar-align-center"),
        storage::StatusTextAlignment::Right => i18n::tr!("settings-top-bar-align-right"),
    }
}

pub(super) fn settings_saved_field(field: ui::SettingsField) -> i18n::LocalizedMessage {
    i18n::msg!("settings-saved-field", field = format!("{field:?}"))
}

pub(super) fn settings_saved_picker(kind: ui::SettingsPickerKind) -> i18n::LocalizedMessage {
    let field = match kind {
        ui::SettingsPickerKind::BorderColor => ui::SettingsField::BorderColor,
        ui::SettingsPickerKind::AccentColor => ui::SettingsField::AccentColor,
        _ => unreachable!("only color pickers save appearance through this helper"),
    };
    settings_saved_field(field)
}

pub(in crate::session) fn is_weather_location_character(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || matches!(character, ' ' | ',' | '.' | '-' | '\'' | '/' | '(' | ')')
}

pub(in crate::session) fn is_editor_extension_input_character(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || character.is_ascii_whitespace()
        || matches!(character, '.' | ',' | ';' | '_' | '-' | '+')
}

pub(in crate::session) fn parse_editor_explorer_open_extensions(
    value: &str,
) -> Result<Vec<String>, i18n::LocalizedText> {
    let mut extensions = Vec::new();
    for raw in value.split(|character: char| {
        character == ',' || character == ';' || character.is_ascii_whitespace()
    }) {
        if raw.is_empty() {
            continue;
        }
        let Some(extension) = storage::normalize_editor_explorer_open_extension(raw) else {
            return Err(i18n::msg!("settings-invalid-suffix", suffix = format!("{raw:?}")).into());
        };
        if extensions.contains(&extension) {
            continue;
        }
        if extensions.len() >= storage::MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS {
            return Err(i18n::msg!(
                "settings-suffix-count-limit",
                limit = storage::MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS
            )
            .into());
        }
        extensions.push(extension);
    }
    Ok(extensions)
}

pub(super) fn settings_scroll_offset(current: u16, delta: i16, maximum: u16) -> u16 {
    let next = if delta < 0 {
        current.saturating_sub(delta.unsigned_abs())
    } else {
        current.saturating_add(delta as u16)
    };
    next.min(maximum)
}

pub(in crate::session) fn format_editor_explorer_open_extensions(extensions: &[String]) -> String {
    extensions
        .iter()
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/settings/picker_tests.rs"]
mod picker_tests;
