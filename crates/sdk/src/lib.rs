#![doc = include_str!("../README.md")]

pub mod associations;
pub mod clock;
pub mod dashboard;
pub mod document;
pub mod files;
pub mod grid;
pub mod help;
pub mod install;
mod instance;
pub mod list;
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

// Keep the original package application source-compatible.
pub type ListTemplate = list::Template<SystemRequest, ServiceResult>;
pub type Event = list::Event<ServiceResult>;
pub type Effect = list::Effect<SystemRequest>;

impl From<list::Event> for Event {
    fn from(input: list::Event) -> Self {
        input
            .input()
            .expect("a list control cannot produce a service reply")
    }
}

pub trait App<T: Template = ListTemplate> {
    fn start(&mut self, launch: Launch) -> Vec<T::Effect>;
    fn update(&mut self, event: T::Event) -> Vec<T::Effect>;
    fn page(&self) -> T::Page<'_>;
    fn request_close(&mut self) -> Close;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notification {
    Status(Text),
    Success(Text),
    Error(Text),
}
