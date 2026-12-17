use tundra_sdk::{
    msg,
    settings::{Group as Card, *},
};

impl Sections for super::Settings {
    fn update_available(&self, build: &Build<'_>) -> bool {
        super::update::available(build)
    }

    fn update(&self, build: &Build<'_>) -> Update {
        super::update::page(build)
    }

    fn number(&self, input: &str, minimum: u32, maximum: u32) -> Result<u32, tundra_sdk::Text> {
        input
            .parse::<u32>()
            .ok()
            .filter(|value| (minimum..=maximum).contains(value))
            .ok_or_else(|| msg!("app-settings-number-range", min = minimum, max = maximum).into())
    }

    fn thresholds(&self, field: Field, mut current: Thresholds, value: u32) -> Option<Thresholds> {
        match field {
            Field::SystemLowAvailable | Field::SystemLowPercentage => current.low = value,
            Field::SystemCriticalAvailable | Field::SystemCriticalPercentage => {
                current.critical = value
            }
            _ => return None,
        }
        current.critical = current.critical.min(current.low);
        Some(current)
    }

    fn phase_index(&self, field: Field) -> Option<usize> {
        super::numbers::PHASES
            .iter()
            .position(|candidate| *candidate == field)
    }

    fn animation(&self, enabled: bool, milliseconds: [[u16; 3]; 3]) -> Animation {
        super::numbers::animation(enabled, milliseconds)
    }

    fn animation_values(
        &self,
        inputs: [&str; 9],
        minimum: u16,
        maximum: u16,
    ) -> Result<[[u16; 3]; 3], (usize, tundra_sdk::Text)> {
        let mut values = [[0; 3]; 3];
        for (index, input) in inputs.into_iter().enumerate() {
            let value = self
                .number(input, minimum.into(), maximum.into())
                .map_err(|error| (index, error))?;
            values[index / 3][index % 3] = value as u16;
        }
        Ok(values)
    }

    fn picker(&self, field: Field) -> Option<Picker> {
        Some(match field {
            Field::AutoAdmin => Picker::AutoAdmin,
            Field::ScreenTimeout => Picker::ScreenTimeout,
            Field::TopBarStatusAlignment => Picker::TopBarStatusAlignment,
            Field::CommandLineShell => Picker::CommandLineShell,
            Field::LauncherShell => Picker::LauncherShell,
            Field::Theme => Picker::Theme,
            Field::ColorScheme => Picker::ColorScheme,
            Field::Language => Picker::Language,
            Field::Timezone => Picker::Timezone,
            _ => return None,
        })
    }

    fn change(&self, field: Field, current: Value) -> Option<Value> {
        use Field::*;
        match (field, current) {
            (ColorMode, Value::ColorMode(mode)) => {
                use tundra_sdk::settings::ColorMode::*;
                Some(Value::ColorMode(match mode {
                    Full => Classic,
                    Classic => Full,
                }))
            }
            (BorderShape, Value::BorderShape(shape)) => {
                use tundra_sdk::settings::BorderShape::*;
                Some(Value::BorderShape(match shape {
                    Rounded => Square,
                    Square => Rounded,
                }))
            }
            (MotionPreference, Value::Motion(motion)) => {
                use tundra_sdk::settings::MotionPreference::*;
                Some(Value::Motion(match motion {
                    Full => Reduced,
                    Reduced => Full,
                }))
            }
            (
                AutomationEnabled | TopBarHelp | TopBarTime | TopBarEsc | CursorAcceleration,
                Value::Flag(value),
            ) => Some(Value::Flag(!value)),
            (field, Value::Explorer(mut explorer)) => {
                match field {
                    ReopenLastDirectory => {
                        explorer.reopen_last_directory = !explorer.reopen_last_directory
                    }
                    ShowHidden => explorer.show_hidden = !explorer.show_hidden,
                    ShowSystem => explorer.show_system = !explorer.show_system,
                    ShowExtensions => explorer.show_extensions = !explorer.show_extensions,
                    FoldersFirst => explorer.folders_first = !explorer.folders_first,
                    ShowSidebar => explorer.show_sidebar = !explorer.show_sidebar,
                    CaseSensitiveSort => {
                        explorer.case_sensitive_sort = !explorer.case_sensitive_sort
                    }
                    ConfirmDelete => explorer.confirm_delete = !explorer.confirm_delete,
                    ConfirmNameConflicts => {
                        explorer.confirm_name_conflicts = !explorer.confirm_name_conflicts
                    }
                    SizeFormat => {
                        use ExplorerSizeFormat::*;
                        explorer.size_format = match explorer.size_format {
                            HumanBinary => Bytes,
                            Bytes => HumanBinary,
                        };
                    }
                    DateZone => {
                        use ExplorerDateZone::*;
                        explorer.date_zone = match explorer.date_zone {
                            ConfiguredTimezone => Utc,
                            Utc => ConfiguredTimezone,
                        };
                    }
                    SortField => {
                        use ExplorerSortField::*;
                        explorer.sort_field = match explorer.sort_field {
                            Name => Type,
                            Type => Size,
                            Size => Modified,
                            Modified => Name,
                        };
                    }
                    SortDirection => {
                        use ExplorerSortDirection::*;
                        explorer.sort_direction = match explorer.sort_direction {
                            Ascending => Descending,
                            Descending => Ascending,
                        };
                    }
                    _ => return None,
                }
                Some(Value::Explorer(explorer))
            }
            _ => None,
        }
    }

    fn groups(&self, section: Section, global_enabled: bool) -> Vec<Card> {
        let toggle = |field, label, value: bool, description, enabled| {
            Item::new(
                field,
                label,
                if value {
                    msg!("app-settings-on").render_current()
                } else {
                    msg!("app-settings-off").render_current()
                },
                description,
                Kind::Toggle,
            )
            .checked(value)
            .enabled(enabled)
        };
        let reset = |enabled| {
            Item::new(
                Field::RestoreDefaults,
                msg!("app-settings-restore-defaults").render_current(),
                msg!("app-settings-restore-defaults").render_current(),
                msg!("app-settings-restore-help").render_current(),
                Kind::Action,
            )
            .enabled(enabled)
        };
        let owner = match &section {
            Section::Explorer(_) => Some(Application::FileExplorer),
            Section::Editor { .. } => Some(Application::Editor),
            Section::CommandLine { .. } => Some(Application::CommandLine),
            _ => None,
        };
        let groups = match section {
            Section::Device { device, linux } => super::devices::groups(device, linux),
            Section::Reset => vec![Card::new(
                msg!("app-settings-reset").render_current(),
                vec![
                    Item::new(
                        Field::ResetAllSettings,
                        msg!("app-settings-reset-all").render_current(),
                        msg!("app-settings-reset").render_current(),
                        msg!("app-settings-reset-all-description").render_current(),
                        Kind::Action,
                    )
                    .enabled(global_enabled),
                    Item::new(
                        Field::ResetUserData,
                        msg!("app-settings-reset-data").render_current(),
                        msg!("app-settings-reset").render_current(),
                        msg!("app-settings-reset-data-description").render_current(),
                        Kind::Action,
                    )
                    .enabled(global_enabled),
                ],
            )],
            Section::Appearance {
                custom_theme,
                image_icons,
                supports_full_color,
                full_color,
                scheme,
                rounded,
                border,
                accent,
                background,
                motion,
                speed,
            } => vec![
                Card::new(
                    msg!("app-settings-theme").render_current(),
                    vec![
                        Item::new(
                            Field::Theme,
                            msg!("app-settings-theme").render_current(),
                            match &custom_theme {
                                Some(name) => name.clone(),
                                None if full_color && image_icons => {
                                    msg!("app-settings-default-image-icons").render_current()
                                }
                                None => msg!("app-settings-default-ascii-icons").render_current(),
                            },
                            if custom_theme.is_none() {
                                msg!("app-settings-icon-options-help").render_current()
                            } else {
                                msg!("app-settings-icon-switch-help").render_current()
                            },
                            Kind::Picker,
                        )
                        .enabled(custom_theme.is_none()),
                    ],
                ),
                Card::new(msg!("app-settings-visual-style").render_current(), {
                    let color_row = |field, label: String, code: String| {
                        Item::new(field, label, code, "", Kind::ReadOnly)
                    };
                    vec![
                        Item::new(
                            Field::BorderShape,
                            msg!("app-settings-border-shape").render_current(),
                            match rounded {
                                true => msg!("app-settings-rounded").render_current(),
                                false => msg!("app-settings-square").render_current(),
                            },
                            msg!("app-settings-border-shape-help").render_current(),
                            Kind::Cycle,
                        ),
                        Item::new(
                            Field::ColorMode,
                            msg!("app-settings-color-mode").render_current(),
                            msg!(if full_color {
                                "app-settings-color-full"
                            } else {
                                "app-settings-color-classic"
                            })
                            .render_current(),
                            msg!(if supports_full_color {
                                "app-settings-color-mode-help"
                            } else {
                                "app-settings-color-mode-unavailable"
                            })
                            .render_current(),
                            Kind::Cycle,
                        )
                        .enabled(supports_full_color),
                        Item::new(
                            Field::ColorScheme,
                            msg!("app-settings-color-scheme").render_current(),
                            scheme.unwrap_or_else(|| {
                                msg!("app-settings-legacy-colors").render_current()
                            }),
                            msg!("app-settings-color-scheme-help").render_current(),
                            Kind::Picker,
                        )
                        .enabled(full_color),
                        color_row(
                            Field::BorderColor,
                            msg!("app-settings-border-color").render_current(),
                            border,
                        ),
                        color_row(
                            Field::AccentColor,
                            msg!("app-settings-accent-color").render_current(),
                            accent,
                        ),
                        color_row(
                            Field::BackgroundColor,
                            msg!("app-settings-background-color").render_current(),
                            background,
                        ),
                    ]
                }),
                Card::new(
                    msg!("app-settings-animation").render_current(),
                    animation(motion, speed),
                ),
                Card::new(
                    msg!("app-settings-reset").render_current(),
                    vec![reset(true)],
                ),
            ],
            Section::RegionTime {
                language,
                system_zone,
                zone,
                zone_unavailable,
                weather,
                sync,
            } => {
                let configure = |item: Item, unavailable: Option<String>| match unavailable {
                    Some(reason) => item.unavailable(reason),
                    None => item,
                };
                vec![
                    Card::new(
                        msg!("app-settings-language-timezone").render_current(),
                        vec![
                            Item::new(
                                Field::Language,
                                msg!("app-settings-language").render_current(),
                                language,
                                msg!("app-settings-language-help").render_current(),
                                Kind::Picker,
                            )
                            .enabled(global_enabled),
                            configure(
                                Item::new(
                                    Field::Timezone,
                                    msg!("app-settings-city-timezone").render_current(),
                                    zone.unwrap_or_else(|| {
                                        msg!("app-settings-operating-system").render_current()
                                    }),
                                    if system_zone {
                                        msg!("app-settings-system-timezone-help").render_current()
                                    } else {
                                        msg!("app-settings-timezone-help").render_current()
                                    },
                                    Kind::Picker,
                                )
                                .enabled(global_enabled),
                                zone_unavailable,
                            ),
                            Item::new(
                                Field::WeatherLocation,
                                msg!("app-settings-weather-location").render_current(),
                                weather.unwrap_or_else(|| {
                                    msg!("app-settings-same-timezone").render_current()
                                }),
                                msg!("app-settings-weather-help").render_current(),
                                Kind::Picker,
                            )
                            .enabled(global_enabled),
                        ],
                    ),
                    Card::new(
                        msg!("app-settings-time-sync").render_current(),
                        match sync {
                            TimeSync::System {
                                automatic,
                                loading,
                                busy,
                                servers,
                                source_unavailable,
                                servers_unavailable,
                            } => vec![
                                configure(
                                    Item::new(
                                        Field::TimeSyncSource,
                                        msg!("app-settings-system-settings-automatic")
                                            .render_current(),
                                        match automatic {
                                            Some(true) => msg!("app-settings-on").render_current(),
                                            Some(false) => {
                                                msg!("app-settings-off").render_current()
                                            }
                                            None if loading => {
                                                msg!("app-settings-management-loading")
                                                    .render_current()
                                            }
                                            None => msg!("app-settings-device-unavailable")
                                                .render_current(),
                                        },
                                        msg!("app-settings-system-time-help").render_current(),
                                        Kind::Toggle,
                                    )
                                    .checked(automatic.unwrap_or(false))
                                    .enabled(global_enabled),
                                    source_unavailable,
                                ),
                                configure(
                                    Item::new(
                                        Field::TimeSyncServer,
                                        msg!("app-settings-sync-server").render_current(),
                                        if servers.is_empty() {
                                            msg!("app-settings-automatic-servers").render_current()
                                        } else {
                                            servers.join(", ")
                                        },
                                        msg!("app-settings-system-time-server-help")
                                            .render_current(),
                                        Kind::Picker,
                                    )
                                    .enabled(global_enabled),
                                    servers_unavailable,
                                ),
                                Item::new(
                                    Field::RefreshSystemTime,
                                    msg!("app-settings-system-time-refresh").render_current(),
                                    msg!("app-settings-management-control-refresh")
                                        .render_current(),
                                    msg!("app-settings-system-time-refresh-help").render_current(),
                                    Kind::Action,
                                )
                                .enabled(!busy),
                            ],
                            TimeSync::Local { network, server } => vec![
                                Item::new(
                                    Field::TimeSyncSource,
                                    msg!("app-settings-time-source").render_current(),
                                    if network {
                                        msg!("app-settings-network-server").render_current()
                                    } else {
                                        msg!("app-settings-operating-system").render_current()
                                    },
                                    msg!("app-settings-time-source-help").render_current(),
                                    Kind::Cycle,
                                )
                                .enabled(global_enabled),
                                Item::new(
                                    Field::TimeSyncServer,
                                    msg!("app-settings-sync-server").render_current(),
                                    server.unwrap_or_else(|| {
                                        msg!("app-settings-automatic-servers").render_current()
                                    }),
                                    msg!("app-settings-time-server-help").render_current(),
                                    Kind::Picker,
                                )
                                .enabled(global_enabled && network),
                            ],
                        },
                    ),
                    Card::new(
                        msg!("app-settings-reset").render_current(),
                        vec![reset(global_enabled)],
                    ),
                ]
            }
            Section::System {
                policy,
                automation,
                timeout,
                low_available_gib,
                low_percentage,
                critical_available_gib,
                critical_percentage,
                alignment,
                show_help,
                show_time,
                show_esc,
            } => vec![
                Card::new(
                    msg!("app-settings-auto-admin").render_current(),
                    vec![
                        Item::new(
                            Field::AutoAdmin,
                            msg!("app-settings-aa-policy").render_current(),
                            policy,
                            msg!("app-settings-aa-policy-help").render_current(),
                            Kind::Picker,
                        )
                        .enabled(global_enabled),
                    ],
                ),
                Card::new(
                    msg!("app-settings-ui-control-settings-title").render_current(),
                    vec![toggle(
                        Field::AutomationEnabled,
                        msg!("app-settings-ui-control-settings-enable").render_current(),
                        automation,
                        msg!("app-settings-ui-control-settings-help").render_current(),
                        global_enabled,
                    )],
                ),
                Card::new(
                    msg!("app-settings-screen-timeout").render_current(),
                    vec![
                        Item::new(
                            Field::ScreenTimeout,
                            msg!("app-settings-screen-timeout").render_current(),
                            match timeout {
                                0 => msg!("app-settings-screen-timeout-never").render_current(),
                                seconds if seconds % 60 == 0 => msg!(
                                    "app-settings-screen-timeout-minutes",
                                    value = seconds / 60
                                )
                                .render_current(),
                                seconds => {
                                    msg!("app-settings-screen-timeout-seconds", value = seconds)
                                        .render_current()
                                }
                            },
                            msg!("app-settings-screen-timeout-help").render_current(),
                            Kind::Picker,
                        )
                        .enabled(global_enabled),
                    ],
                ),
                Card::new(
                    msg!("app-settings-storage-pressure").render_current(),
                    vec![
                        Item::new(
                            Field::SystemLowAvailable,
                            msg!("app-settings-low-available").render_current(),
                            msg!("app-settings-value-gib", value = low_available_gib)
                                .render_current(),
                            msg!("app-settings-low-available-help").render_current(),
                            Kind::Stepper,
                        )
                        .enabled(global_enabled),
                        Item::new(
                            Field::SystemLowPercentage,
                            msg!("app-settings-low-percentage").render_current(),
                            msg!("app-settings-value-percent", value = low_percentage)
                                .render_current(),
                            msg!("app-settings-low-percentage-help").render_current(),
                            Kind::Stepper,
                        )
                        .enabled(global_enabled),
                        Item::new(
                            Field::SystemCriticalAvailable,
                            msg!("app-settings-critical-available").render_current(),
                            msg!("app-settings-value-gib", value = critical_available_gib)
                                .render_current(),
                            msg!("app-settings-critical-available-help").render_current(),
                            Kind::Stepper,
                        )
                        .enabled(global_enabled),
                        Item::new(
                            Field::SystemCriticalPercentage,
                            msg!("app-settings-critical-percentage").render_current(),
                            msg!("app-settings-value-percent", value = critical_percentage)
                                .render_current(),
                            msg!("app-settings-critical-percentage-help").render_current(),
                            Kind::Stepper,
                        )
                        .enabled(global_enabled),
                    ],
                ),
                Card::new(msg!("app-settings-top-bar").render_current(), {
                    let checkbox = |field, label, checked| {
                        Item::new(field, label, "", "", Kind::Toggle)
                            .checked(checked)
                            .enabled(global_enabled)
                    };
                    vec![
                        Item::new(
                            Field::TopBarStatusAlignment,
                            msg!("app-settings-top-bar-status-alignment").render_current(),
                            alignment,
                            "",
                            Kind::Picker,
                        )
                        .enabled(global_enabled),
                        checkbox(
                            Field::TopBarHelp,
                            msg!("app-settings-top-bar-show-help").render_current(),
                            show_help,
                        ),
                        checkbox(
                            Field::TopBarTime,
                            msg!("app-settings-top-bar-show-time").render_current(),
                            show_time,
                        ),
                        checkbox(
                            Field::TopBarEsc,
                            msg!("app-settings-top-bar-show-esc").render_current(),
                            show_esc,
                        ),
                    ]
                }),
                Card::new(
                    msg!("app-settings-reset").render_current(),
                    vec![reset(global_enabled)],
                ),
            ],
            Section::Explorer(ExplorerConfig {
                show_hidden,
                show_system,
                show_extensions,
                folders_first,
                show_sidebar,
                reopen_last_directory,
                case_sensitive_sort,
                size_format,
                date_zone,
                sort_field,
                sort_direction,
                confirm_delete,
                confirm_name_conflicts,
            }) => {
                vec![
                    Card::new(
                        msg!("app-settings-display").render_current(),
                        vec![
                            toggle(
                                Field::ShowHidden,
                                msg!("app-settings-show-hidden").render_current(),
                                show_hidden,
                                msg!("app-settings-show-hidden-help").render_current(),
                                global_enabled,
                            ),
                            toggle(
                                Field::ShowSystem,
                                msg!("app-settings-show-system").render_current(),
                                show_system,
                                msg!("app-settings-show-system-help").render_current(),
                                global_enabled,
                            ),
                            toggle(
                                Field::ShowExtensions,
                                msg!("app-settings-show-extensions").render_current(),
                                show_extensions,
                                msg!("app-settings-show-extensions-help").render_current(),
                                global_enabled,
                            ),
                            toggle(
                                Field::FoldersFirst,
                                msg!("app-settings-folders-first").render_current(),
                                folders_first,
                                msg!("app-settings-folders-first-help").render_current(),
                                global_enabled,
                            ),
                            toggle(
                                Field::ShowSidebar,
                                msg!("app-settings-show-quick-access").render_current(),
                                show_sidebar,
                                msg!("app-settings-quick-access-help").render_current(),
                                global_enabled,
                            ),
                        ],
                    ),
                    Card::new(
                        msg!("app-settings-explorer-startup").render_current(),
                        vec![toggle(
                            Field::ReopenLastDirectory,
                            msg!("app-settings-explorer-reopen-last-directory").render_current(),
                            reopen_last_directory,
                            msg!("app-settings-explorer-reopen-last-directory-help")
                                .render_current(),
                            global_enabled,
                        )],
                    ),
                    Card::new(
                        msg!("app-settings-sorting-format").render_current(),
                        vec![
                            toggle(
                                Field::CaseSensitiveSort,
                                msg!("app-settings-case-sensitive").render_current(),
                                case_sensitive_sort,
                                msg!("app-settings-case-sensitive-help").render_current(),
                                global_enabled,
                            ),
                            Item::new(
                                Field::SizeFormat,
                                msg!("app-settings-size-format").render_current(),
                                size_format_label(size_format),
                                msg!("app-settings-size-format-help").render_current(),
                                Kind::Cycle,
                            )
                            .enabled(global_enabled),
                            Item::new(
                                Field::DateZone,
                                msg!("app-settings-date-timezone").render_current(),
                                date_zone_label(date_zone),
                                msg!("app-settings-date-timezone-help").render_current(),
                                Kind::Cycle,
                            )
                            .enabled(global_enabled),
                            Item::new(
                                Field::SortField,
                                msg!("app-settings-default-sort-field").render_current(),
                                sort_field_label(sort_field),
                                msg!("app-settings-sort-field-help").render_current(),
                                Kind::Cycle,
                            )
                            .enabled(global_enabled),
                            Item::new(
                                Field::SortDirection,
                                msg!("app-settings-default-direction").render_current(),
                                sort_direction_label(sort_direction),
                                msg!("app-settings-sort-direction-help").render_current(),
                                Kind::Cycle,
                            )
                            .enabled(global_enabled),
                        ],
                    ),
                    Card::new(
                        msg!("app-settings-safety").render_current(),
                        vec![
                            toggle(
                                Field::ConfirmDelete,
                                msg!("app-settings-confirm-delete").render_current(),
                                confirm_delete,
                                msg!("app-settings-confirm-delete-help").render_current(),
                                global_enabled,
                            ),
                            toggle(
                                Field::ConfirmNameConflicts,
                                msg!("app-settings-confirm-conflicts").render_current(),
                                confirm_name_conflicts,
                                msg!("app-settings-confirm-conflicts-help").render_current(),
                                global_enabled,
                            ),
                        ],
                    ),
                    Card::new(
                        msg!("app-settings-reset").render_current(),
                        vec![reset(global_enabled)],
                    ),
                ]
            }
            Section::CommandLine { shell, launcher } => {
                vec![
                    Card::new(
                        msg!("app-settings-command-line-system-commands").render_current(),
                        vec![
                            Item::new(
                                Field::CommandLineShell,
                                msg!("app-settings-command-line-shell").render_current(),
                                shell,
                                msg!("app-settings-command-line-shell-help").render_current(),
                                Kind::Picker,
                            )
                            .enabled(global_enabled),
                            Item::new(
                                Field::LauncherShell,
                                msg!("app-settings-launcher-shell").render_current(),
                                launcher,
                                msg!("app-settings-launcher-shell-help").render_current(),
                                Kind::Picker,
                            )
                            .enabled(global_enabled),
                        ],
                    ),
                    Card::new(
                        msg!("app-settings-reset").render_current(),
                        vec![reset(global_enabled)],
                    ),
                ]
            }
            Section::Editor {
                extensions,
                accelerated,
                delay,
                ramp,
                horizontal_step,
                vertical_step,
            } => vec![
                Card::new(
                    msg!("app-settings-explorer-opening").render_current(),
                    vec![
                        Item::new(
                            Field::ExplorerOpenExtensions,
                            msg!("app-settings-open-editor").render_current(),
                            editor_extensions_summary(&extensions),
                            msg!("app-settings-open-editor-help").render_current(),
                            Kind::Picker,
                        )
                        .enabled(global_enabled),
                    ],
                ),
                Card::new(
                    msg!("app-settings-cursor-acceleration").render_current(),
                    vec![
                        toggle(
                            Field::CursorAcceleration,
                            msg!("app-settings-cursor-acceleration").render_current(),
                            accelerated,
                            msg!("app-settings-cursor-acceleration-help").render_current(),
                            global_enabled,
                        ),
                        Item::new(
                            Field::CursorDelay,
                            msg!("app-settings-start-delay").render_current(),
                            msg!("app-settings-value-ms", value = delay).render_current(),
                            msg!("app-settings-cursor-delay-help").render_current(),
                            Kind::Stepper,
                        )
                        .enabled(global_enabled),
                        Item::new(
                            Field::CursorRamp,
                            msg!("app-settings-ramp-maximum").render_current(),
                            msg!("app-settings-value-ms", value = ramp).render_current(),
                            msg!("app-settings-cursor-ramp-help").render_current(),
                            Kind::Stepper,
                        )
                        .enabled(global_enabled),
                        Item::new(
                            Field::CursorHorizontalStep,
                            msg!("app-settings-horizontal-maximum").render_current(),
                            msg!("app-settings-value-cells", value = horizontal_step)
                                .render_current(),
                            msg!("app-settings-horizontal-help").render_current(),
                            Kind::Stepper,
                        )
                        .enabled(global_enabled),
                        Item::new(
                            Field::CursorVerticalStep,
                            msg!("app-settings-vertical-maximum").render_current(),
                            msg!("app-settings-value-lines", value = vertical_step)
                                .render_current(),
                            msg!("app-settings-vertical-help").render_current(),
                            Kind::Stepper,
                        )
                        .enabled(global_enabled),
                    ],
                ),
                Card::new(
                    msg!("app-settings-reset").render_current(),
                    vec![reset(global_enabled)],
                ),
            ],
        };
        match owner {
            Some(owner) => self.declared_groups(owner, groups),
            None => groups,
        }
    }
}

fn animation(enabled: bool, speed: u16) -> Vec<Item> {
    vec![
        Item::new(
            Field::MotionPreference,
            msg!("app-settings-motion").render_current(),
            if enabled {
                msg!("app-settings-full").render_current()
            } else {
                msg!("app-settings-reduced").render_current()
            },
            msg!("app-settings-motion-help").render_current(),
            Kind::Cycle,
        ),
        Item::new(
            Field::AnimationSpeed,
            msg!("app-settings-animation-speed").render_current(),
            msg!("app-settings-value-percent", value = speed).render_current(),
            msg!("app-settings-animation-speed-help").render_current(),
            Kind::Stepper,
        )
        .enabled(enabled),
        Item::new(
            Field::AnimationAdvanced,
            msg!("app-settings-animation-advanced").render_current(),
            msg!("app-settings-animation-open").render_current(),
            msg!("app-settings-animation-advanced-help").render_current(),
            Kind::Action,
        ),
        Item::new(
            Field::ResetAnimationSpeed,
            msg!("app-settings-restore-speed").render_current(),
            msg!("app-settings-reset").render_current(),
            msg!("app-settings-restore-speed-help").render_current(),
            Kind::Action,
        ),
    ]
}

fn format_editor_explorer_open_extensions(extensions: &[String]) -> String {
    extensions
        .iter()
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn editor_extensions_summary(extensions: &[String]) -> String {
    if extensions.is_empty() {
        return msg!("app-settings-system-default").render_current();
    }
    if extensions.len() <= 4 {
        return format_editor_explorer_open_extensions(extensions);
    }
    msg!(
        "app-settings-more-suffixes",
        suffixes = format_editor_explorer_open_extensions(&extensions[..3]),
        count = extensions.len() - 3
    )
    .render_current()
}

fn size_format_label(value: ExplorerSizeFormat) -> String {
    match value {
        ExplorerSizeFormat::HumanBinary => msg!("app-settings-human-binary").render_current(),
        ExplorerSizeFormat::Bytes => msg!("app-settings-bytes").render_current(),
    }
}

fn date_zone_label(value: ExplorerDateZone) -> String {
    match value {
        ExplorerDateZone::ConfiguredTimezone => {
            msg!("app-settings-configured-timezone").render_current()
        }
        ExplorerDateZone::Utc => msg!("app-settings-utc").render_current(),
    }
}

fn sort_field_label(value: ExplorerSortField) -> String {
    match value {
        ExplorerSortField::Name => msg!("app-settings-sort-name").render_current(),
        ExplorerSortField::Type => msg!("app-settings-type").render_current(),
        ExplorerSortField::Size => msg!("app-settings-size").render_current(),
        ExplorerSortField::Modified => msg!("app-settings-modified").render_current(),
    }
}

fn sort_direction_label(value: ExplorerSortDirection) -> String {
    match value {
        ExplorerSortDirection::Ascending => msg!("app-settings-ascending").render_current(),
        ExplorerSortDirection::Descending => msg!("app-settings-descending").render_current(),
    }
}
