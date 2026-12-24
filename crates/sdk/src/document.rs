//! Document navigation and save results shared by document templates.
use crate::{Close, Template, Text, msg};
pub mod commands;
pub mod config;
pub mod cursor;
pub mod dialog;
pub mod files;
pub mod pdf;
pub mod recovery;
pub mod script;
pub mod search;
pub mod text;
pub mod video;
use script::{
    ScriptAction, ScriptBreakpoint, ScriptEvent as RuntimeEvent, ScriptField, ScriptHeader,
    ScriptLaunchSpec, ScriptLocation, ScriptSources, ScriptState,
};
use std::path::PathBuf;
use text::{EditorMode, EditorToolbarAction, FormatCommand, SourceLineChange};

pub struct Rules {
    pub config: config::Rules,
    pub cursor_form: fn(cursor::Preferences, bool) -> cursor::Form,
    pub dialog: dialog::Rules,
    pub pdf: pdf::Policy,
    pub recovery: recovery::Policy,
    pub table_status: fn(text::TableFeedback) -> Option<Text>,
    pub video: video::Policy,
    pub files: files::Rules,
    pub search: search::Rules,
}

pub struct DocumentTemplate;

impl Template for DocumentTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Open,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Save,
    Discard,
    Cancel,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub revision: u64,
    pub mode: EditorMode,
    pub has_path: bool,
    pub reading: bool,
    pub save_blocked: bool,
    pub selected: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
    pub read_only: bool,
    pub saving: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Content {
    #[default]
    Text,
    Image,
    Pdf,
    Video,
    Log,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    pub content: Content,
    pub generation: u64,
    pub document: Snapshot,
    pub after_save: Option<Next>,
    pub discard_for_open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Save {
        save_as: bool,
        path: Option<PathBuf>,
        display_name: String,
    },
    Close,
    Cut,
    Copy,
    Paste,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Request(Request),
    CheckNew {
        loading: bool,
    },
    Loaded(Content),
    Recovered {
        unbound: bool,
        warning: Option<Text>,
    },
    Replaced(u64),
    Bind(Session),
    Changed(Snapshot),
    Decide(Next, Choice),
    Saved {
        generation: u64,
        revision: u64,
        dirty: bool,
        active: bool,
    },
    Failed,
    PickerClosed,
    Resume,
    Toolbar {
        action: EditorToolbarAction,
        selection: Option<String>,
    },
    Format {
        rich_markdown: bool,
        command: FormatCommand,
    },
    Script(ScriptEvent),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptEvent {
    Run {
        debug: bool,
    },
    Unsaved {
        active: bool,
    },
    Configure(Vec<(String, String)>),
    Action {
        action: ScriptAction,
        index: usize,
        expression: String,
    },
    ToggleLine(ScriptLocation),
    Remap {
        path: PathBuf,
        changes: Vec<SourceLineChange>,
    },
    Move {
        from: PathBuf,
        to: PathBuf,
    },
    Result(RuntimeEvent),
    Breakpoints {
        session_id: u64,
        stop_id: u64,
        values: Vec<ScriptBreakpoint>,
    },
    Failure(Text),
    Terminated {
        session_id: u64,
    },
    SourceError(Text),
    Ready {
        path: PathBuf,
        header: ScriptHeader,
        interpreter: Option<Vec<String>>,
        arguments: Option<Vec<String>>,
        changed: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub debug: bool,
    pub save_requested: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    UsePreview,
    ScrollToEnd,
    New,
    Find,
    Undo,
    Redo,
    ApplyFormat(FormatCommand),
    Save,
    AwaitSave,
    WriteFile(PathBuf),
    PickSaveLocation(String),
    ConfirmClose,
    WriteClipboard {
        cut: bool,
    },
    ReadClipboard,
    Open,
    Close {
        discard: bool,
    },
    Cancel(Next, Text),
    Execute(ScriptAction),
    Locate(ScriptLocation),
    UpdateBreakpoints,
    Status(Text),
    Format,
    CancelRun,
    ScriptSettings(Vec<ScriptField>),
    Launch {
        spec: ScriptLaunchSpec,
        debug: bool,
        session_id: u64,
    },
    Error(Text),
}

pub struct Page<'a> {
    pub id: &'static str,
    pub session: &'a Session,
    pub labels: &'static Labels,
    pub script: Option<ScriptTools<'a>>,
    pub script_sources: ScriptSources,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptTools<'a> {
    pub state: &'a ScriptState,
    pub actions: script::ScriptActions,
    pub saved_ready: bool,
    pub initial_text: &'static str,
    pub initial_language: &'static str,
    pub extension: &'static str,
    pub pending: Option<Run>,
}

pub struct Labels {
    pub search: search::Labels,
    pub unsaved: &'static str,
    pub confirm_close: &'static str,
    pub close_cancelled: &'static str,
    pub open_cancelled: &'static str,
    pub read_only: &'static str,
    pub newer_edits: &'static str,
    pub select_text: &'static str,
    pub rich_only: &'static str,
    pub link_inserted: &'static str,
    pub image_inserted: &'static str,
    pub image_alt: &'static str,
    pub source_only: &'static str,
    pub save_first: &'static str,
    pub busy: &'static str,
}

impl Session {
    pub fn needs_new_page(&self) -> bool {
        self.document.dirty || self.document.has_path
    }

    pub fn request_close(&self) -> Close {
        if self.document.dirty || self.document.saving {
            Close::Wait
        } else {
            Close::Allow
        }
    }

    pub fn update(&mut self, event: Event, labels: &Labels) -> Vec<Effect> {
        use Effect::*;
        match event {
            Event::CheckNew { loading } => {
                if self.document.dirty {
                    return vec![Error(msg!(labels.save_first).into())];
                }
                if loading || self.document.saving {
                    return vec![Error(msg!(labels.busy).into())];
                }
            }
            Event::Loaded(content) => {
                self.content = content;
                if content == Content::Log {
                    return vec![ScrollToEnd];
                }
            }
            Event::Request(request) if !self.document.saving => {
                let document = self.document;
                return match request {
                    Request::Save {
                        save_as,
                        path,
                        display_name,
                    } if !document.save_blocked => match path {
                        Some(path) if !save_as => vec![WriteFile(path)],
                        _ => vec![PickSaveLocation(display_name)],
                    },
                    Request::Close if document.dirty => vec![ConfirmClose],
                    Request::Close => vec![Close { discard: false }],
                    Request::Copy if document.selected => vec![WriteClipboard { cut: false }],
                    Request::Cut if document.selected && !document.read_only => {
                        vec![WriteClipboard { cut: true }]
                    }
                    Request::Paste if !document.read_only => vec![ReadClipboard],
                    _ => Vec::new(),
                };
            }
            Event::Toolbar { action, selection } => {
                return self.document.activate(action, selection, labels);
            }
            Event::Format {
                rich_markdown,
                command,
            } => {
                return vec![if self.document.read_only {
                    Status(msg!(labels.read_only).into())
                } else if !rich_markdown {
                    Status(msg!(labels.rich_only).into())
                } else if command.requires_selection() && !self.document.selected {
                    Status(msg!(labels.select_text).into())
                } else {
                    Format
                }];
            }
            Event::Bind(session) => *self = session,
            Event::Replaced(generation) => {
                *self = Self {
                    generation,
                    ..Default::default()
                };
            }
            Event::Changed(snapshot) => self.document = snapshot,
            Event::Decide(next, choice) => {
                if self.document.save_blocked
                    && (choice == Choice::Save || (next == Next::Open && choice == Choice::Discard))
                {
                    return vec![Status(msg!(labels.read_only).into())];
                }
                self.after_save = None;
                self.discard_for_open = false;
                return match choice {
                    Choice::Save if next == Next::Close && self.document.saving => vec![AwaitSave],
                    Choice::Save => {
                        self.after_save = Some(next);
                        vec![Save]
                    }
                    Choice::Discard if next == Next::Open => {
                        self.discard_for_open = true;
                        vec![Open]
                    }
                    Choice::Discard => vec![Close { discard: true }],
                    Choice::Cancel => vec![Cancel(
                        next,
                        msg!(match next {
                            Next::Open => labels.open_cancelled,
                            Next::Close => labels.close_cancelled,
                        })
                        .into(),
                    )],
                };
            }
            Event::Saved {
                generation,
                revision,
                dirty,
                active,
            } if generation == self.generation => {
                let dirty = dirty || revision != self.document.revision;
                self.document.saving = false;
                self.document.dirty = dirty;
                match self.after_save.take() {
                    Some(_) if dirty => return vec![Status(msg!(labels.newer_edits).into())],
                    Some(Next::Close) => return vec![Close { discard: false }],
                    Some(Next::Open) if active => return vec![Open],
                    Some(Next::Open) => self.after_save = Some(Next::Open),
                    None => {}
                }
            }
            Event::Failed => {
                self.after_save = None;
                self.document.saving = false;
            }
            Event::PickerClosed => self.discard_for_open = false,
            Event::Resume
                if self.after_save == Some(Next::Open)
                    && !self.document.dirty
                    && !self.document.saving =>
            {
                self.after_save = None;
                return vec![Open];
            }
            _ => {}
        }
        Vec::new()
    }
}
