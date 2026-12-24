use tundra_sdk::wizard::{
    Action, ActionKind, Appearance, Choice, Field, FieldKind, Page, Preview, Step,
};

pub fn sample_model(step: &str) -> ui::SetupViewModel {
    let step = match step {
        "theme-frame" => "theme-frame",
        "icons-motion" => "icons-motion",
        _ => "language-time",
    };
    let mut page = Page::new("setup", i18n::msg!("app-setup-name"), step, step);
    page.steps = [
        (
            "language-time",
            "app-setup-language-time",
            Some(("SetupReviewLanguageTime", "setup.step.language-time")),
        ),
        (
            "theme-frame",
            "app-setup-theme-frame",
            Some(("SetupReviewThemeFrame", "setup.step.theme-frame")),
        ),
        ("icons-motion", "app-setup-icons-motion", None),
    ]
    .into_iter()
    .map(|(id, text, review)| Step {
        id,
        label: i18n::msg!(text).into(),
        complete: false,
        review: review
            .map(|(id, automation_id)| navigation(id, automation_id, text, ActionKind::Auxiliary)),
    })
    .collect();
    page.actions = vec![navigation(
        "SetupDefaults",
        "setup.defaults",
        "app-setup-use-defaults",
        ActionKind::Auxiliary,
    )];
    if step != "language-time" {
        page.actions.push(navigation(
            "SetupBack",
            "setup.back",
            "app-setup-touch-back",
            ActionKind::Previous,
        ));
    }
    page.actions.push(navigation(
        "SetupNext",
        "setup.continue",
        "app-setup-next",
        ActionKind::Primary,
    ));
    page.appearance = Some(Appearance {
        scheme: Some(ascii_assets::color_schemes()[0].id.clone()),
        full_color: true,
        square: false,
    });
    match step {
        "language-time" => {
            page.fields = vec![
                Field {
                    id: "SetupLanguage",
                    label: i18n::msg!("app-setup-display-language").into(),
                    kind: FieldKind::Choices {
                        cycle: false,
                        arrows_wrap: true,
                    },
                    choices: ui::setup_language_options()
                        .into_iter()
                        .enumerate()
                        .map(|(index, option)| Choice {
                            value: option.code,
                            automation_id: format!("setup.language.{index}"),
                            label: option.label.into(),
                            enabled: true,
                        })
                        .collect(),
                    selected: Some("en-US".into()),
                    note: None,
                },
                Field {
                    id: "SetupTimezone",
                    label: i18n::msg!("app-setup-display-timezone").into(),
                    kind: FieldKind::List,
                    choices: ui::setup_timezone_options()
                        .into_iter()
                        .enumerate()
                        .map(|(index, option)| Choice {
                            label: i18n::msg!(
                                "app-setup-timezone-item",
                                name = option.localized_name(),
                                id = option.id.as_str()
                            )
                            .into(),
                            value: option.id,
                            automation_id: format!("setup.timezone.{index}"),
                            enabled: true,
                        })
                        .collect(),
                    selected: Some("Asia/Tokyo".into()),
                    note: None,
                },
            ];
            page.preview = Preview::Clock {
                title: i18n::msg!("app-setup-clock-preview").into(),
                unavailable: i18n::msg!("app-setup-time-unavailable").into(),
                zone: "Tokyo".into(),
                timezone_id: Some("Asia/Tokyo".into()),
                system: false,
            };
        }
        "theme-frame" => {
            page.fields = vec![
                switches(
                    "SetupColorMode",
                    "color",
                    "settings-color-mode",
                    [
                        ("full", "settings-color-full"),
                        ("classic", "settings-color-classic"),
                    ],
                ),
                Field {
                    id: "SetupTheme",
                    label: i18n::msg!("app-setup-full-color-theme").into(),
                    kind: FieldKind::List,
                    choices: ascii_assets::color_schemes()
                        .iter()
                        .map(|scheme| Choice {
                            value: scheme.id.clone(),
                            automation_id: format!("setup.theme.{}", scheme.id),
                            label: i18n::msg!(format!("color-scheme-{}", scheme.id)).into(),
                            enabled: true,
                        })
                        .collect(),
                    selected: Some(ascii_assets::color_schemes()[0].id.clone()),
                    note: None,
                },
                switches(
                    "SetupBorder",
                    "border",
                    "app-setup-frame-shape",
                    [
                        ("rounded", "app-setup-rounded"),
                        ("square", "app-setup-square"),
                    ],
                ),
            ];
            page.preview = Preview::Window {
                title: i18n::msg!("app-setup-window-preview").into(),
                caption: i18n::msg!("app-setup-window-preview-title").into(),
                content: i18n::msg!("app-setup-window-preview-content").into(),
                action: i18n::msg!("app-setup-window-preview-active").into(),
                border: i18n::msg!("settings-border-color").into(),
                accent: i18n::msg!("settings-accent-color").into(),
            };
        }
        _ => {
            page.fields = vec![
                switches(
                    "SetupIcons",
                    "icons",
                    "app-setup-app-icons",
                    [
                        ("image", "settings-image-icons"),
                        ("ascii", "settings-ascii-icons"),
                    ],
                ),
                switches(
                    "SetupMotion",
                    "motion",
                    "app-setup-page-transitions",
                    [
                        ("full", "app-setup-full-motion"),
                        ("reduced", "app-setup-reduced-motion"),
                    ],
                ),
            ];
            page.preview = Preview::Icons {
                title: i18n::msg!("app-setup-app-preview").into(),
                motion_title: i18n::msg!("app-setup-motion-preview").into(),
                motion_description: i18n::msg!("app-setup-motion-transition").into(),
                reduced_motion: false,
                images: true,
                samples: [
                    ("builtin.explorer", "Explorer".into()),
                    ("builtin.settings", "Settings".into()),
                ],
            };
        }
    }
    let mut model = ui::SetupViewModel::new(page);
    model.local_time = "16:42".into();
    if let Some(field) = model.page.field("SetupTimezone") {
        model
            .interaction
            .list_offsets
            .insert(field.id, field.selected_index().unwrap().saturating_sub(2));
    }
    model
}

fn navigation(
    id: &'static str,
    automation_id: &'static str,
    text: &str,
    kind: ActionKind,
) -> Action {
    Action {
        id,
        automation_id,
        label: i18n::msg!(text).into(),
        kind,
        enabled: true,
        command: None,
    }
}

fn switches(id: &'static str, prefix: &str, label: &str, choices: [(&str, &str); 2]) -> Field {
    Field {
        id,
        label: i18n::msg!(label).into(),
        kind: FieldKind::Choices {
            cycle: true,
            arrows_wrap: true,
        },
        choices: choices
            .map(|(value, label)| Choice {
                value: value.into(),
                automation_id: format!("setup.{prefix}.{value}"),
                label: i18n::msg!(label).into(),
                enabled: true,
            })
            .into(),
        selected: Some(choices[0].0.into()),
        note: None,
    }
}
