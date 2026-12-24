//! Steps, choices, actions and previews for wizard templates.
use crate::{RequestId, Template, Text};

mod catalog;
pub use catalog::{
    SetupLanguageOption, SetupTimezoneOption, setup_language_options, setup_timezone_options,
};

pub struct WizardTemplate;

impl Template for WizardTemplate {
    type Page<'a> = Page;
    type Event = Event;
    type Effect = Effect;
}

pub type Id = &'static str;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Configure(Capabilities),
    Load(Environment),
    LanguageChanged(String),
    Saved(RequestId, Result<(), Text>),
    Choose { field: Id, value: String },
    Invoke(Id),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    PreviewLanguage(String),
    Save {
        request: RequestId,
        preferences: Preferences,
    },
    Complete(Text),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Graphics {
    Available,
    Unsupported,
    #[default]
    Unresponsive,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Capabilities {
    pub languages: Vec<SetupLanguageOption>,
    pub themes: Vec<String>,
    pub local_time: bool,
    pub timezone_override: bool,
    pub full_color: bool,
    pub graphics: Graphics,
    pub locked: Vec<&'static str>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Choices { cycle: bool, arrows_wrap: bool },
    List,
    Summary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub automation_id: String,
    pub label: Text,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub id: Id,
    pub label: Text,
    pub kind: FieldKind,
    pub choices: Vec<Choice>,
    pub selected: Option<String>,
    pub note: Option<Text>,
}

impl Field {
    pub fn selected_index(&self) -> Option<usize> {
        self.choices
            .iter()
            .position(|choice| Some(&choice.value) == self.selected.as_ref())
    }

    pub fn enabled(&self) -> bool {
        self.choices.iter().any(|choice| choice.enabled)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Auxiliary,
    Previous,
    Primary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub id: Id,
    pub automation_id: Id,
    pub label: Text,
    pub command: Option<Id>,
    pub kind: ActionKind,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub id: Id,
    pub label: Text,
    pub complete: bool,
    pub review: Option<Action>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appearance {
    pub scheme: Option<String>,
    pub full_color: bool,
    pub square: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Preview {
    #[default]
    None,
    Text(Text),
    Clock {
        title: Text,
        unavailable: Text,
        zone: Text,
        timezone_id: Option<String>,
        system: bool,
    },
    Window {
        title: Text,
        caption: Text,
        content: Text,
        action: Text,
        border: Text,
        accent: Text,
    },
    Icons {
        title: Text,
        motion_title: Text,
        motion_description: Text,
        reduced_motion: bool,
        images: bool,
        samples: [(&'static str, Text); 2],
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub id: Id,
    pub title: Text,
    pub step: Id,
    pub heading: Text,
    pub steps: Vec<Step>,
    pub fields: Vec<Field>,
    pub actions: Vec<Action>,
    pub preview: Preview,
    pub appearance: Option<Appearance>,
    pub initial_notice: Option<Text>,
    pub complete_notice: Option<Text>,
    pub save_failed: Option<Text>,
    pub saving: bool,
    pub status: Option<Text>,
    pub error: Option<Text>,
    pub preference_keys: &'static [&'static str],
    pub visible_locks: Vec<&'static str>,
    pub language: String,
}

impl Page {
    pub fn new(id: Id, title: impl Into<Text>, step: Id, heading: impl Into<Text>) -> Self {
        Self {
            id,
            title: title.into(),
            step,
            heading: heading.into(),
            steps: Vec::new(),
            fields: Vec::new(),
            actions: Vec::new(),
            preview: Preview::None,
            appearance: None,
            initial_notice: None,
            complete_notice: None,
            save_failed: None,
            saving: false,
            status: None,
            error: None,
            preference_keys: &[],
            visible_locks: Vec::new(),
            language: String::new(),
        }
    }

    pub fn field(&self, id: Id) -> Option<&Field> {
        self.fields.iter().find(|field| field.id == id)
    }

    pub fn selection(&self, id: Id) -> Option<&str> {
        self.field(id)?.selected.as_deref()
    }

    pub fn action(&self, id: Id) -> Option<&Action> {
        self.steps
            .iter()
            .filter_map(|step| step.review.as_ref())
            .chain(&self.actions)
            .find(|action| action.id == id)
    }

    pub fn command(&self, command: &str) -> Option<&Action> {
        self.actions
            .iter()
            .find(|action| action.command == Some(command))
    }

    pub fn permits(&self, event: &Event) -> bool {
        match event {
            Event::Invoke(id) => self.action(id).is_some_and(|action| action.enabled),
            Event::Choose { field, value } => self.field(field).is_some_and(|field| {
                field
                    .choices
                    .iter()
                    .any(|choice| choice.value == *value && choice.enabled)
            }),
            _ => true,
        }
    }
}
