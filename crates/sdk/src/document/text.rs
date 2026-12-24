//! Editing actions shared by document templates and the text service.
use super::{Effect, Labels, Snapshot};
use crate::msg;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
    Cr,
}

impl LineEnding {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TextEncoding {
    #[default]
    Utf8,
    Utf16Le,
    Utf16Be,
}

impl TextEncoding {
    pub fn label(self, bom: bool) -> &'static str {
        match self {
            Self::Utf8 if bom => "UTF-8 BOM",
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16LE",
            Self::Utf16Be => "UTF-16BE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorMode {
    #[default]
    Rich,
    Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableColumnEdge {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableColumnEdit {
    Insert,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatCommand {
    Bold,
    Italic,
    Strikethrough,
    InlineCode,
    Heading(u8),
    Paragraph,
    Quote,
    BulletList,
    OrderedList,
    TaskList,
    Link {
        url: String,
        title: Option<String>,
    },
    Image {
        url: String,
        alt: String,
        title: Option<String>,
    },
    Table {
        columns: usize,
        rows: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorToolbarAction {
    New,
    Open,
    Save,
    Undo,
    Redo,
    ParagraphStyle,
    Bold,
    Italic,
    Strikethrough,
    InlineCode,
    BulletList,
    OrderedList,
    Quote,
    Link,
    Image,
    Table,
    Find,
    More,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorToolbarState {
    pub can_save: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub can_cut: bool,
    pub can_copy: bool,
    pub can_paste: bool,
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub inline_code: bool,
    pub bullet_list: bool,
    pub ordered_list: bool,
    pub quote: bool,
}

impl Default for EditorToolbarState {
    fn default() -> Self {
        Self {
            can_save: true,
            can_undo: false,
            can_redo: false,
            can_cut: false,
            can_copy: false,
            can_paste: true,
            bold: false,
            italic: false,
            strikethrough: false,
            inline_code: false,
            bullet_list: false,
            ordered_list: false,
            quote: false,
        }
    }
}

impl EditorToolbarState {
    pub fn is_active(&self, action: EditorToolbarAction) -> bool {
        match action {
            EditorToolbarAction::Bold => self.bold,
            EditorToolbarAction::Italic => self.italic,
            EditorToolbarAction::Strikethrough => self.strikethrough,
            EditorToolbarAction::InlineCode => self.inline_code,
            EditorToolbarAction::BulletList => self.bullet_list,
            EditorToolbarAction::OrderedList => self.ordered_list,
            EditorToolbarAction::Quote => self.quote,
            _ => false,
        }
    }

    pub fn is_enabled(
        &self,
        action: EditorToolbarAction,
        read_only: bool,
        mode: EditorMode,
    ) -> bool {
        if read_only {
            return matches!(
                action,
                EditorToolbarAction::New
                    | EditorToolbarAction::Open
                    | EditorToolbarAction::Find
                    | EditorToolbarAction::More
            );
        }
        match action {
            EditorToolbarAction::Save => self.can_save,
            EditorToolbarAction::Undo => self.can_undo,
            EditorToolbarAction::Redo => self.can_redo,
            EditorToolbarAction::Bold
            | EditorToolbarAction::Italic
            | EditorToolbarAction::Strikethrough
            | EditorToolbarAction::InlineCode
            | EditorToolbarAction::BulletList
            | EditorToolbarAction::OrderedList
            | EditorToolbarAction::Quote
            | EditorToolbarAction::Link
            | EditorToolbarAction::Image
            | EditorToolbarAction::Table
            | EditorToolbarAction::ParagraphStyle => !read_only && mode == EditorMode::Rich,
            _ => true,
        }
    }
}

impl EditorToolbarAction {
    pub const PRIMARY: &'static [Self] = &[
        Self::New,
        Self::Open,
        Self::Save,
        Self::Undo,
        Self::Redo,
        Self::Find,
    ];
}

impl FormatCommand {
    pub fn requires_selection(&self) -> bool {
        matches!(self, Self::Bold | Self::Italic | Self::Strikethrough)
    }
}

impl Snapshot {
    pub fn actions(&self) -> EditorToolbarState {
        let editable = !self.read_only && !self.saving;
        EditorToolbarState {
            can_save: !self.save_blocked
                && !self.saving
                && (self.dirty || (!self.reading && self.has_path)),
            can_undo: editable && self.can_undo,
            can_redo: editable && self.can_redo,
            can_cut: editable && self.selected,
            can_copy: self.selected,
            can_paste: editable,
            ..Default::default()
        }
    }

    pub fn enabled(&self, action: EditorToolbarAction) -> bool {
        self.allows(super::commands::EditorMenuAction::Toolbar(action))
    }

    pub(super) fn activate(
        &self,
        action: EditorToolbarAction,
        selection: Option<String>,
        labels: &Labels,
    ) -> Vec<Effect> {
        use EditorToolbarAction as Action;
        use FormatCommand as Format;
        if self.read_only
            && !(action == Action::Save && !self.save_blocked)
            && !matches!(
                action,
                Action::New | Action::Open | Action::Find | Action::More
            )
        {
            return vec![Effect::Status(msg!(labels.read_only).into())];
        }
        if !self.enabled(action) {
            return Vec::new();
        }
        let command = match action {
            Action::New => return vec![Effect::New],
            Action::Open => return vec![Effect::Open],
            Action::Save => return vec![Effect::Save],
            Action::Undo => return vec![Effect::Undo],
            Action::Redo => return vec![Effect::Redo],
            Action::Find => return vec![Effect::Find],
            Action::More => return vec![Effect::Status(msg!(labels.source_only).into())],
            Action::ParagraphStyle => Format::Paragraph,
            Action::Bold => Format::Bold,
            Action::Italic => Format::Italic,
            Action::Strikethrough => Format::Strikethrough,
            Action::InlineCode => Format::InlineCode,
            Action::BulletList => Format::BulletList,
            Action::OrderedList => Format::OrderedList,
            Action::Quote => Format::Quote,
            Action::Table => Format::Table {
                columns: 3,
                rows: 2,
            },
            Action::Link => Format::Link {
                url: "https://".into(),
                title: None,
            },
            Action::Image => Format::Image {
                url: "path/to/image.png".into(),
                alt: selection
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| i18n::tr!(labels.image_alt)),
                title: None,
            },
        };
        let apply = Effect::ApplyFormat(command);
        match action {
            Action::Link => vec![Effect::Status(msg!(labels.link_inserted).into()), apply],
            Action::Image => vec![Effect::Status(msg!(labels.image_inserted).into()), apply],
            _ => vec![apply],
        }
    }
}

/// A source edit described using one-based logical lines before the edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceLineChange {
    pub start_line: usize,
    pub end_line: usize,
    pub inserted_lines: usize,
    pub start_at_line_start: bool,
    pub end_at_line_start: bool,
}

impl SourceLineChange {
    pub fn remap_line(self, line: usize) -> Option<usize> {
        if line < self.start_line {
            return Some(line);
        }
        let removed = self.end_line.saturating_sub(self.start_line);
        if removed == self.inserted_lines {
            return Some(line);
        }
        if line == self.start_line {
            if removed > 0 && self.start_at_line_start {
                return None;
            }
            if removed == 0 && self.start_at_line_start {
                return Some(line.saturating_add(self.inserted_lines));
            }
            return Some(line);
        }
        if line < self.end_line || (line == self.end_line && !self.end_at_line_start) {
            return None;
        }
        Some(
            line.saturating_sub(removed)
                .saturating_add(self.inserted_lines),
        )
    }

    /// Translate Vim's listener_add() line edit without comparing buffer snapshots.
    pub fn from_vim(start: usize, end: usize, added: i64, column: usize) -> Self {
        if added < 0 {
            return Self {
                start_line: start,
                end_line: start.saturating_add(added.unsigned_abs() as usize),
                inserted_lines: 0,
                start_at_line_start: true,
                end_at_line_start: true,
            };
        }
        if added > 0 && end <= start.saturating_add(1) {
            return Self {
                start_line: start,
                end_line: start,
                inserted_lines: added as usize,
                start_at_line_start: column <= 1,
                end_at_line_start: true,
            };
        }
        let replaced = end.saturating_sub(start);
        let inserted = replaced.saturating_add_signed(added as isize);
        Self {
            start_line: start,
            end_line: end,
            inserted_lines: inserted,
            start_at_line_start: inserted == 0,
            end_at_line_start: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableFeedback {
    StructureNeedsRich,
    ResizeNeedsRich,
    Resizing {
        column: usize,
        width: usize,
    },
    Resized {
        column: usize,
        width: usize,
    },
    Edited {
        edge: TableColumnEdge,
        edit: TableColumnEdit,
        changed: bool,
    },
}
