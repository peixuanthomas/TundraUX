pub(crate) mod browser;
pub(crate) mod clock;
pub(crate) mod editor;
pub(crate) mod explorer;
pub(crate) mod home;
pub(crate) mod launcher;
pub(crate) mod script_editor;
pub(crate) mod settings;
pub(crate) mod setup;

#[cfg(test)]
#[path = "../../tests/unit/component_templates.rs"]
mod template_tests;
