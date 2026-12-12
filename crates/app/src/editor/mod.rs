//! Domain model for Tundra's single-document terminal editor.
//!
//! The built-in editor edits the canonical document as plain text. Markdown
//! files use a text buffer with an optional read-only reading view. Office
//! files, PDFs, images and videos have separate read-only previews.

mod background;
pub mod c_syntax;
pub mod json_format;
pub mod line_changes;
pub mod markdown_codec;
mod markdown_reading;
pub mod reading_media;
pub mod recovery;
pub mod rich_document;
pub mod rich_edit;
pub mod search;
pub mod soft_wrap;
pub mod syntax;

mod office_preview;
mod pdf_preview;
mod preview_image;
mod source_buffer;
mod source_changes;
pub use markdown_reading::{MarkdownReadingSnapshot, PreparedMarkdownReading, is_markdown_path};
pub use office_preview::OfficeFormat;
pub use pdf_preview::{PdfPageImage, PdfPageSize, PdfPreviewDocument, is_pdf_path};
pub use preview_image::PreviewImage;
pub use source_changes::SourceLineChange;

pub fn is_preview_image_path(path: &std::path::Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("heic"))
        || matches!(
            image::ImageFormat::from_path(path),
            Ok(image::ImageFormat::Png
                | image::ImageFormat::Jpeg
                | image::ImageFormat::Gif
                | image::ImageFormat::WebP
                | image::ImageFormat::Bmp
                | image::ImageFormat::Ico
                | image::ImageFormat::Tiff)
        )
}

pub fn is_video_path(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        storage::EDITOR_VIDEO_EXTENSIONS
            .iter()
            .any(|suffix| extension.eq_ignore_ascii_case(suffix))
    })
}

pub fn is_read_only_preview_path(path: &Path) -> bool {
    is_pdf_path(path)
        || is_preview_image_path(path)
        || is_video_path(path)
        || OfficeFormat::from_path(path).is_some()
}

mod document;

mod state;

mod controller;

#[cfg(test)]
#[path = "../../tests/unit/editor/external.rs"]
mod external_tests;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use ropey::{Rope, RopeSlice};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete, UnicodeSegmentation};
use unicode_width::UnicodeWidthStr;

use self::markdown_codec::{MarkdownCodec, MarkdownExport};
use self::markdown_reading::MarkdownReading;
use self::rich_document::{
    NodeId, ProjectedBlock, ProjectedBlockKind, ProjectedInline, RichDocument, RichLineEnding,
    RichListKind, RichPosition, RichProjection, RichTableAlignment,
};
use self::rich_edit::{RichEditor, RichSelection};

const UTF8_BOM: &[u8; 3] = b"\xEF\xBB\xBF";
const DEFAULT_HISTORY_LIMIT: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorMode {
    #[default]
    Rich,
    Source,
}

/// Controls whether an editor document may be changed through domain commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorAccess {
    #[default]
    Editable,
    ReadOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DocumentKind {
    #[default]
    Markdown,
    PlainText,
}

impl DocumentKind {
    pub fn from_path(_path: &Path) -> Self {
        // Opened text files use the Source buffer. The explicit Markdown
        // kind is for structured documents, not ordinary Markdown files.
        Self::PlainText
    }

    pub const fn initial_mode(self) -> EditorMode {
        match self {
            Self::Markdown => EditorMode::Rich,
            Self::PlainText => EditorMode::Source,
        }
    }

    pub const fn default_file_name(self) -> &'static str {
        match self {
            Self::Markdown => "Untitled.md",
            Self::PlainText => "Untitled.txt",
        }
    }
}

/// Returns whether a path names a plain or numerically rotated log file.
/// Matching is case-insensitive for the `.log` marker; compressed and named
/// rotations such as `.log.gz` or `.log.old` are intentionally excluded.
pub fn is_log_document_path(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if name
        .rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("log"))
    {
        return true;
    }
    let Some((prefix, rotation)) = name.rsplit_once('.') else {
        return false;
    };
    !rotation.is_empty()
        && rotation.bytes().all(|byte| byte.is_ascii_digit())
        && prefix
            .rsplit_once('.')
            .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("log"))
}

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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

fn write_encoded_text(
    writer: &mut dyn Write,
    text: &str,
    encoding: TextEncoding,
) -> io::Result<()> {
    if encoding == TextEncoding::Utf8 {
        return writer.write_all(text.as_bytes());
    }
    let mut bytes = Vec::with_capacity(text.len().saturating_mul(2));
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&if encoding == TextEncoding::Utf16Le {
            unit.to_le_bytes()
        } else {
            unit.to_be_bytes()
        });
    }
    writer.write_all(&bytes)
}

fn encoded_bytes(text: &str, metadata: TextMetadata) -> Vec<u8> {
    let mut bytes = Vec::new();
    match metadata.encoding {
        TextEncoding::Utf8 if metadata.utf8_bom => bytes.extend_from_slice(UTF8_BOM),
        TextEncoding::Utf16Le => bytes.extend_from_slice(&[0xff, 0xfe]),
        TextEncoding::Utf16Be => bytes.extend_from_slice(&[0xfe, 0xff]),
        _ => {}
    }
    write_encoded_text(&mut bytes, text, metadata.encoding).expect("writing to a Vec cannot fail");
    bytes
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextMetadata {
    pub encoding: TextEncoding,
    pub utf8_bom: bool,
    pub preferred_line_ending: LineEnding,
    pub mixed_line_endings: bool,
    pub has_final_newline: bool,
}

impl Default for TextMetadata {
    fn default() -> Self {
        Self {
            encoding: TextEncoding::Utf8,
            utf8_bom: false,
            preferred_line_ending: LineEnding::Lf,
            mixed_line_endings: false,
            has_final_newline: false,
        }
    }
}

impl TextMetadata {
    pub fn from_source(source: &str, utf8_bom: bool) -> Self {
        Self::from_source_with_fallback(source, utf8_bom, LineEnding::Lf)
    }

    fn from_source_with_fallback(source: &str, utf8_bom: bool, fallback: LineEnding) -> Self {
        LineEndingStats::from_text(source).metadata(
            utf8_bom,
            source.ends_with(['\r', '\n']),
            fallback,
        )
    }
}

impl LineEndingStats {
    fn metadata(
        self,
        utf8_bom: bool,
        has_final_newline: bool,
        fallback: LineEnding,
    ) -> TextMetadata {
        let Self { lf, crlf, cr } = self;
        let distinct = usize::from(lf > 0) + usize::from(crlf > 0) + usize::from(cr > 0);
        let preferred_line_ending = [
            (lf, LineEnding::Lf),
            (crlf, LineEnding::CrLf),
            (cr, LineEnding::Cr),
        ]
        .into_iter()
        .max_by_key(|(count, _)| *count)
        .filter(|(count, _)| *count > 0)
        .map(|(_, ending)| ending)
        .unwrap_or(fallback);
        TextMetadata {
            encoding: TextEncoding::Utf8,
            utf8_bom,
            preferred_line_ending,
            mixed_line_endings: distinct > 1,
            has_final_newline,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorDocument {
    pub path: Option<PathBuf>,
    pub kind: DocumentKind,
    pub metadata: TextMetadata,
    source: DocumentText,
    saved_source: DocumentText,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DocumentText {
    Contiguous(Arc<String>),
    Rope {
        text: Rope,
        word_count: usize,
        line_endings: LineEndingStats,
    },
}

impl DocumentText {
    fn new(kind: DocumentKind, source: String) -> Self {
        Self::from_arc(kind, Arc::new(source))
    }

    fn with_line_endings(
        kind: DocumentKind,
        source: String,
        line_endings: LineEndingStats,
    ) -> Self {
        match kind {
            DocumentKind::Markdown => Self::Contiguous(Arc::new(source)),
            DocumentKind::PlainText => Self::Rope {
                text: Rope::from_str(&source),
                word_count: source.unicode_words().count(),
                line_endings,
            },
        }
    }

    fn from_arc(kind: DocumentKind, source: Arc<String>) -> Self {
        match kind {
            DocumentKind::Markdown => Self::Contiguous(source),
            DocumentKind::PlainText => Self::Rope {
                text: Rope::from_str(source.as_str()),
                word_count: source.unicode_words().count(),
                line_endings: LineEndingStats::from_text(source.as_str()),
            },
        }
    }

    fn text(&self) -> Cow<'_, str> {
        match self {
            Self::Contiguous(source) => Cow::Borrowed(source.as_str()),
            Self::Rope { text, .. } => Cow::from(text),
        }
    }

    fn rope(&self) -> Option<(&Rope, usize, LineEndingStats)> {
        match self {
            Self::Rope {
                text,
                word_count,
                line_endings,
            } => Some((text, *word_count, *line_endings)),
            Self::Contiguous(_) => None,
        }
    }

    fn as_contiguous(&self) -> Arc<String> {
        match self {
            Self::Contiguous(source) => Arc::clone(source),
            Self::Rope { text, .. } => Arc::new(String::from(text)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentDecodeError {
    pub valid_up_to: usize,
}

impl fmt::Display for DocumentDecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "document is not valid UTF-8 (valid through byte {})",
            self.valid_up_to
        )
    }
}

impl std::error::Error for DocumentDecodeError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cursor {
    pub byte_offset: usize,
    pub preferred_column: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub focus: usize,
}

impl Selection {
    pub const fn new(anchor: usize, focus: usize) -> Self {
        Self { anchor, focus }
    }

    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.focus)..self.anchor.max(self.focus)
    }

    pub const fn is_collapsed(self) -> bool {
        self.anchor == self.focus
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorMove {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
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
pub enum TableColumnEdge {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableColumnEdit {
    Insert,
    Remove,
}

/// A mode-aware editor position. Markdown byte offsets never enter the Rich
/// branch; Rich coordinates are stable node identities plus grapheme offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorPosition {
    Rich(RichPosition),
    Source(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorCommand {
    SetExecutionReadOnly(bool),
    SetEncoding {
        encoding: TextEncoding,
        utf8_bom: bool,
    },
    Indent {
        width: usize,
        tabs: bool,
        outdent: bool,
    },
    DeleteWord {
        backwards: bool,
    },
    NormalizeLineEndings(LineEnding),
    SetUtf8Bom(bool),
    Find {
        query: String,
        options: search::SearchOptions,
        backwards: bool,
    },
    FindNext {
        backwards: bool,
    },
    ReplaceMatches {
        revision: u64,
        replacements: Vec<search::Replacement>,
    },
    FormatJson,
    MoveVisual {
        width: usize,
        down: bool,
        extend_selection: bool,
    },
    InsertText(String),
    InsertNewline,
    Paste(String),
    Backspace,
    DeleteForward,
    DeleteSelection,
    MoveCursor {
        movement: CursorMove,
        extend_selection: bool,
    },
    MoveTo {
        position: EditorPosition,
        extend_selection: bool,
    },
    SelectAll,
    ClearSelection,
    Undo,
    Redo,
    ApplyFormat(FormatCommand),
    EditTableColumn {
        table_id: NodeId,
        edge: TableColumnEdge,
        edit: TableColumnEdit,
    },
    SetMode(EditorMode),
    ToggleMode,
    Copy,
    Cut,
    RequestPaste,
    RequestOpen,
    RequestSave,
    RequestSaveAs,
    RequestClose,
    ReplaceDocument(EditorDocument),
    MarkSaved {
        path: Option<PathBuf>,
        revision: u64,
    },
}

impl EditorCommand {
    /// Whether this command may run against a read-only editor. Read-only
    /// documents retain view operations (including mode changes), selection,
    /// copying, and closing while rejecting edit and file-operation commands.
    pub const fn is_allowed_in_read_only(&self) -> bool {
        matches!(
            self,
            Self::SetExecutionReadOnly(_)
                | Self::Find { .. }
                | Self::FindNext { .. }
                | Self::MoveVisual { .. }
                | Self::MoveCursor { .. }
                | Self::MoveTo { .. }
                | Self::SelectAll
                | Self::ClearSelection
                | Self::SetMode(_)
                | Self::ToggleMode
                | Self::Copy
                | Self::RequestOpen
                | Self::RequestClose
        )
    }
}

/// Immutable, owned content exported from one exact editor revision.
#[derive(Debug, Clone)]
pub struct SaveSnapshot {
    pub revision: u64,
    payload: Arc<SavePayload>,
    prepared: Arc<OnceLock<PreparedSave>>,
}

impl PartialEq for SaveSnapshot {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision && self.payload == other.payload
    }
}

impl Eq for SaveSnapshot {}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SavePayload {
    ExternalBytes(Arc<[u8]>),
    Source {
        encoding: TextEncoding,
        text: Rope,
        word_count: usize,
        line_endings: LineEndingStats,
        utf8_bom: bool,
    },
    Rich {
        document: RichDocument,
        fallback: Arc<String>,
        utf8_bom: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PreparedSave {
    source: Option<Arc<String>>,
    export: Option<MarkdownExport>,
}

impl SaveSnapshot {
    /// Captures bytes already encoded by an external editor without registering
    /// a built-in editor save or changing its buffer, metadata, or history.
    pub fn external_bytes(revision: u64, bytes: Vec<u8>) -> Self {
        Self {
            revision,
            payload: Arc::new(SavePayload::ExternalBytes(bytes.into())),
            prepared: Arc::new(OnceLock::new()),
        }
    }

    fn source(
        revision: u64,
        text: Rope,
        word_count: usize,
        line_endings: LineEndingStats,
        utf8_bom: bool,
        encoding: TextEncoding,
    ) -> Self {
        Self {
            revision,
            payload: Arc::new(SavePayload::Source {
                encoding,
                text,
                word_count,
                line_endings,
                utf8_bom,
            }),
            prepared: Arc::new(OnceLock::new()),
        }
    }

    fn rich(revision: u64, document: RichDocument, fallback: Arc<String>, utf8_bom: bool) -> Self {
        Self {
            revision,
            payload: Arc::new(SavePayload::Rich {
                document,
                fallback,
                utf8_bom,
            }),
            prepared: Arc::new(OnceLock::new()),
        }
    }

    /// Serializes this exact revision to a writer. Source buffers are streamed
    /// directly from Ropey chunks. Rich Markdown export occurs here, allowing
    /// callers to invoke this method on a background worker.
    pub fn write_to(&self, writer: &mut dyn Write) -> io::Result<()> {
        match self.payload.as_ref() {
            SavePayload::ExternalBytes(bytes) => writer.write_all(bytes)?,
            SavePayload::Source {
                text,
                utf8_bom,
                encoding,
                ..
            } => {
                if *encoding != TextEncoding::Utf8 {
                    writer.write_all(if *encoding == TextEncoding::Utf16Le {
                        &[0xff, 0xfe]
                    } else {
                        &[0xfe, 0xff]
                    })?;
                } else if *utf8_bom {
                    writer.write_all(UTF8_BOM)?;
                }
                for chunk in text.chunks() {
                    write_encoded_text(writer, chunk, *encoding)?;
                }
                let _ = self.prepared.set(PreparedSave {
                    source: None,
                    export: None,
                });
            }
            SavePayload::Rich {
                document,
                fallback,
                utf8_bom,
            } => {
                let prepared =
                    self.prepared
                        .get_or_init(|| match MarkdownCodec::export(document) {
                            Ok(export) => PreparedSave {
                                source: Some(Arc::new(export.markdown.clone())),
                                export: Some(export),
                            },
                            Err(_) => PreparedSave {
                                source: Some(Arc::clone(fallback)),
                                export: None,
                            },
                        });
                if *utf8_bom {
                    writer.write_all(UTF8_BOM)?;
                }
                writer.write_all(
                    prepared
                        .source
                        .as_deref()
                        .expect("Rich preparation always has source")
                        .as_bytes(),
                )?;
            }
        }
        Ok(())
    }

    /// Convenience materialization for tests and non-streaming integrations.
    pub fn to_bytes(&self) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.write_to(&mut bytes)?;
        Ok(bytes)
    }

    fn prepared(&self) -> &PreparedSave {
        self.prepared.get_or_init(|| match self.payload.as_ref() {
            SavePayload::ExternalBytes(_) | SavePayload::Source { .. } => PreparedSave {
                source: None,
                export: None,
            },
            SavePayload::Rich {
                document, fallback, ..
            } => match MarkdownCodec::export(document) {
                Ok(export) => PreparedSave {
                    source: Some(Arc::new(export.markdown.clone())),
                    export: Some(export),
                },
                Err(_) => PreparedSave {
                    source: Some(Arc::clone(fallback)),
                    export: None,
                },
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorEffect {
    Message(String),
    OpenFilePicker,
    SaveFile {
        path: PathBuf,
        snapshot: SaveSnapshot,
    },
    SaveFilePicker {
        suggested_name: String,
        snapshot: SaveSnapshot,
    },
    WriteClipboard {
        text: String,
        cut: bool,
    },
    ReadClipboard,
    ConfirmClose,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EditorViewport {
    pub top_line: usize,
    pub left_column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichBuffer {
    pub editor: RichEditor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceBuffer {
    text: Rope,
    word_count: usize,
    line_endings: LineEndingStats,
    non_ascii_bytes: usize,
    display_widths: SourceDisplayWidthCache,
    c_highlights: c_syntax::Cache,
    syntax: syntax::Cache,
    wrapped: soft_wrap::Cache,
}

/// Derived Source-line metrics. The histogram makes the global maximum an
/// O(1) query while allowing an edit to replace only the widths of the lines
/// it touches. As derived state, it does not participate in document value
/// equality.
#[derive(Debug, Clone, Default)]
struct SourceDisplayWidthCache {
    line_width_counts: BTreeMap<usize, usize>,
    max_width: usize,
}

impl SourceDisplayWidthCache {
    fn insert(&mut self, width: usize) {
        *self.line_width_counts.entry(width).or_default() += 1;
        self.max_width = self.max_width.max(width);
    }

    fn remove(&mut self, width: usize) {
        let count = self
            .line_width_counts
            .get_mut(&width)
            .expect("cached Source line width must exist");
        let remove_entry = {
            *count = count.saturating_sub(1);
            *count == 0
        };
        if remove_entry {
            self.line_width_counts.remove(&width);
        }
        if width == self.max_width && !self.line_width_counts.contains_key(&width) {
            self.max_width = self
                .line_width_counts
                .last_key_value()
                .map_or(0, |(width, _)| *width);
        }
    }

    const fn max_width(&self) -> usize {
        self.max_width
    }
}

impl PartialEq for SourceDisplayWidthCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for SourceDisplayWidthCache {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct LineEndingStats {
    lf: usize,
    crlf: usize,
    cr: usize,
}

/// A derived-value cache must not participate in document identity. Keeping
/// equality independent from whether a caller happened to request the word
/// count also preserves `EditorState`'s existing value semantics.
#[derive(Debug, Default)]
struct RichWordCountCache {
    value: Mutex<Option<(u64, usize)>>,
}

impl RichWordCountCache {
    fn get(&self) -> Option<(u64, usize)> {
        *self
            .value
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn set(&self, value: Option<(u64, usize)>) {
        *self
            .value
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = value;
    }
}

impl Clone for RichWordCountCache {
    fn clone(&self) -> Self {
        Self {
            value: Mutex::new(self.get()),
        }
    }
}

impl PartialEq for RichWordCountCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for RichWordCountCache {}

impl LineEndingStats {
    fn from_text(text: &str) -> Self {
        let mut stats = Self::default();
        let bytes = text.as_bytes();
        for index in memchr::memchr2_iter(b'\r', b'\n', bytes) {
            match bytes[index] {
                b'\r' => stats.cr += 1,
                _ if index > 0 && bytes[index - 1] == b'\r' => {
                    stats.cr -= 1;
                    stats.crlf += 1;
                }
                _ => stats.lf += 1,
            }
        }
        stats
    }

    fn replace_window(&mut self, old: Self, new: Self) {
        self.lf = self.lf.saturating_sub(old.lf).saturating_add(new.lf);
        self.crlf = self.crlf.saturating_sub(old.crlf).saturating_add(new.crlf);
        self.cr = self.cr.saturating_sub(old.cr).saturating_add(new.cr);
    }
}

/// One materialized Source-mode line. Text is copied only for the requested
/// line window; the canonical document remains in the rope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLine {
    pub line_index: usize,
    pub byte_range: SourceRange,
    pub text: String,
}

/// A horizontally clipped Source-mode line suitable for direct viewport
/// rendering. Both ranges use canonical UTF-8 byte offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceViewportLine {
    pub line_index: usize,
    pub line_byte_range: SourceRange,
    pub visible_byte_range: SourceRange,
    pub start_column: usize,
    pub end_column: usize,
    pub truncated_left: bool,
    pub truncated_right: bool,
    pub text: String,
}

impl fmt::Display for SourceBuffer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for chunk in self.text.chunks() {
            formatter.write_str(chunk)?;
        }
        Ok(())
    }
}

fn source_line_content(line: RopeSlice<'_>) -> RopeSlice<'_> {
    let mut end = line.len_bytes();
    if end > 0 && line.byte(end - 1) == b'\n' {
        end -= 1;
        if end > 0 && line.byte(end - 1) == b'\r' {
            end -= 1;
        }
    } else if end > 0 && line.byte(end - 1) == b'\r' {
        end -= 1;
    }
    line.byte_slice(..end)
}

/// Computes terminal-cell width directly over Rope chunks. Contiguous
/// graphemes stay borrowed; only a grapheme that itself crosses a chunk
/// boundary is materialized.
fn rope_slice_display_width(text: RopeSlice<'_>) -> usize {
    if text.len_bytes() == text.len_chars() {
        return text.len_bytes();
    }
    if let Some(text) = text.as_str() {
        return source_text_width(text);
    }

    let text_len = text.len_bytes();
    let mut chunks = text.chunks();
    let Some(mut chunk) = chunks.next() else {
        return 0;
    };
    let mut chunk_start = 0usize;
    let mut grapheme_start = 0usize;
    let mut width = 0usize;
    let mut cursor = GraphemeCursor::new(0, text_len, true);
    loop {
        match cursor.next_boundary(chunk, chunk_start) {
            Ok(Some(grapheme_end)) => {
                if grapheme_start >= chunk_start {
                    let local = grapheme_start - chunk_start..grapheme_end - chunk_start;
                    width = width.saturating_add(source_grapheme_display_width(&chunk[local]));
                } else {
                    let grapheme = text.byte_slice(grapheme_start..grapheme_end).to_string();
                    width = width.saturating_add(source_grapheme_display_width(&grapheme));
                }
                grapheme_start = grapheme_end;
            }
            Ok(None) => break,
            Err(GraphemeIncomplete::NextChunk) => {
                chunk_start = chunk_start.saturating_add(chunk.len());
                let Some(next_chunk) = chunks.next() else {
                    break;
                };
                chunk = next_chunk;
            }
            Err(GraphemeIncomplete::PreContext(context_end)) => {
                if context_end == 0 {
                    break;
                }
                let (context, context_start, _, _) = text.chunk_at_byte(context_end - 1);
                let context_len = context_end.saturating_sub(context_start);
                cursor.provide_context(&context[..context_len], context_start);
            }
            Err(GraphemeIncomplete::PrevChunk | GraphemeIncomplete::InvalidOffset) => break,
        }
    }
    width
}

fn non_ascii_byte_count(text: &str) -> usize {
    text.as_bytes()
        .iter()
        .filter(|byte| !byte.is_ascii())
        .count()
}

fn previous_rope_grapheme_boundary(rope: &Rope, cursor: &mut GraphemeCursor) -> Option<usize> {
    if cursor.cur_cursor() == 0 {
        return None;
    }
    let (mut chunk, mut chunk_start, _, _) = rope.chunk_at_byte(cursor.cur_cursor());
    loop {
        match cursor.prev_boundary(chunk, chunk_start) {
            Ok(boundary) => return boundary,
            Err(GraphemeIncomplete::PrevChunk) => {
                if chunk_start == 0 {
                    return None;
                }
                (chunk, chunk_start, _, _) = rope.chunk_at_byte(chunk_start - 1);
            }
            Err(GraphemeIncomplete::PreContext(context_end)) => {
                if context_end == 0 {
                    return None;
                }
                let (context, context_start, _, _) = rope.chunk_at_byte(context_end - 1);
                let context_len = context_end.saturating_sub(context_start);
                cursor.provide_context(&context[..context_len], context_start);
            }
            Err(GraphemeIncomplete::NextChunk | GraphemeIncomplete::InvalidOffset) => return None,
        }
    }
}

fn next_rope_grapheme_boundary(rope: &Rope, cursor: &mut GraphemeCursor) -> Option<usize> {
    loop {
        let offset = cursor.cur_cursor();
        if offset >= rope.len_bytes() {
            return None;
        }
        let (chunk, chunk_start, _, _) = rope.chunk_at_byte(offset);
        match cursor.next_boundary(chunk, chunk_start) {
            Ok(boundary) => return boundary,
            Err(GraphemeIncomplete::NextChunk) => {
                let at = cursor.cur_cursor();
                *cursor = GraphemeCursor::new(at, rope.len_bytes(), true);
                if at > offset {
                    let (next, start, _, _) = rope.chunk_at_byte(at);
                    loop {
                        match cursor.is_boundary(next, start) {
                            Ok(true) => return Some(at),
                            Ok(false) => break,
                            Err(GraphemeIncomplete::PreContext(end)) => {
                                let (context, start, _, _) = rope.chunk_at_byte(end - 1);
                                cursor.provide_context(&context[..end - start], start);
                            }
                            Err(_) => return None,
                        }
                    }
                }
            }
            Err(GraphemeIncomplete::PreContext(context_end)) => {
                if context_end == 0 {
                    return None;
                }
                let (context, context_start, _, _) = rope.chunk_at_byte(context_end - 1);
                let context_len = context_end.saturating_sub(context_start);
                cursor.provide_context(&context[..context_len], context_start);
            }
            Err(GraphemeIncomplete::PrevChunk | GraphemeIncomplete::InvalidOffset) => return None,
        }
    }
}

fn source_text_width(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.graphemes(true)
            .map(source_grapheme_display_width)
            .sum()
    }
}

fn source_grapheme_display_width(grapheme: &str) -> usize {
    let safe;
    let text = if grapheme.chars().any(is_terminal_unsafe_character) {
        safe = grapheme
            .chars()
            .map(|character| match character {
                '\u{0000}'..='\u{001f}' => {
                    char::from_u32(0x2400 + u32::from(character)).unwrap_or('\u{fffd}')
                }
                '\u{007f}' => '\u{2421}',
                '\u{0080}'..='\u{009f}' => '\u{fffd}',
                character if is_unsafe_format_character(character) => '\u{fffd}',
                character => character,
            })
            .collect::<String>();
        safe.as_str()
    } else {
        grapheme
    };
    UnicodeWidthStr::width(text).max(1)
}

fn is_terminal_unsafe_character(character: char) -> bool {
    character.is_control() || is_unsafe_format_character(character)
}

fn is_unsafe_format_character(character: char) -> bool {
    matches!(
        character,
        '\u{061c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorBuffer {
    Rich(RichBuffer),
    Source(SourceBuffer),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EditorSnapshot {
    Rich { editor: RichEditor, revision: u64 },
}

impl EditorSnapshot {
    fn same_content(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Rich { editor: left, .. }, Self::Rich { editor: right, .. }) => {
                left.document == right.document
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Insert,
    Delete,
    Format,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EditTransaction {
    Metadata {
        before: TextMetadata,
        after: TextMetadata,
        before_revision: u64,
        after_revision: u64,
    },
    Rich {
        before: EditorSnapshot,
        after: EditorSnapshot,
        kind: EditKind,
    },
    Source {
        start: usize,
        removed: String,
        inserted: String,
        line_changes: Option<(Vec<SourceLineChange>, Vec<SourceLineChange>)>,
        before_metadata: TextMetadata,
        after_metadata: TextMetadata,
        before_cursor: Cursor,
        before_selection: Option<Selection>,
        before_revision: u64,
        after_cursor: Cursor,
        after_selection: Option<Selection>,
        after_revision: u64,
        kind: EditKind,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SourceSession {
    rich_before: EditorSnapshot,
    history_base: usize,
    start_revision: u64,
    rich_redo: Vec<EditTransaction>,
    exported_source: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BackgroundUpdate {
    pub changed: bool,
    pub wrapped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchSession {
    pub query: String,
    pub options: search::SearchOptions,
    pub revision: u64,
    pub matches: Arc<[Range<usize>]>,
    pub current: Option<usize>,
    pub first_match: usize,
    pub total_matches: usize,
    pub pending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorState {
    pub document: EditorDocument,
    pub mode: EditorMode,
    preview_images: Vec<PreviewImage>,
    access: EditorAccess,
    execution_read_only: bool,
    source_change_tracking: bool,
    source_line_changes: Vec<SourceLineChange>,
    /// Source-mode caret retained for compatibility. Rich mode uses
    /// [`RichEditor::cursor`] and never interprets this as a Markdown offset.
    pub cursor: Cursor,
    pub selection: Option<Selection>,
    pub viewport: EditorViewport,
    pub search: Option<SearchSession>,
    search_job: background::Latest<search::Completion>,
    computation_generation: u64,
    buffer: EditorBuffer,
    markdown_reading: Option<MarkdownReading>,
    undo_stack: Vec<EditTransaction>,
    redo_stack: Vec<EditTransaction>,
    history_limit: usize,
    revision: u64,
    saved_revision: u64,
    next_revision: u64,
    source_session: Option<SourceSession>,
    pending_saves: Vec<SaveSnapshot>,
    rich_word_count_cache: RichWordCountCache,
    line_change_cache: line_changes::Cache,
}

impl Default for EditorState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct EditorController;

fn import_rich_document(document: &EditorDocument) -> RichDocument {
    let source = document.source();
    // Opening in Rich mode does not need a source caret map.
    MarkdownCodec::import_with_position_map(
        &source,
        document.metadata.utf8_bom,
        rich_line_ending(document.metadata.preferred_line_ending),
        false,
    )
    .map(|import| import.document)
    .unwrap_or_else(|_| {
        let mut rich = RichDocument::new();
        rich.utf8_bom = document.metadata.utf8_bom;
        rich.preferred_line_ending = rich_line_ending(document.metadata.preferred_line_ending);
        let id = rich.allocate_node_id();
        rich.blocks.push(self::rich_document::RichBlock::imported(
            id,
            String::new(),
            source.to_string(),
            self::rich_document::RichBlockKind::OpaqueMarkdown {
                raw: source.into_owned(),
                reason: "Markdown could not be imported; edit this block in Source mode".to_owned(),
            },
        ));
        rich
    })
}

const fn rich_line_ending(ending: LineEnding) -> RichLineEnding {
    match ending {
        LineEnding::Lf => RichLineEnding::Lf,
        LineEnding::CrLf => RichLineEnding::CrLf,
        LineEnding::Cr => RichLineEnding::Cr,
    }
}

fn rich_line_column(editor: &RichEditor) -> (usize, usize) {
    let Some(cursor) = editor.cursor else {
        return (0, 0);
    };
    let mut containers = Vec::new();
    collect_projected_containers(&editor.projection().blocks, &mut containers);
    let mut line = 0usize;
    for (id, text) in containers {
        if id == cursor.container_id {
            let prefix = text
                .graphemes(true)
                .take(cursor.grapheme_offset)
                .collect::<String>();
            let local_lines = prefix.split('\n').collect::<Vec<_>>();
            line += local_lines.len().saturating_sub(1);
            let column = local_lines
                .last()
                .map_or(0, |segment| segment.graphemes(true).count());
            return (line, column);
        }
        line += text.matches('\n').count() + 1;
    }
    (line, 0)
}

fn collect_projected_containers(blocks: &[ProjectedBlock], output: &mut Vec<(NodeId, String)>) {
    for block in blocks {
        match &block.kind {
            ProjectedBlockKind::Paragraph { content }
            | ProjectedBlockKind::Heading { content, .. } => {
                output.push((
                    block.id,
                    content.iter().map(|span| span.text.as_str()).collect(),
                ));
            }
            ProjectedBlockKind::CodeBlock { code, .. } => output.push((block.id, code.clone())),
            ProjectedBlockKind::Quote { blocks } => collect_projected_containers(blocks, output),
            ProjectedBlockKind::List { items, .. } => {
                for item in items {
                    collect_projected_containers(&item.blocks, output);
                }
            }
            ProjectedBlockKind::Table { header, rows, .. } => {
                output.extend(header.iter().chain(rows.iter().flatten()).map(|cell| {
                    (
                        cell.id,
                        cell.content.iter().map(|span| span.text.as_str()).collect(),
                    )
                }));
            }
            ProjectedBlockKind::Rule | ProjectedBlockKind::OpaqueMarkdown { .. } => {}
        }
    }
}

fn legacy_blocks_from_projection(projection: &RichProjection) -> Vec<RenderBlock> {
    projection
        .blocks
        .iter()
        .map(legacy_block_from_projection)
        .collect()
}

fn legacy_block_from_projection(block: &ProjectedBlock) -> RenderBlock {
    let source_range = SourceRange::default();
    match &block.kind {
        ProjectedBlockKind::Paragraph { content } => RenderBlock::Paragraph {
            content: legacy_spans(content),
            source_range,
            content_range: source_range,
        },
        ProjectedBlockKind::Heading { level, content } => RenderBlock::Heading {
            level: *level,
            content: legacy_spans(content),
            source_range,
            content_range: source_range,
        },
        ProjectedBlockKind::Quote { blocks } => RenderBlock::Quote {
            blocks: blocks.iter().map(legacy_block_from_projection).collect(),
            source_range,
        },
        ProjectedBlockKind::CodeBlock { language, code, .. } => RenderBlock::CodeBlock {
            language: language.clone(),
            code: code.clone(),
            source_range,
            content_range: source_range,
        },
        ProjectedBlockKind::List {
            kind,
            start,
            tight,
            items,
        } => {
            let items = items
                .iter()
                .map(|item| {
                    let mut blocks = item
                        .blocks
                        .iter()
                        .map(legacy_block_from_projection)
                        .collect::<Vec<_>>();
                    let content = match blocks.first() {
                        Some(RenderBlock::Paragraph { content, .. })
                        | Some(RenderBlock::Heading { content, .. }) => content.clone(),
                        _ => Vec::new(),
                    };
                    if !blocks.is_empty() {
                        blocks.remove(0);
                    }
                    RenderListItem {
                        content,
                        children: blocks,
                        checked: item.checked,
                        source_range,
                    }
                })
                .collect();
            match kind {
                RichListKind::Bullet => RenderBlock::BulletList {
                    items,
                    tight: *tight,
                    source_range,
                },
                RichListKind::Ordered => RenderBlock::OrderedList {
                    start: *start,
                    items,
                    tight: *tight,
                    source_range,
                },
                RichListKind::Task => RenderBlock::TaskList {
                    items,
                    source_range,
                },
            }
        }
        ProjectedBlockKind::Table {
            alignments,
            header,
            rows,
        } => RenderBlock::Table {
            header: header
                .iter()
                .map(|cell| RenderTableCell {
                    content: legacy_spans(&cell.content),
                    source_range,
                })
                .collect(),
            rows: rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|cell| RenderTableCell {
                            content: legacy_spans(&cell.content),
                            source_range,
                        })
                        .collect()
                })
                .collect(),
            alignments: alignments
                .iter()
                .map(|alignment| match alignment {
                    RichTableAlignment::None => TableAlignment::None,
                    RichTableAlignment::Left => TableAlignment::Left,
                    RichTableAlignment::Center => TableAlignment::Center,
                    RichTableAlignment::Right => TableAlignment::Right,
                })
                .collect(),
            source_range,
        },
        ProjectedBlockKind::Rule => RenderBlock::Rule { source_range },
        ProjectedBlockKind::OpaqueMarkdown { raw, reason } => RenderBlock::Raw {
            kind: format!("opaque: {reason}"),
            source: raw.clone(),
            source_range,
        },
    }
}

fn legacy_spans(content: &[ProjectedInline]) -> Vec<RenderSpan> {
    content
        .iter()
        .map(|span| {
            let mut styles = Vec::new();
            if span.marks.bold {
                styles.push(InlineStyle::Bold);
            }
            if span.marks.italic {
                styles.push(InlineStyle::Italic);
            }
            if span.marks.strikethrough {
                styles.push(InlineStyle::Strikethrough);
            }
            if span.marks.code {
                styles.push(InlineStyle::Code);
            }
            if span.link.is_some() {
                styles.push(InlineStyle::Link);
            }
            if span.image.is_some() {
                styles.push(InlineStyle::Image);
            }
            if span.hard_break {
                styles.push(InlineStyle::HardBreak);
            }
            RenderSpan {
                text: span.text.clone(),
                styles,
                target: span
                    .link
                    .as_ref()
                    .map(|link| link.url.clone())
                    .or_else(|| span.image.as_ref().map(|image| image.url.clone())),
                title: span
                    .link
                    .as_ref()
                    .and_then(|link| link.title.clone())
                    .or_else(|| span.image.as_ref().and_then(|image| image.title.clone())),
                source_range: SourceRange::default(),
            }
        })
        .collect()
}

/// A half-open UTF-8 byte range into [`EditorDocument::source`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SourceRange {
    pub start: usize,
    pub end: usize,
}

impl SourceRange {
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub const fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }

    pub const fn contains(self, byte_offset: usize) -> bool {
        self.start <= byte_offset && byte_offset < self.end
    }
}

impl From<Range<usize>> for SourceRange {
    fn from(range: Range<usize>) -> Self {
        Self::new(range.start, range.end)
    }
}

impl From<SourceRange> for Range<usize> {
    fn from(range: SourceRange) -> Self {
        range.start..range.end
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineStyle {
    Bold,
    Italic,
    Strikethrough,
    Code,
    Link,
    Image,
    RawHtml,
    Footnote,
    HardBreak,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderSpan {
    pub text: String,
    pub styles: Vec<InlineStyle>,
    pub target: Option<String>,
    pub title: Option<String>,
    pub source_range: SourceRange,
}

impl RenderSpan {
    pub fn plain(text: impl Into<String>, source_range: SourceRange) -> Self {
        Self {
            text: text.into(),
            styles: Vec::new(),
            target: None,
            title: None,
            source_range,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderListItem {
    pub content: Vec<RenderSpan>,
    pub children: Vec<RenderBlock>,
    pub checked: Option<bool>,
    pub source_range: SourceRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderTableCell {
    pub content: Vec<RenderSpan>,
    pub source_range: SourceRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAlignment {
    None,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderBlock {
    Heading {
        level: u8,
        content: Vec<RenderSpan>,
        source_range: SourceRange,
        content_range: SourceRange,
    },
    Paragraph {
        content: Vec<RenderSpan>,
        source_range: SourceRange,
        content_range: SourceRange,
    },
    Quote {
        blocks: Vec<RenderBlock>,
        source_range: SourceRange,
    },
    CodeBlock {
        language: Option<String>,
        code: String,
        source_range: SourceRange,
        content_range: SourceRange,
    },
    BulletList {
        items: Vec<RenderListItem>,
        tight: bool,
        source_range: SourceRange,
    },
    OrderedList {
        start: usize,
        items: Vec<RenderListItem>,
        tight: bool,
        source_range: SourceRange,
    },
    TaskList {
        items: Vec<RenderListItem>,
        source_range: SourceRange,
    },
    Table {
        header: Vec<RenderTableCell>,
        rows: Vec<Vec<RenderTableCell>>,
        alignments: Vec<TableAlignment>,
        source_range: SourceRange,
    },
    Rule {
        source_range: SourceRange,
    },
    RawHtml {
        html: String,
        source_range: SourceRange,
    },
    Image {
        alt: String,
        url: String,
        title: Option<String>,
        source_range: SourceRange,
    },
    FootnoteDefinition {
        name: String,
        blocks: Vec<RenderBlock>,
        source_range: SourceRange,
    },
    PlainText {
        text: String,
        source_range: SourceRange,
    },
    Raw {
        kind: String,
        source: String,
        source_range: SourceRange,
    },
}

impl RenderBlock {
    pub const fn source_range(&self) -> SourceRange {
        match self {
            Self::Heading { source_range, .. }
            | Self::Paragraph { source_range, .. }
            | Self::Quote { source_range, .. }
            | Self::CodeBlock { source_range, .. }
            | Self::BulletList { source_range, .. }
            | Self::OrderedList { source_range, .. }
            | Self::TaskList { source_range, .. }
            | Self::Table { source_range, .. }
            | Self::Rule { source_range }
            | Self::RawHtml { source_range, .. }
            | Self::Image { source_range, .. }
            | Self::FootnoteDefinition { source_range, .. }
            | Self::PlainText { source_range, .. }
            | Self::Raw { source_range, .. } => *source_range,
        }
    }
}

fn render_plain_text(source: &str) -> Vec<RenderBlock> {
    if source.is_empty() {
        Vec::new()
    } else {
        vec![RenderBlock::PlainText {
            text: source.to_owned(),
            source_range: SourceRange::new(0, source.len()),
        }]
    }
}

fn apply_insert_text(state: &mut EditorState, text: &str) -> bool {
    if matches!(state.buffer, EditorBuffer::Source(_)) {
        return insert_text(state, text);
    }
    let before = state.snapshot();
    if let EditorBuffer::Rich(buffer) = &mut state.buffer {
        buffer.editor.insert_text(text);
    }
    state.commit_edit(before, EditKind::Insert)
}

fn apply_insert_newline(state: &mut EditorState) -> bool {
    let before = state.snapshot();
    if let EditorBuffer::Rich(buffer) = &mut state.buffer {
        buffer.editor.insert_newline();
    }
    state.commit_edit(before, EditKind::Insert)
}

fn apply_backspace(state: &mut EditorState) -> bool {
    if matches!(state.buffer, EditorBuffer::Source(_)) {
        return backspace(state);
    }
    let before = state.snapshot();
    if let EditorBuffer::Rich(buffer) = &mut state.buffer {
        buffer.editor.backspace();
    }
    state.commit_edit(before, EditKind::Delete)
}

fn apply_delete_forward(state: &mut EditorState) -> bool {
    if matches!(state.buffer, EditorBuffer::Source(_)) {
        return delete_forward(state);
    }
    let before = state.snapshot();
    if let EditorBuffer::Rich(buffer) = &mut state.buffer {
        buffer.editor.delete_forward();
    }
    state.commit_edit(before, EditKind::Delete)
}

fn apply_delete_selection(state: &mut EditorState) -> bool {
    if matches!(state.buffer, EditorBuffer::Source(_)) {
        return delete_selection(state, EditKind::Delete);
    }
    let before = state.snapshot();
    if let EditorBuffer::Rich(buffer) = &mut state.buffer {
        buffer.editor.delete_selection();
    }
    state.commit_edit(before, EditKind::Delete)
}

fn insert_text(state: &mut EditorState, text: &str) -> bool {
    if text.is_empty() && state.selected_range().is_none() {
        return false;
    }
    let range = active_edit_range(state);
    let cursor = Cursor {
        byte_offset: range.start + text.len(),
        preferred_column: None,
    };
    state.commit_source_edit(range, text, cursor, None, EditKind::Insert)
}

fn backspace(state: &mut EditorState) -> bool {
    if state.selected_range().is_some() {
        return delete_selection(state, EditKind::Delete);
    }
    let cursor = state.cursor.byte_offset;
    if cursor == 0 {
        return false;
    }
    let EditorBuffer::Source(buffer) = &state.buffer else {
        return false;
    };
    let start = buffer.previous_grapheme_boundary(cursor);
    replace_for_delete(state, start..cursor)
}

fn delete_forward(state: &mut EditorState) -> bool {
    if state.selected_range().is_some() {
        return delete_selection(state, EditKind::Delete);
    }
    let cursor = state.cursor.byte_offset;
    let EditorBuffer::Source(buffer) = &state.buffer else {
        return false;
    };
    if cursor >= buffer.len_bytes() {
        return false;
    }
    let end = buffer.next_grapheme_boundary(cursor);
    replace_for_delete(state, cursor..end)
}

fn delete_selection(state: &mut EditorState, kind: EditKind) -> bool {
    let Some(range) = state.selected_range() else {
        return false;
    };
    let range = semantic_delete_range(state, range.start..range.end);
    let cursor = Cursor {
        byte_offset: range.start,
        preferred_column: None,
    };
    state.commit_source_edit(range, "", cursor, None, kind)
}

fn replace_for_delete(state: &mut EditorState, range: Range<usize>) -> bool {
    let range = semantic_delete_range(state, range);
    let start = range.start;
    let cursor = Cursor {
        byte_offset: start,
        preferred_column: None,
    };
    state.commit_source_edit(range, "", cursor, None, EditKind::Delete)
}

fn semantic_delete_range(_state: &EditorState, range: Range<usize>) -> Range<usize> {
    range
}

fn active_edit_range(state: &EditorState) -> Range<usize> {
    state
        .selected_range()
        .map(Range::<usize>::from)
        .unwrap_or(state.cursor.byte_offset..state.cursor.byte_offset)
}

fn move_cursor(state: &mut EditorState, movement: CursorMove, extend_selection: bool) {
    if !extend_selection
        && let Some(selection) = state
            .selection
            .filter(|selection| !selection.is_collapsed())
    {
        let range = selection.range();
        match movement {
            CursorMove::Left | CursorMove::WordLeft | CursorMove::LineStart => {
                state.cursor.byte_offset = range.start;
                state.cursor.preferred_column = None;
                state.selection = None;
                return;
            }
            CursorMove::Right | CursorMove::WordRight | CursorMove::LineEnd => {
                state.cursor.byte_offset = range.end;
                state.cursor.preferred_column = None;
                state.selection = None;
                return;
            }
            _ => {}
        }
    }

    let EditorBuffer::Source(buffer) = &state.buffer else {
        return;
    };
    let current = state.cursor.byte_offset;
    let mut preferred_column = None;
    let target = match movement {
        CursorMove::Left => buffer.previous_grapheme_boundary(current),
        CursorMove::Right => buffer.next_grapheme_boundary(current),
        CursorMove::WordLeft => buffer.previous_word_boundary(current),
        CursorMove::WordRight => buffer.next_word_boundary(current),
        CursorMove::DocumentStart => 0,
        CursorMove::DocumentEnd => buffer.len_bytes(),
        CursorMove::LineStart => {
            let line = buffer.text.byte_to_line(buffer.normalize_position(current));
            buffer.line_range(line).map_or(0, |range| range.start)
        }
        CursorMove::LineEnd => {
            let line = buffer.text.byte_to_line(buffer.normalize_position(current));
            buffer
                .line_range(line)
                .map_or(buffer.len_bytes(), |range| range.end)
        }
        CursorMove::Up | CursorMove::Down => {
            let current = buffer.normalize_position(current);
            let line = buffer.text.byte_to_line(current);
            let target_line = if movement == CursorMove::Up {
                line.saturating_sub(1)
            } else {
                (line + 1).min(buffer.line_count().saturating_sub(1))
            };
            if target_line == line {
                preferred_column = state.cursor.preferred_column;
                current
            } else {
                let desired_column = state
                    .cursor
                    .preferred_column
                    .unwrap_or_else(|| line_column_for_offset(buffer, current).1);
                preferred_column = Some(desired_column);
                buffer
                    .byte_at_grapheme_column(target_line, desired_column)
                    .unwrap_or(current)
            }
        }
    };
    move_to(state, target, extend_selection);
    state.cursor.preferred_column = preferred_column;
}

fn move_to(state: &mut EditorState, byte_offset: usize, extend_selection: bool) {
    let EditorBuffer::Source(buffer) = &state.buffer else {
        return;
    };
    let target = buffer.normalize_position(byte_offset);
    let old_cursor = state.cursor.byte_offset;
    if extend_selection {
        let anchor = state
            .selection
            .map_or(old_cursor, |selection| selection.anchor);
        state.selection = (anchor != target).then_some(Selection::new(anchor, target));
    } else {
        state.selection = None;
    }
    state.cursor.byte_offset = target;
    state.cursor.preferred_column = None;
}

fn undo(state: &mut EditorState) -> bool {
    let Some(transaction) = state.undo_stack.last() else {
        return false;
    };
    let mode_matches = matches!(
        (&state.buffer, transaction),
        (EditorBuffer::Rich(_), EditTransaction::Rich { .. })
            | (EditorBuffer::Source(_), EditTransaction::Source { .. })
            | (_, EditTransaction::Metadata { .. })
    );
    if !mode_matches {
        return false;
    }
    state.search_job.cancel();
    let transaction = state.undo_stack.pop().expect("last transaction exists");
    match &transaction {
        EditTransaction::Metadata {
            before,
            before_revision,
            ..
        } => {
            state.document.metadata = *before;
            state.revision = *before_revision;
        }
        EditTransaction::Rich { before, .. } => state.restore_snapshot(before),
        EditTransaction::Source {
            start,
            removed,
            inserted,
            before_cursor,
            before_selection,
            before_revision,
            before_metadata,
            line_changes,
            ..
        } => {
            if let Some((_, undo_changes)) = line_changes {
                state.record_external_line_changes(undo_changes.iter().copied());
            } else {
                state.record_source_line_change(*start..*start + inserted.len(), removed);
            }
            let EditorBuffer::Source(buffer) = &mut state.buffer else {
                unreachable!("mode checked before applying Source undo")
            };
            let _ = buffer.replace_history_range(*start..*start + inserted.len(), removed);
            state.cursor = *before_cursor;
            state.selection = *before_selection;
            state.revision = *before_revision;
            state.document.metadata = *before_metadata;
        }
    }
    state.redo_stack.push(transaction);
    true
}

fn redo(state: &mut EditorState) -> bool {
    let Some(transaction) = state.redo_stack.last() else {
        return false;
    };
    let mode_matches = matches!(
        (&state.buffer, transaction),
        (EditorBuffer::Rich(_), EditTransaction::Rich { .. })
            | (EditorBuffer::Source(_), EditTransaction::Source { .. })
            | (_, EditTransaction::Metadata { .. })
    );
    if !mode_matches {
        return false;
    }
    state.search_job.cancel();
    let transaction = state.redo_stack.pop().expect("last transaction exists");
    match &transaction {
        EditTransaction::Metadata {
            after,
            after_revision,
            ..
        } => {
            state.document.metadata = *after;
            state.revision = *after_revision;
        }
        EditTransaction::Rich { after, .. } => state.restore_snapshot(after),
        EditTransaction::Source {
            start,
            removed,
            inserted,
            after_cursor,
            after_selection,
            after_revision,
            after_metadata,
            line_changes,
            ..
        } => {
            if let Some((redo_changes, _)) = line_changes {
                state.record_external_line_changes(redo_changes.iter().copied());
            } else {
                state.record_source_line_change(*start..*start + removed.len(), inserted);
            }
            let EditorBuffer::Source(buffer) = &mut state.buffer else {
                unreachable!("mode checked before applying Source redo")
            };
            let _ = buffer.replace_history_range(*start..*start + removed.len(), inserted);
            state.cursor = *after_cursor;
            state.selection = *after_selection;
            state.revision = *after_revision;
            state.document.metadata = *after_metadata;
        }
    }
    state.undo_stack.push(transaction);
    true
}

fn line_ranges(source: &str) -> Vec<Range<usize>> {
    let bytes = source.as_bytes();
    let mut ranges = Vec::new();
    let mut start = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' if bytes.get(index + 1) == Some(&b'\n') => {
                ranges.push(start..index);
                index += 2;
                start = index;
            }
            b'\r' | b'\n' => {
                ranges.push(start..index);
                index += 1;
                start = index;
            }
            _ => index += 1,
        }
    }
    ranges.push(start..source.len());
    ranges
}

fn line_column_for_offset(buffer: &SourceBuffer, byte_offset: usize) -> (usize, usize) {
    let offset = buffer.normalize_position(byte_offset);
    let line_index = buffer.text.byte_to_line(offset);
    let Some(line) = buffer.line_range(line_index) else {
        return (0, 0);
    };
    let column = buffer.line_grapheme_column(line, offset);
    (line_index, column)
}
