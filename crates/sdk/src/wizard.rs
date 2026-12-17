//! Editable choices and save results for a first-run preferences wizard.
use crate::{RequestId, Template, Text};

mod catalog;
pub use catalog::{
    SetupLanguageOption, SetupTimezoneOption, setup_language_options, setup_timezone_options,
};

pub struct WizardTemplate;

impl Template for WizardTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    #[default]
    LanguageTime,
    ThemeFrame,
    IconsMotion,
}

impl Step {
    pub const ALL: [Self; 3] = [Self::LanguageTime, Self::ThemeFrame, Self::IconsMotion];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn review_field(self) -> Option<Field> {
        match self {
            Self::LanguageTime => Some(Field::ReviewLanguageTime),
            Self::ThemeFrame => Some(Field::ReviewThemeFrame),
            Self::IconsMotion => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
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

impl Field {
    pub const COUNT: usize = Self::Next as usize + 1;
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Draft {
    pub language: usize,
    pub timezone: usize,
    pub classic: bool,
    pub theme: usize,
    pub square: bool,
    pub images: bool,
    pub reduced_motion: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Choices {
    pub languages: Vec<String>,
    pub themes: Vec<String>,
    pub local_time: bool,
    pub timezone_override: bool,
    pub full_color: bool,
    pub images: bool,
    pub locked: Vec<Field>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Preferences {
    pub language: String,
    pub timezone: Option<String>,
    pub theme: Option<String>,
    pub classic: bool,
    pub square: bool,
    pub images: bool,
    pub reduced_motion: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Environment {
    pub current: Preferences,
    pub active_language: String,
    pub default_images: bool,
    pub external_config: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Load(Environment),
    Initialize(Draft),
    Configure(Choices),
    Choose { field: Field, index: usize },
    Adjust(Field, isize),
    LanguageChanged(usize),
    Saved(RequestId, Result<(), Text>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    PreviewLanguage(usize),
    Save {
        request: RequestId,
        preferences: Preferences,
    },
    Complete,
}

pub type Actions = [std::ops::Range<usize>; Field::COUNT];

pub struct Page<'a> {
    pub id: &'static str,
    pub title: Text,
    pub step: Step,
    pub fields: &'static [Field],
    pub actions: Actions,
    pub samples: [&'static str; 2],
    pub completed: Option<Step>,
    pub draft: Draft,
    pub language: &'a str,
    pub system_timezone: bool,
    pub extra_timezone: Option<&'a str>,
    pub saving: bool,
    pub error: Option<&'a Text>,
}

impl Page<'_> {
    pub fn timezones(&self) -> Vec<SetupTimezoneOption> {
        let mut options = setup_timezone_options();
        if let Some(id) = self.extra_timezone {
            options.push(SetupTimezoneOption {
                id: id.into(),
                label: id.into(),
                description: String::new(),
                longitude: 0.0,
                latitude: 0.0,
            });
        }
        options
    }
}
