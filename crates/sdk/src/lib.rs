#![doc = include_str!("../README.md")]

pub mod clock;
pub mod dashboard;
pub mod document;
pub mod files;
pub mod grid;
pub mod help;
pub mod install;
mod instance;
mod list_detail;
pub mod logs;
pub mod management;
pub mod media;
pub mod settings;
mod system;
pub mod terminal;
pub mod web;
pub mod wizard;
pub use instance::Instance;

pub use i18n::{ApplicationResources, LocalizedText as Text, msg};
pub use list_detail::*;
pub use system::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct Launch {
    pub can_add_to_launcher: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    Allow,
    Cancel,
    Wait,
}

pub trait Template {
    type Page<'a>;
    type Event;
    type Effect;
}

pub struct ListTemplate;

impl Template for ListTemplate {
    type Page<'a> = ListDetail<'a>;
    type Event = Event;
    type Effect = Effect;
}

pub trait App<T: Template = ListTemplate> {
    fn start(&mut self, launch: Launch) -> Vec<T::Effect>;
    fn update(&mut self, event: T::Event) -> Vec<T::Effect>;
    fn page(&self) -> T::Page<'_>;
    fn request_close(&mut self) -> Close;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Command(String),
    Filter(String),
    Selection(Selection),
    Details(String),
    Choice(Option<String>),
    LanguageChanged,
    Result(RequestId, ServiceResult),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Request(RequestId, SystemRequest),
    Cancel(RequestId),
    AddLauncherCommand { name: String, command: String },
    Notify(Notification),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notification {
    Status(Text),
    Success(Text),
    Error(Text),
}
