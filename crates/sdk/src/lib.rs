#![doc = include_str!("../README.md")]

mod list_detail;
mod system;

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

pub trait App {
    fn start(&mut self, launch: Launch) -> Vec<Effect>;
    fn update(&mut self, event: Event) -> Vec<Effect>;
    fn page(&self) -> ListDetail<'_>;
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
