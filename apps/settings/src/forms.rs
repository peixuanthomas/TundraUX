use tundra_sdk::{
    Text, msg,
    settings::{
        AutoAdminPolicy, BrowserField, DEFAULT_SCREEN_TIMEOUT_SECONDS, Field, Group,
        MAX_EDITOR_EXPLORER_OPEN_EXTENSION_LEN, MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS, Picker,
        StatusTextAlignment,
        forms::{FormRules, PickerAccess, Reset},
        normalize_editor_explorer_open_extension,
    },
};

const WEATHER_LOCATION_MAX_LEN: usize = 120;
// Each suffix can have a leading dot and a comma-space separator.
const EDITOR_EXTENSIONS_INPUT_MAX_LEN: usize =
    MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS * (MAX_EDITOR_EXPLORER_OPEN_EXTENSION_LEN + 3);
pub const SCREEN_TIMEOUT_OPTIONS: &[u64] = &[0, 30, 60, 120, 300, 600, 1800];

pub const TOP_BAR_ALIGNMENTS: [StatusTextAlignment; 3] = [
    StatusTextAlignment::Left,
    StatusTextAlignment::Center,
    StatusTextAlignment::Right,
];
pub const AUTO_ADMIN_POLICIES: [AutoAdminPolicy; 3] = [
    AutoAdminPolicy::Deny,
    AutoAdminPolicy::Manual,
    AutoAdminPolicy::Automatic,
];

pub fn status_alignment_label(alignment: StatusTextAlignment) -> String {
    match alignment {
        StatusTextAlignment::Left => msg!("app-settings-top-bar-align-left").render_current(),
        StatusTextAlignment::Center => msg!("app-settings-top-bar-align-center").render_current(),
        StatusTextAlignment::Right => msg!("app-settings-top-bar-align-right").render_current(),
    }
}

pub fn timeout_index(seconds: u64) -> usize {
    SCREEN_TIMEOUT_OPTIONS
        .iter()
        .position(|&value| value == seconds)
        .or_else(|| {
            SCREEN_TIMEOUT_OPTIONS
                .iter()
                .position(|&value| value == DEFAULT_SCREEN_TIMEOUT_SECONDS)
        })
        .unwrap()
}

pub fn timeout_label(timeout: u64) -> String {
    match timeout {
        0 => msg!("app-settings-screen-timeout-never").render_current(),
        seconds if seconds % 60 == 0 => {
            msg!("app-settings-screen-timeout-minutes", value = seconds / 60).render_current()
        }
        seconds => msg!("app-settings-screen-timeout-seconds", value = seconds).render_current(),
    }
}

pub fn color_error() -> Text {
    msg!("app-settings-invalid-custom-color").into()
}

pub fn validate_color(input: &str) -> Option<Text> {
    (input.len() > 7 || !input.chars().all(|c| c == '#' || c.is_ascii_hexdigit())).then(color_error)
}

pub fn validate_weather(input: &str) -> Option<Text> {
    if !input.chars().all(is_weather_location_character) {
        Some(msg!("app-settings-weather-characters").into())
    } else if input.len() > WEATHER_LOCATION_MAX_LEN {
        Some(
            msg!(
                "app-settings-weather-limit",
                limit = WEATHER_LOCATION_MAX_LEN
            )
            .into(),
        )
    } else {
        None
    }
}

pub fn weather_location(input: &str) -> Option<String> {
    let value = input.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

pub fn weather_confirmation(input: &str) -> Option<(Text, Text)> {
    let location = weather_location(input)?;
    Some((
        msg!("app-settings-confirm-weather").into(),
        msg!(
            "app-settings-weather-confirmation",
            location = format!("{location:?}")
        )
        .into(),
    ))
}

pub fn validate_extensions(input: &str) -> Option<Text> {
    if !input.chars().all(is_editor_extension_input_character) {
        Some(msg!("app-settings-suffix-characters").into())
    } else if input.len() > EDITOR_EXTENSIONS_INPUT_MAX_LEN {
        Some(
            msg!(
                "app-settings-suffix-limit",
                limit = EDITOR_EXTENSIONS_INPUT_MAX_LEN
            )
            .into(),
        )
    } else {
        None
    }
}

pub fn validate_server(input: &str, limit: usize) -> Option<Text> {
    (input.len() > limit).then(|| msg!("app-settings-server-limit", limit = limit).into())
}

fn reset_confirmation(reset: Reset) -> (Text, Text) {
    match reset {
        Reset::Settings => (
            msg!("app-settings-reset-all").into(),
            msg!("app-settings-reset-all-confirm").into(),
        ),
        Reset::UserData => (
            msg!("app-settings-reset-data").into(),
            msg!("app-settings-reset-data-confirm").into(),
        ),
    }
}
pub fn picker_access(kind: Picker, default_theme: bool, true_color: bool) -> PickerAccess {
    match kind {
        Picker::Theme | Picker::DefaultThemeIcons if !default_theme => {
            PickerAccess::Error(msg!("app-settings-icon-theme-only").into())
        }
        Picker::ColorScheme if !true_color => PickerAccess::Unavailable,
        Picker::ColorScheme
        | Picker::BrowserSearchEngine
        | Picker::Theme
        | Picker::DefaultThemeIcons
        | Picker::BorderColor
        | Picker::AccentColor => PickerAccess::Personal,
        _ => PickerAccess::Global,
    }
}

pub fn browser_selection(current: Field, groups: &[Group]) -> Field {
    let mut fields = groups
        .iter()
        .flat_map(|group| &group.items)
        .map(|item| item.field);
    if !matches!(current, Field::Browser(_)) || fields.clone().any(|field| field == current) {
        return current;
    }
    fields
        .find(|field| {
            !matches!(
                field,
                Field::Browser(
                    BrowserField::SearchEngine
                        | BrowserField::RestoreTabs
                        | BrowserField::ClearSites
                        | BrowserField::DeleteData
                )
            )
        })
        .unwrap_or(Field::Browser(BrowserField::SearchEngine))
}

fn is_weather_location_character(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || matches!(character, ' ' | ',' | '.' | '-' | '\'' | '/' | '(' | ')')
}

fn is_editor_extension_input_character(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || character.is_ascii_whitespace()
        || matches!(character, '.' | ',' | ';' | '_' | '-' | '+')
}

pub fn parse_extensions(value: &str) -> Result<Vec<String>, Text> {
    let mut extensions = Vec::new();
    for raw in value.split(|character: char| {
        character == ',' || character == ';' || character.is_ascii_whitespace()
    }) {
        if raw.is_empty() {
            continue;
        }
        let Some(extension) = normalize_editor_explorer_open_extension(raw) else {
            return Err(msg!("app-settings-invalid-suffix", suffix = format!("{raw:?}")).into());
        };
        if extensions.contains(&extension) {
            continue;
        }
        if extensions.len() >= MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS {
            return Err(msg!(
                "app-settings-suffix-count-limit",
                limit = MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS
            )
            .into());
        }
        extensions.push(extension);
    }
    Ok(extensions)
}

pub fn format_extensions(extensions: &[String]) -> String {
    extensions
        .iter()
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn storage_key(field: Field) -> Option<&'static str> {
    use Field::*;
    Some(match field {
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
        _ => return None,
    })
}

pub const RULES: FormRules = FormRules {
    timeout_options: SCREEN_TIMEOUT_OPTIONS,
    top_bar_alignments: &TOP_BAR_ALIGNMENTS,
    auto_admin_policies: &AUTO_ADMIN_POLICIES,
    status_alignment_label,
    timeout_index,
    timeout_label,
    color_error,
    validate_color,
    validate_weather,
    weather_location,
    weather_confirmation,
    validate_extensions,
    validate_server,
    reset_confirmation,
    picker_access,
    browser_search_label: super::browser::search_engine_label,
    browser_selection,
    parse_extensions,
    format_extensions,
    storage_key,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_list_round_trips_and_counts_unique_normalized_suffixes() {
        let extensions = parse_extensions(" .MD ; rs, d.ts  md .Rs C++").unwrap();
        assert_eq!(extensions, ["md", "rs", "d.ts", "c++"]);
        assert_eq!(
            parse_extensions(&format_extensions(&extensions)).unwrap(),
            extensions
        );
        assert!(parse_extensions(", ; ").unwrap().is_empty());
        for suffix in ["a..b", "bad/path", "md."] {
            assert!(parse_extensions(suffix).is_err());
        }
        let full = (0..MAX_EDITOR_EXPLORER_OPEN_EXTENSIONS)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(",");
        assert!(parse_extensions(&format!("{full},.0")).is_ok());
        assert!(parse_extensions(&format!("{full},extra")).is_err());
    }

    #[test]
    fn drafts_preserve_partial_values_but_reject_invalid_characters_and_limits() {
        assert!(validate_color("#aBc").is_none());
        assert!(validate_color("#abcdef0").is_some());
        assert!(validate_color("#1g").is_some());
        assert!(validate_weather("O'Fallon, MO").is_none());
        assert!(validate_weather(&"x".repeat(121)).is_some());
        assert!(validate_weather("Shanghai?").is_some());
        assert!(validate_server("abc", 3).is_none());
        assert!(validate_server("abcd", 3).is_some());
        assert!(validate_extensions("d.ts;C++, md").is_none());
        assert!(validate_extensions("/home").is_some());
        assert!(validate_extensions(&"x".repeat(EDITOR_EXTENSIONS_INPUT_MAX_LEN + 1)).is_some());
    }

    #[test]
    fn timeout_selection_falls_back_to_the_storage_default() {
        for (index, &seconds) in SCREEN_TIMEOUT_OPTIONS.iter().enumerate() {
            assert_eq!(timeout_index(seconds), index);
        }
        assert_eq!(
            SCREEN_TIMEOUT_OPTIONS[timeout_index(17)],
            DEFAULT_SCREEN_TIMEOUT_SECONDS
        );
    }

    #[test]
    fn picker_access_distinguishes_personal_choices_from_global_writes() {
        use PickerAccess::*;
        assert!(matches!(
            picker_access(Picker::Theme, false, true),
            Error(_)
        ));
        assert!(matches!(
            picker_access(Picker::DefaultThemeIcons, false, true),
            Error(_)
        ));
        assert!(matches!(
            picker_access(Picker::ColorScheme, true, false),
            Unavailable
        ));
        assert!(matches!(
            picker_access(Picker::BrowserSearchEngine, true, false),
            Personal
        ));
        assert!(matches!(
            picker_access(Picker::Language, true, true),
            Global
        ));
    }

    #[test]
    fn browser_refresh_keeps_visible_fields_or_picks_an_engine_action() {
        use BrowserField::*;
        use Field::Browser;
        let groups = crate::browser::groups(&Default::default());
        assert_eq!(
            browser_selection(Browser(RestoreTabs), &groups),
            Browser(RestoreTabs)
        );
        assert_eq!(
            browser_selection(Field::ApplicationList, &groups),
            Field::ApplicationList
        );
        assert_eq!(
            browser_selection(Browser(CancelJob), &groups),
            groups[1].items[0].field
        );
        assert_eq!(
            browser_selection(Browser(CancelJob), &[]),
            Browser(SearchEngine)
        );
    }

    #[test]
    fn blank_weather_resets_without_confirmation_and_resets_keep_their_own_prompts() {
        assert_eq!(weather_location("   "), None);
        assert!(weather_confirmation("   ").is_none());
        for code in ["en-US", "zh-CN"] {
            crate::RESOURCES
                .with_language(code, || {
                    let (_, prompt) = weather_confirmation("  Dublin  ").unwrap();
                    assert!(prompt.render_current().contains("\"Dublin\""));
                    let all = reset_confirmation(Reset::Settings);
                    let data = reset_confirmation(Reset::UserData);
                    assert_ne!(all.1.render_current(), data.1.render_current());
                    assert_ne!(timeout_label(60), timeout_label(120));
                })
                .unwrap();
        }
    }
}
