#![doc = include_str!("../README.md")]

mod help;
pub use help::help;

use tundra_sdk::wizard::{
    Actions, Choices, Draft, Effect, Event, Field, Page, Step, WizardTemplate,
};
use tundra_sdk::{App, Close, Instance, Launch, RequestId, Text, msg};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/setup.ftl"),
    chinese: include_str!("../locales/zh-CN/setup.ftl"),
};

pub fn create() -> Instance<WizardTemplate> {
    Instance::new(Setup::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Setup {
    step: Step,
    completed: Option<Step>,
    draft: Draft,
    choices: Choices,
    request: RequestId,
    saving: bool,
    finished: bool,
    error: Option<Text>,
}

impl Setup {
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
            if !choices.locked.contains(&field) {
                actions[field as usize] = match field {
                    Language => 0..choices.languages,
                    Timezone => 0..choices.timezones,
                    ColorMode => usize::from(!choices.full_color)..2,
                    Theme if choices.full_color && !self.draft.classic => 0..choices.themes,
                    Icons => usize::from(!choices.images)..2,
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

    fn adjust(&mut self, field: Field, delta: isize) -> Vec<Effect> {
        use Field::*;
        let choices = &self.choices;
        let draft = self.draft;
        let index = match field {
            Language if choices.languages > 0 => {
                (draft.language as isize + delta).rem_euclid(choices.languages as isize) as usize
            }
            Timezone => draft
                .timezone
                .saturating_add_signed(delta)
                .min(choices.timezones.saturating_sub(1)),
            Theme => draft
                .theme
                .saturating_add_signed(delta)
                .min(choices.themes.saturating_sub(1)),
            ColorMode if !choices.full_color => usize::from(delta > 0),
            ColorMode => usize::from(!draft.classic),
            Border => usize::from(!draft.square),
            Icons => usize::from(draft.images && choices.images),
            Motion => usize::from(!draft.reduced_motion),
            _ => return Vec::new(),
        };
        self.choose(field, index)
    }

    fn choose(&mut self, field: Field, index: usize) -> Vec<Effect> {
        use Field::*;
        use Step::*;
        if !self.actions()[field as usize].contains(&index) {
            return Vec::new();
        }
        match field {
            Language => return vec![Effect::PreviewLanguage(index)],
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
                    draft: self.draft,
                    defaults: field == Defaults,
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
            Event::Initialize(draft) => {
                *self = Self {
                    draft,
                    request: self.request,
                    ..Default::default()
                };
            }
            Event::Configure(choices) => self.choices = choices,
            Event::Choose { field, index } => return self.choose(field, index),
            Event::Adjust(field, delta) => return self.adjust(field, delta),
            Event::LanguageChanged(index) if !self.saving => {
                self.draft.language = index;
                self.error = None;
            }
            Event::Saved(request, result) if self.saving && request == self.request => {
                self.saving = false;
                match result {
                    Ok(()) => {
                        self.finished = true;
                        return vec![Effect::Complete];
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn page(&self) -> Page<'_> {
        Page {
            id: "setup",
            title: msg!("app-setup-name").into(),
            step: self.step,
            actions: self.actions(),
            fields: self.fields(),
            samples: ["builtin.explorer", "builtin.settings"],
            completed: self.completed,
            draft: self.draft,
            saving: self.saving,
            error: self.error.as_ref(),
        }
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
