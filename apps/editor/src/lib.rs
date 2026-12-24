#![doc = include_str!("../README.md")]

mod config;
mod cursor;
mod dialog;
mod files;
mod help;
mod pdf;
mod recovery;
mod search;
mod table;
mod video;
pub use help::help;

pub const RULES: tundra_sdk::document::Rules = tundra_sdk::document::Rules {
    config: config::RULES,
    cursor_form: cursor::form,
    dialog: dialog::RULES,
    pdf: pdf::POLICY,
    recovery: recovery::POLICY,
    table_status: table::status,
    video: video::update,
    files: files::RULES,
    search: search::RULES,
};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/editor.ftl"),
    chinese: include_str!("../locales/zh-CN/editor.ftl"),
};

use tundra_sdk::document::{DocumentTemplate, Effect, Event, Labels, Page, Session};
use tundra_sdk::{App, Close, Instance, Launch, msg};

const LABELS: Labels = Labels {
    search: tundra_sdk::document::search::Labels {
        match_case: "app-editor-search-case_sensitive",
        whole_word: "app-editor-search-whole_word",
        regex: "app-editor-search-regex",
    },
    unsaved: "app-editor-unsaved",
    confirm_close: "app-editor-confirm-close",
    close_cancelled: "app-editor-close-cancelled",
    open_cancelled: "app-editor-open-cancelled",
    read_only: "app-editor-read-only",
    newer_edits: "app-editor-newer-edits",
    select_text: "app-editor-select-text",
    rich_only: "app-editor-rich-only",
    link_inserted: "app-editor-link-inserted",
    image_inserted: "app-editor-image-inserted",
    image_alt: "app-editor-image-alt",
    source_only: "app-editor-source-only",
    save_first: "app-editor-save-first",
    busy: "app-editor-busy",
};

pub fn create() -> Instance<DocumentTemplate> {
    Instance::new(Editor::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Editor {
    session: Session,
}

impl App<DocumentTemplate> for Editor {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        self.session = Session::default();
        vec![Effect::Status(msg!("app-editor-new").into())]
    }

    fn page(&self) -> Page<'_> {
        Page {
            id: "editor",
            session: &self.session,
            labels: &LABELS,
            script: None,
            script_sources: tundra_sdk::document::script::ScriptSources::Matching {
                extensions: &["sh", "bash", "zsh", "ksh"],
                interpreters: &["sh", "bash", "dash", "ash", "zsh", "ksh", "fish"],
            },
        }
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Recovered { unbound, warning } => {
                let message = match (unbound, warning) {
                    (true, Some(warning)) => {
                        msg!("app-editor-detached-warning", warning = warning).into()
                    }
                    (true, None) => msg!("app-editor-detached").into(),
                    (false, Some(warning)) => warning,
                    (false, None) => msg!("app-editor-recovered").into(),
                };
                vec![Effect::Status(message)]
            }
            _ => self.session.update(event, &LABELS),
        }
    }

    fn request_close(&mut self) -> Close {
        self.session.request_close()
    }
}

pub const PREFERENCES: tundra_sdk::settings::Preferences = {
    use tundra_sdk::settings::{Application, Field, Preferences};
    Preferences {
        owner: Application::Editor,
        name: "app-editor-name",
        fields: &[
            Field::ExplorerOpenExtensions,
            Field::CursorAcceleration,
            Field::CursorDelay,
            Field::CursorRamp,
            Field::CursorHorizontalStep,
            Field::CursorVerticalStep,
        ],
    }
};
