use crate::{Draft, FIELD_KEYS, Field as Preference, Setup, Step as SetupStep};
use tundra_sdk::wizard::{
    Action, ActionKind, Appearance, Choice, Field, FieldKind, Graphics, Page, Preview, Step,
    setup_timezone_options,
};
use tundra_sdk::{Text, msg};

impl SetupStep {
    const ALL: [Self; 3] = [Self::LanguageTime, Self::ThemeFrame, Self::IconsMotion];

    fn id(self) -> &'static str {
        match self {
            Self::LanguageTime => "language-time",
            Self::ThemeFrame => "theme-frame",
            Self::IconsMotion => "icons-motion",
        }
    }

    fn label(self) -> Text {
        match self {
            Self::LanguageTime => msg!("app-setup-language-time"),
            Self::ThemeFrame => msg!("app-setup-theme-frame"),
            Self::IconsMotion => msg!("app-setup-icons-motion"),
        }
        .into()
    }

    fn review(self) -> Option<Preference> {
        match self {
            Self::LanguageTime => Some(Preference::ReviewLanguageTime),
            Self::ThemeFrame => Some(Preference::ReviewThemeFrame),
            Self::IconsMotion => None,
        }
    }
}

impl Preference {
    pub(super) const NAVIGATION: [Self; 5] = [
        Self::ReviewLanguageTime,
        Self::ReviewThemeFrame,
        Self::Defaults,
        Self::Back,
        Self::Next,
    ];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::ReviewLanguageTime => "SetupReviewLanguageTime",
            Self::ReviewThemeFrame => "SetupReviewThemeFrame",
            Self::Language => "SetupLanguage",
            Self::Timezone => "SetupTimezone",
            Self::ColorMode => "SetupColorMode",
            Self::Theme => "SetupTheme",
            Self::Border => "SetupBorder",
            Self::Icons => "SetupIcons",
            Self::Motion => "SetupMotion",
            Self::Defaults => "SetupDefaults",
            Self::Back => "SetupBack",
            Self::Next => "SetupNext",
        }
    }
}

const PREFS: &[&str] = &[
    FIELD_KEYS[0].0,
    FIELD_KEYS[1].0,
    FIELD_KEYS[2].0,
    FIELD_KEYS[3].0,
    FIELD_KEYS[4].0,
    FIELD_KEYS[5].0,
    FIELD_KEYS[6].0,
    "appearance.border_color",
    "appearance.accent_color",
];

impl Setup {
    pub(super) fn wizard_page(&self) -> Page {
        let classic =
            self.draft.classic || (!self.choices.full_color && !self.locked(Preference::ColorMode));
        let images = self.draft.images && self.choices.graphics == Graphics::Available;
        let timezones = setup_timezone_options();
        let zone = timezones.get(self.draft.timezone);
        let zone_id = self.timezones.get(self.draft.timezone).cloned();
        let actions = self.actions();
        let preview = match self.step {
            SetupStep::LanguageTime => Preview::Clock {
                title: msg!("app-setup-clock-preview").into(),
                unavailable: msg!("app-setup-time-unavailable").into(),
                zone: if self.system_timezone() {
                    msg!("app-setup-system-timezone").into()
                } else {
                    zone.map(|zone| zone.localized_name())
                        .or_else(|| zone_id.clone().map(Text::from))
                        .unwrap_or_else(|| msg!("app-setup-no-timezone-selected").into())
                },
                timezone_id: zone_id.clone(),
                system: self.system_timezone(),
            },
            SetupStep::ThemeFrame => Preview::Window {
                title: msg!("app-setup-window-preview").into(),
                caption: msg!("app-setup-window-preview-title").into(),
                content: msg!("app-setup-window-preview-content").into(),
                action: msg!("app-setup-window-preview-active").into(),
                border: msg!("app-setup-border-color").into(),
                accent: msg!("app-setup-accent-color").into(),
            },
            SetupStep::IconsMotion => Preview::Icons {
                title: msg!("app-setup-app-preview").into(),
                motion_title: msg!("app-setup-motion-preview").into(),
                motion_description: if self.draft.reduced_motion {
                    msg!("app-setup-motion-immediate").into()
                } else {
                    msg!("app-setup-motion-transition").into()
                },
                reduced_motion: self.draft.reduced_motion,
                images: images && !classic && self.choices.full_color,
                samples: [
                    ("builtin.explorer", msg!("app-setup-sample-explorer").into()),
                    ("builtin.settings", msg!("app-setup-sample-settings").into()),
                ],
            },
        };
        let fields = self
            .fields()
            .iter()
            .map(|&field| {
                let enabled = |index| actions[field as usize].contains(&index);
                use Preference::*;
                let Draft {
                    language,
                    timezone,
                    square,
                    theme,
                    reduced_motion,
                    ..
                } = self.draft;
                let mut kind = FieldKind::Choices {
                    cycle: true,
                    arrows_wrap: true,
                };
                let mut note = None;
                let selected;
                let label;
                let mut choices = match field {
                    Language => {
                        kind = FieldKind::Choices {
                            cycle: false,
                            arrows_wrap: true,
                        };
                        label = msg!("app-setup-display-language").into();
                        selected = language;
                        if self.choices.languages.is_empty() {
                            note = Some(msg!("app-setup-no-languages-available").into());
                        } else if self.locked(Language) {
                            kind = FieldKind::Summary;
                        }
                        self.choices
                            .languages
                            .iter()
                            .enumerate()
                            .map(|(index, option)| Choice {
                                value: option.code.clone(),
                                automation_id: format!("setup.language.{index}"),
                                label: option.label.as_str().into(),
                                enabled: enabled(index),
                            })
                            .collect()
                    }
                    Timezone => {
                        kind = if self.locked(Timezone) || self.system_timezone() {
                            FieldKind::Summary
                        } else {
                            FieldKind::List
                        };
                        selected = timezone;
                        if self.system_timezone() {
                            label = msg!("app-setup-timezone").into();
                            note = Some(msg!("app-setup-system-timezone").into());
                            Vec::new()
                        } else {
                            label = msg!("app-setup-display-timezone").into();
                            if self.timezones.is_empty() {
                                note = Some(msg!("app-setup-no-timezones-available").into());
                            }
                            self.timezones
                                .iter()
                                .enumerate()
                                .map(|(index, id)| Choice {
                                    value: id.clone(),
                                    automation_id: format!("setup.timezone.{index}"),
                                    label: msg!(
                                        "app-setup-timezone-item",
                                        name = timezones
                                            .get(index)
                                            .map(|zone| zone.localized_name())
                                            .unwrap_or_else(|| id.as_str().into()),
                                        id = id.as_str()
                                    )
                                    .into(),
                                    enabled: enabled(index),
                                })
                                .collect()
                        }
                    }
                    ColorMode => {
                        label = msg!("app-setup-color-mode").into();
                        selected = usize::from(classic);
                        switches(
                            "color",
                            [
                                ("full", msg!("app-setup-color-full").into()),
                                ("classic", msg!("app-setup-color-classic").into()),
                            ],
                            enabled,
                        )
                    }
                    Theme => {
                        label = msg!("app-setup-full-color-theme").into();
                        kind = if classic || !self.choices.full_color || self.locked(Theme) {
                            FieldKind::Summary
                        } else {
                            FieldKind::List
                        };
                        selected = theme;
                        self.choices
                            .themes
                            .iter()
                            .enumerate()
                            .map(|(index, id)| Choice {
                                value: id.clone(),
                                automation_id: format!("setup.theme.{id}"),
                                label: msg!(format!("color-scheme-{id}")).into(),
                                enabled: enabled(index),
                            })
                            .collect()
                    }
                    Border => {
                        label = msg!("app-setup-frame-shape").into();
                        selected = usize::from(square);
                        switches(
                            "border",
                            [
                                ("rounded", msg!("app-setup-rounded").into()),
                                ("square", msg!("app-setup-square").into()),
                            ],
                            enabled,
                        )
                    }
                    Icons => {
                        label = msg!("app-setup-app-icons").into();
                        selected = usize::from(!images);
                        note = match self.choices.graphics {
                            Graphics::Available if images && classic => {
                                Some(msg!("app-setup-classic-image-preview").into())
                            }
                            Graphics::Available => None,
                            Graphics::Unsupported => {
                                Some(msg!("app-setup-images-unsupported").into())
                            }
                            Graphics::Unresponsive => {
                                Some(msg!("app-setup-images-unresponsive").into())
                            }
                        };
                        switches(
                            "icons",
                            [
                                ("image", msg!("app-setup-image-icons").into()),
                                ("ascii", msg!("app-setup-ascii-icons").into()),
                            ],
                            enabled,
                        )
                    }
                    Motion => {
                        label = msg!("app-setup-page-transitions").into();
                        selected = usize::from(reduced_motion);
                        switches(
                            "motion",
                            [
                                ("full", msg!("app-setup-full-motion").into()),
                                ("reduced", msg!("app-setup-reduced-motion").into()),
                            ],
                            enabled,
                        )
                    }
                    _ => unreachable!("navigation actions are presented separately"),
                };
                let selected = choices.get(selected).map(|choice| choice.value.clone());
                if kind == FieldKind::Summary {
                    choices.retain(|choice| Some(&choice.value) == selected.as_ref());
                }
                Field {
                    id: field.id(),
                    label,
                    kind,
                    choices,
                    selected,
                    note,
                }
            })
            .collect();
        let make_action = |field: Preference, automation_id, label, command, kind| Action {
            id: field.id(),
            automation_id,
            label,
            command,
            kind,
            enabled: !actions[field as usize].is_empty(),
        };
        let steps = SetupStep::ALL
            .into_iter()
            .map(|step| Step {
                id: step.id(),
                label: step.label(),
                complete: self.completed.is_some_and(|complete| step <= complete),
                review: step.review().map(|field| {
                    make_action(
                        field,
                        if step == SetupStep::LanguageTime {
                            "setup.step.language-time"
                        } else {
                            "setup.step.theme-frame"
                        },
                        step.label(),
                        None,
                        ActionKind::Auxiliary,
                    )
                }),
            })
            .collect();
        let mut navigation = vec![make_action(
            Preference::Defaults,
            "setup.defaults",
            msg!("app-setup-use-defaults").into(),
            Some("defaults"),
            ActionKind::Auxiliary,
        )];
        if self.step != SetupStep::LanguageTime {
            navigation.push(make_action(
                Preference::Back,
                "setup.back",
                msg!("app-setup-touch-back").into(),
                Some("back"),
                ActionKind::Previous,
            ));
        }
        let (id, label) = if self.step == SetupStep::IconsMotion {
            ("setup.finish", msg!("app-setup-open-home"))
        } else {
            ("setup.continue", msg!("app-setup-next"))
        };
        navigation.push(make_action(
            Preference::Next,
            id,
            label.into(),
            Some("submit"),
            ActionKind::Primary,
        ));
        let mut visible_locks: Vec<_> = FIELD_KEYS
            .iter()
            .filter_map(|(key, field)| {
                (self.fields().contains(field) && self.choices.locked.contains(key)).then_some(*key)
            })
            .collect();
        if self.step == SetupStep::ThemeFrame {
            visible_locks.extend(
                PREFS[7..]
                    .iter()
                    .copied()
                    .filter(|key| self.choices.locked.contains(key)),
            );
        }
        Page {
            id: "setup",
            title: msg!("app-setup-name").into(),
            step: self.step.id(),
            heading: match self.step {
                SetupStep::LanguageTime => msg!("app-setup-choose-language-time"),
                SetupStep::ThemeFrame => msg!("app-setup-choose-theme-frame"),
                SetupStep::IconsMotion => msg!("app-setup-choose-icons-motion"),
            }
            .into(),
            steps,
            fields,
            actions: navigation,
            preview,
            appearance: Some(Appearance {
                scheme: self.choices.themes.get(self.draft.theme).cloned(),
                full_color: !classic && self.choices.full_color,
                square: self.draft.square,
            }),
            initial_notice: Some(msg!("app-setup-intro").into()),
            complete_notice: Some(msg!("app-setup-complete").into()),
            save_failed: Some(msg!("app-setup-save-failed").into()),
            saving: self.saving,
            status: self.saving.then(|| msg!("app-setup-saving").into()),
            error: self
                .error
                .as_ref()
                .map(|error| msg!("app-setup-error", error = error).into()),
            preference_keys: PREFS,
            visible_locks,
            language: self.language().to_owned(),
        }
    }
}

fn switches(
    prefix: &str,
    values: [(&str, Text); 2],
    enabled: impl Fn(usize) -> bool,
) -> Vec<Choice> {
    values
        .into_iter()
        .enumerate()
        .map(|(index, (value, label))| Choice {
            value: value.into(),
            automation_id: format!("setup.{prefix}.{value}"),
            label,
            enabled: enabled(index),
        })
        .collect()
}
