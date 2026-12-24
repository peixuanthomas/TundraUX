#![doc = include_str!("../README.md")]

mod help;
mod page;
pub use help::help;

use tundra_sdk::wizard::{
    Capabilities, Effect, Environment, Event, Graphics, Page, Preferences, WizardTemplate,
    setup_timezone_options,
};
use tundra_sdk::{App, Close, Instance, Launch, RequestId, Text, msg};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/setup.ftl"),
    chinese: include_str!("../locales/zh-CN/setup.ftl"),
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    #[default]
    LanguageTime,
    ThemeFrame,
    IconsMotion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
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

const FIELD_KEYS: [(&str, Field); 7] = [
    ("language", Field::Language),
    ("timezone", Field::Timezone),
    ("appearance.color_mode", Field::ColorMode),
    ("appearance.color_scheme", Field::Theme),
    ("appearance.border_shape", Field::Border),
    ("appearance.icon_display_mode", Field::Icons),
    ("appearance.motion_preference", Field::Motion),
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Draft {
    language: usize,
    timezone: usize,
    classic: bool,
    theme: usize,
    square: bool,
    images: bool,
    reduced_motion: bool,
}

type Actions = [std::ops::Range<usize>; Field::Next as usize + 1];

pub fn create() -> Instance<WizardTemplate> {
    Instance::new(Setup::new())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Setup {
    step: Step,
    completed: Option<Step>,
    draft: Draft,
    choices: Capabilities,
    environment: Environment,
    timezones: Vec<String>,
    extra_timezone: Option<String>,
    request: RequestId,
    saving: bool,
    finished: bool,
    error: Option<Text>,
}

impl Setup {
    fn new() -> Self {
        Self {
            timezones: setup_timezone_options()
                .into_iter()
                .map(|option| option.id)
                .collect(),
            ..Default::default()
        }
    }

    fn load(&mut self, env: Environment) {
        let current = &env.current;
        let mut timezones = std::mem::take(&mut self.timezones);
        if self.extra_timezone.is_some() {
            timezones.pop();
        }
        let extra_timezone = current
            .timezone
            .as_ref()
            .filter(|id| self.choices.timezone_override && !timezones.contains(id))
            .cloned();
        if let Some(id) = &extra_timezone {
            timezones.push(id.clone());
        }
        let draft = Draft {
            language: self
                .choices
                .languages
                .iter()
                .position(|option| option.code == env.active_language)
                .unwrap_or(0),
            timezone: timezones
                .iter()
                .position(|id| Some(id) == current.timezone.as_ref())
                .unwrap_or(0),
            theme: self
                .choices
                .themes
                .iter()
                .position(|id| Some(id) == current.theme.as_ref())
                .unwrap_or(0),
            square: current.square,
            classic: current.classic,
            reduced_motion: current.reduced_motion,
            images: if env.external_config || self.locked(Field::Icons) {
                current.images
            } else {
                env.default_images
            },
        };
        *self = Self {
            environment: env,
            timezones,
            extra_timezone,
            draft,
            choices: std::mem::take(&mut self.choices),
            request: self.request,
            ..Default::default()
        };
    }

    fn system_timezone(&self) -> bool {
        self.choices.local_time && !self.choices.timezone_override
    }

    fn timezone_count(&self) -> usize {
        if self.system_timezone() {
            0
        } else {
            self.timezones.len()
        }
    }

    fn language(&self) -> &str {
        let env = &self.environment;
        if self.locked(Field::Language) {
            return &env.current.language;
        }
        self.choices
            .languages
            .get(self.draft.language)
            .or_else(|| self.choices.languages.first())
            .map_or("en-US", |option| option.code.as_str())
    }

    fn preferences(&self, defaults: bool) -> Preferences {
        let env = &self.environment;
        let mut result = env.current.clone();
        result.language = self.language().into();
        if self.system_timezone() {
            result.timezone = None;
        } else if !self.locked(Field::Timezone) {
            result.timezone = self
                .timezones
                .get(self.draft.timezone)
                .or_else(|| self.timezones.first())
                .cloned();
        }
        if defaults {
            if !env.external_config && result.theme.is_none() {
                result.theme = self.choices.themes.first().cloned();
            }
            if !env.external_config {
                result.images = env.default_images;
            }
        } else {
            if !env.external_config || result.theme.is_some() || self.draft.theme != 0 {
                result.theme = self.choices.themes.get(self.draft.theme).cloned();
            }
            result.classic = self.draft.classic;
            result.square = self.draft.square;
            result.reduced_motion = self.draft.reduced_motion;
            result.images = self.draft.images;
        }
        // A terminal fallback must not write an omitted field into an external file.
        if self.locked(Field::Icons) {
            result.images = env.current.images;
        } else if self.choices.graphics != Graphics::Available
            && !(env.external_config && result.images == env.current.images)
        {
            result.images = false;
        }
        result
    }

    fn fields(&self) -> &'static [Field] {
        use Field::*;
        match self.step {
            Step::LanguageTime => &[Language, Timezone],
            Step::ThemeFrame => &[ColorMode, Theme, Border],
            Step::IconsMotion => &[Icons, Motion],
        }
    }

    fn actions(&self) -> Actions {
        use Field::*;
        use Step::*;
        let mut actions: Actions = Default::default();
        if self.saving || self.finished {
            return actions;
        }
        let choices = &self.choices;
        for &field in self.fields() {
            if !self.locked(field) {
                actions[field as usize] = match field {
                    Language => 0..self.choices.languages.len(),
                    Timezone => 0..self.timezone_count(),
                    ColorMode => usize::from(!choices.full_color)..2,
                    Theme if choices.full_color && !self.draft.classic => {
                        0..self.choices.themes.len()
                    }
                    Icons => usize::from(choices.graphics != Graphics::Available)..2,
                    Motion | Border => 0..2,
                    _ => 0..0,
                };
            }
        }
        if self.step != LanguageTime {
            actions[Back as usize] = 0..1;
            if self.completed.is_some() {
                actions[ReviewLanguageTime as usize] = 0..1;
            }
        }
        if self.step != ThemeFrame && self.completed == Some(ThemeFrame) {
            actions[ReviewThemeFrame as usize] = 0..1;
        }
        actions[Defaults as usize] = 0..1;
        actions[Next as usize] = 0..1;
        actions
    }

    fn locked(&self, field: Field) -> bool {
        FIELD_KEYS
            .iter()
            .any(|(key, entry)| *entry == field && self.choices.locked.contains(key))
    }

    fn choose(&mut self, field: Field, index: usize) -> Vec<Effect> {
        use Field::*;
        use Step::*;
        if !self.actions()[field as usize].contains(&index) {
            return Vec::new();
        }
        match field {
            Language => {
                return vec![Effect::PreviewLanguage(
                    self.choices.languages[index].code.clone(),
                )];
            }
            Timezone => self.draft.timezone = index,
            ColorMode => self.draft.classic = index == 1,
            Theme => self.draft.theme = index,
            Border => self.draft.square = index == 1,
            Icons => self.draft.images = index == 0,
            Motion => self.draft.reduced_motion = index == 1,
            ReviewLanguageTime => self.step = LanguageTime,
            ReviewThemeFrame => self.step = ThemeFrame,
            Back => {
                self.step = if self.step == ThemeFrame {
                    LanguageTime
                } else {
                    ThemeFrame
                }
            }
            Next if self.step != IconsMotion => {
                self.completed = Some(self.completed.map_or(self.step, |last| last.max(self.step)));
                self.step = if self.step == LanguageTime {
                    ThemeFrame
                } else {
                    IconsMotion
                };
            }
            Next | Defaults => {
                self.request += 1;
                self.saving = true;
                self.error = None;
                return vec![Effect::Save {
                    request: self.request,
                    preferences: self.preferences(field == Defaults),
                }];
            }
        }
        self.error = None;
        Vec::new()
    }
}

impl App<WizardTemplate> for Setup {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        Vec::new()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Load(env) => self.load(env),
            Event::Configure(choices) => {
                if let Some(code) = self
                    .choices
                    .languages
                    .get(self.draft.language)
                    .map(|option| &option.code)
                {
                    self.draft.language = choices
                        .languages
                        .iter()
                        .position(|option| &option.code == code)
                        .unwrap_or(0);
                }
                if let Some(theme) = self.choices.themes.get(self.draft.theme) {
                    self.draft.theme = choices
                        .themes
                        .iter()
                        .position(|option| option == theme)
                        .unwrap_or(0);
                }
                self.choices = choices;
            }
            Event::Choose { field, value } => {
                let page = self.page();
                if let Some(index) = page.field(field).and_then(|field| {
                    field
                        .choices
                        .iter()
                        .position(|choice| choice.enabled && choice.value == value)
                }) && let Some(field) = self
                    .fields()
                    .iter()
                    .copied()
                    .find(|candidate| candidate.id() == field)
                {
                    return self.choose(field, index);
                }
            }
            Event::Invoke(id) => {
                if let Some(field) = Field::NAVIGATION.into_iter().find(|field| field.id() == id) {
                    return self.choose(field, 0);
                }
            }
            Event::LanguageChanged(code) if !self.saving => {
                if let Some(index) = self
                    .choices
                    .languages
                    .iter()
                    .position(|option| option.code == code)
                {
                    self.draft.language = index;
                    self.error = None;
                }
            }
            Event::Saved(request, result) if self.saving && request == self.request => {
                self.saving = false;
                match result {
                    Ok(()) => {
                        self.finished = true;
                        return vec![Effect::Complete(msg!("app-setup-complete").into())];
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn page(&self) -> Page {
        self.wizard_page()
    }

    fn request_close(&mut self) -> Close {
        if self.saving {
            Close::Wait
        } else if self.finished {
            Close::Allow
        } else {
            Close::Cancel
        }
    }
}

#[cfg(test)]
mod tests;
