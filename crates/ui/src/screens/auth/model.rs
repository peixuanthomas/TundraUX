pub use app::{SetupLanguageOption, SetupTimezoneOption};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SetupStep {
    LanguageTime,
    ThemeFrame,
    IconsMotion,
}

impl SetupStep {
    pub(super) const ALL: [Self; 3] = [Self::LanguageTime, Self::ThemeFrame, Self::IconsMotion];

    pub(super) const fn index(self) -> usize {
        self as usize
    }

    pub(super) const fn review_field(self) -> Option<SetupField> {
        match self {
            Self::LanguageTime => Some(SetupField::ReviewLanguageTime),
            Self::ThemeFrame => Some(SetupField::ReviewThemeFrame),
            Self::IconsMotion => None,
        }
    }

    pub(super) fn name(self) -> String {
        match self {
            Self::LanguageTime => i18n::tr!("ui-auth-language-time"),
            Self::ThemeFrame => i18n::tr!("ui-auth-theme-frame"),
            Self::IconsMotion => i18n::tr!("ui-auth-icons-motion"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupField {
    ReviewLanguageTime,
    ReviewThemeFrame,
    Language,
    Timezone,
    ColorMode,
    Theme,
    Border,
    Icons,
    Motion,
    Defaults,
    Back,
    Next,
}

impl SetupField {
    pub(super) const COUNT: usize = Self::Next as usize + 1;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupColorMode {
    Full,
    Classic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupIconSupport {
    Available,
    Unsupported,
    Unresponsive,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetupViewModel {
    pub launch_note: Option<String>,
    pub locked_fields: Vec<SetupField>,
    pub preview_theme: Option<crate::TundraTheme>,
    pub scroll_offset: u16,
    pub step: SetupStep,
    pub last_completed_step: Option<SetupStep>,
    pub languages: Vec<SetupLanguageOption>,
    pub timezones: Vec<SetupTimezoneOption>,
    pub selected_language_index: usize,
    pub selected_timezone_index: usize,
    pub timezone_window_start: usize,
    pub focused_field: SetupField,
    pub create_account: bool,
    pub account_open: bool,
    pub system_timezone: bool,
    pub local_time: String,
    pub color_mode: SetupColorMode,
    pub full_color_available: bool,
    pub border_shape: crate::BorderShape,
    pub color_scheme: usize,
    pub theme_window_start: usize,
    pub icon_support: SetupIconSupport,
    pub icon_assets: Option<crate::RuntimeAsciiAssets>,
    pub image_icons: bool,
    pub reduced_motion: bool,
    pub saving: bool,
    pub error: Option<String>,
}

impl SetupViewModel {
    pub(super) fn defaults_label(&self) -> String {
        i18n::tr!(if self.create_account {
            "ui-auth-default-account"
        } else {
            "ui-auth-use-defaults"
        })
    }

    pub(super) fn next_label(&self) -> String {
        i18n::tr!(if self.step != SetupStep::IconsMotion {
            "ui-auth-next"
        } else if self.create_account {
            "ui-auth-next-account"
        } else {
            "ui-auth-open-home"
        })
    }

    pub(super) fn step_completed(&self, step: SetupStep) -> bool {
        self.last_completed_step
            .is_some_and(|completed| step <= completed)
    }

    pub fn selected_language(&self) -> Option<&SetupLanguageOption> {
        self.languages.get(self.selected_language_index)
    }

    pub fn selected_timezone(&self) -> Option<&SetupTimezoneOption> {
        self.timezones.get(self.selected_timezone_index)
    }

    pub fn field_locked(&self, field: SetupField) -> bool {
        self.locked_fields.contains(&field)
    }

    pub fn field_enabled(&self, field: SetupField) -> bool {
        if self.account_open || self.saving || self.field_locked(field) {
            return false;
        }
        match field {
            SetupField::ReviewLanguageTime => {
                self.step != SetupStep::LanguageTime && self.step_completed(SetupStep::LanguageTime)
            }
            SetupField::ReviewThemeFrame => {
                self.step != SetupStep::ThemeFrame && self.step_completed(SetupStep::ThemeFrame)
            }
            SetupField::Language => {
                self.step == SetupStep::LanguageTime && !self.languages.is_empty()
            }
            SetupField::Timezone => {
                self.step == SetupStep::LanguageTime
                    && !self.system_timezone
                    && !self.timezones.is_empty()
            }
            SetupField::ColorMode | SetupField::Border => self.step == SetupStep::ThemeFrame,
            SetupField::Theme => {
                self.step == SetupStep::ThemeFrame
                    && self.color_mode == SetupColorMode::Full
                    && self.full_color_available
            }
            SetupField::Icons | SetupField::Motion => self.step == SetupStep::IconsMotion,
            SetupField::Defaults | SetupField::Next => true,
            SetupField::Back => self.step != SetupStep::LanguageTime,
        }
    }

    pub fn option_enabled(&self, field: SetupField, index: usize) -> bool {
        self.field_enabled(field)
            && match field {
                SetupField::Language => index < self.languages.len(),
                SetupField::Timezone => index < self.timezones.len(),
                SetupField::ColorMode => index == 1 || (index == 0 && self.full_color_available),
                SetupField::Icons => {
                    index == 1 || (index == 0 && self.icon_support == SetupIconSupport::Available)
                }
                SetupField::Border | SetupField::Motion => index < 2,
                SetupField::Theme => index < ascii_assets::color_schemes().len(),
                SetupField::ReviewLanguageTime
                | SetupField::ReviewThemeFrame
                | SetupField::Defaults
                | SetupField::Back
                | SetupField::Next => index == 0,
            }
    }

    pub fn button_id(&self, field: SetupField, index: usize) -> String {
        match field {
            SetupField::ReviewLanguageTime => "setup.step.language-time",
            SetupField::ReviewThemeFrame => "setup.step.theme-frame",
            SetupField::Language => return format!("setup.language.{index}"),
            SetupField::Timezone => return format!("setup.timezone.{index}"),
            SetupField::ColorMode => ["setup.color.full", "setup.color.classic"][index],
            SetupField::Theme => {
                return format!("setup.theme.{}", ascii_assets::color_schemes()[index].id);
            }
            SetupField::Border => ["setup.border.rounded", "setup.border.square"][index],
            SetupField::Icons => ["setup.icons.image", "setup.icons.ascii"][index],
            SetupField::Motion => ["setup.motion.full", "setup.motion.reduced"][index],
            SetupField::Defaults => "setup.defaults",
            SetupField::Back => "setup.back",
            SetupField::Next if self.step == SetupStep::IconsMotion => "setup.finish",
            SetupField::Next => "setup.continue",
        }
        .into()
    }

    pub(super) fn option_selected(&self, field: SetupField, index: usize) -> bool {
        match field {
            SetupField::Language => index == self.selected_language_index,
            SetupField::Timezone => index == self.selected_timezone_index,
            SetupField::ColorMode => {
                index == usize::from(self.color_mode == SetupColorMode::Classic)
            }
            SetupField::Theme => index == self.color_scheme,
            SetupField::Border => {
                index == usize::from(self.border_shape == crate::BorderShape::Square)
            }
            SetupField::Icons => index == usize::from(!self.shows_image_icons()),
            SetupField::Motion => index == usize::from(self.reduced_motion),
            SetupField::ReviewLanguageTime
            | SetupField::ReviewThemeFrame
            | SetupField::Defaults
            | SetupField::Back
            | SetupField::Next => false,
        }
    }

    pub(super) fn shows_image_icons(&self) -> bool {
        self.image_icons && self.icon_support == SetupIconSupport::Available
    }

    pub fn native_icon_previews_enabled(&self) -> bool {
        !self.account_open
            && self.step == SetupStep::IconsMotion
            && self.color_mode == SetupColorMode::Full
            && self.full_color_available
            && self.shows_image_icons()
            && self
                .icon_assets
                .as_ref()
                .is_some_and(|assets| assets.theme_id() == crate::DEFAULT_THEME_ID)
    }

    pub(super) fn scheme(&self) -> &'static ascii_assets::ColorScheme {
        let schemes = ascii_assets::color_schemes();
        schemes.get(self.color_scheme).unwrap_or(&schemes[0])
    }
}
