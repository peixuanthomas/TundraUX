use super::source::{source_display_line_ranges, source_horizontal_content_width};
use super::*;
pub use document_engine::{EditorToolbarAction, EditorToolbarState};
pub use tundra_sdk::document::commands::{EditorConfigAction, EditorMenuAction};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EditorFocus {
    MenuBar,
    MarkdownReadingToggle,
    Toolbar,
    #[default]
    Canvas,
    StatusBar,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EditorVimMode {
    #[default]
    Normal,
    Insert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMenu {
    File,
    Edit,
    Insert,
    Format,
    View,
    Script,
    Settings,
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorSearchControl {
    Query,
    Replacement,
    MatchCase,
    WholeWord,
    Regex,
    Previous,
    Next,
    Replace,
    ReplaceAll,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSearchBar {
    pub labels: tundra_sdk::document::search::Labels,
    pub query: crate::components::TextInput,
    pub replacement: crate::components::TextInput,
    pub replace: bool,
    pub focus: Option<EditorSearchControl>,
    pub options: document_engine::search::SearchOptions,
    pub message: Option<String>,
}

impl EditorSearchBar {
    pub fn new(labels: tundra_sdk::document::search::Labels) -> Self {
        Self {
            labels,
            query: crate::components::TextInput::new("editor.search.query")
                .with_horizontal_scroll(true),
            replacement: crate::components::TextInput::new("editor.search.replacement")
                .with_horizontal_scroll(true),
            replace: false,
            focus: Some(EditorSearchControl::Query),
            options: document_engine::search::SearchOptions {
                case_sensitive: false,
                ..Default::default()
            },
            message: None,
        }
    }
}

pub fn editor_replacement_message(
    preview: tundra_sdk::document::search::ReplacementPreview<'_>,
    line_at: impl Fn(usize) -> Option<usize>,
) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    let snippet = |value: &str| {
        let text: String = value.graphemes(true).take(100).collect();
        format!("{text:?}")
    };
    let mut lines = vec![preview.summary.render_current()];
    for edit in preview.edits {
        lines.push(i18n::tr!(
            "ui-editor-replacement-row",
            line = line_at(edit.range.start).unwrap_or(0) + 1,
            before = snippet(&edit.original),
            after = snippet(&edit.replacement),
        ));
    }
    if let Some(notice) = preview.notice {
        lines.push(notice.render_current());
    }
    lines.join("\n")
}

pub fn editor_search_controls(replace: bool) -> Vec<EditorSearchControl> {
    use EditorSearchControl::*;
    let mut controls = vec![Query];
    if replace {
        controls.push(Replacement);
    }
    controls.extend([MatchCase, WholeWord, Regex, Previous, Next]);
    if replace {
        controls.extend([Replace, ReplaceAll]);
    }
    controls.push(Close);
    controls
}

impl EditorSearchBar {
    pub fn label(&self, control: EditorSearchControl) -> String {
        use EditorSearchControl::*;
        let key = match control {
            Query => "ui-editor-find",
            Replacement => "ui-editor-replace",
            MatchCase => self.labels.match_case,
            WholeWord => self.labels.whole_word,
            Regex => self.labels.regex,
            Previous => return super::layout::menu_action_label(EditorMenuAction::FindPrevious),
            Next => return super::layout::menu_action_label(EditorMenuAction::FindNext),
            Replace => "ui-editor-search-replace",
            ReplaceAll => "ui-editor-search-replace-all",
            Close => "ui-editor-search-close",
        };
        i18n::tr!(key)
    }

    pub(super) fn prefix(&self, control: EditorSearchControl) -> String {
        format!(" {}: ", self.label(control))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorQuickAction {
    Bold,
    Italic,
    Paragraph,
    Heading(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSettingsViewModel {
    pub description: tundra_sdk::document::cursor::Form,
    pub interaction: crate::components::FormInteraction,
    pub selected: usize,
}

impl EditorSettingsViewModel {
    pub fn dialog(&self) -> crate::components::FormDialog {
        use crate::components::{
            FormAction, FormButton, FormControl, FormDialog, FormField, TextInput,
        };
        use tundra_sdk::document::cursor::{Action, Value};

        let description = &self.description;
        let fields = description
            .fields
            .iter()
            .map(|field| {
                let label = field.label.render_current();
                let label = match field.shortcut {
                    Some(key) => format!("{} {label}", key.label()),
                    None => label,
                };
                let mut input = match &field.value {
                    Value::Enabled(enabled) => FormField::toggle(field.id, label, *enabled),
                    Value::Number {
                        value,
                        limits: (minimum, maximum, step),
                        display,
                        ..
                    } => {
                        let mut input = TextInput::new(field.id);
                        input.set_value(display.render_current());
                        FormField {
                            control: FormControl::Number {
                                minimum: *minimum,
                                maximum: *maximum,
                                step: *step,
                            },
                            read_only: true,
                            input: Some(input),
                            ..FormField::text(field.id, label, value.to_string())
                        }
                    }
                };
                input.disabled = !description.editable;
                input
            })
            .collect();
        let mut form = FormDialog::new(
            "editor.settings",
            description.title.render_current(),
            fields,
        );
        form.message = description.message.render_current();
        form.selected = self.selected;
        form.buttons = description
            .actions
            .iter()
            .map(|action| {
                let kind = match action.action {
                    Action::RestoreDefaults => FormAction::Custom(action.id.into()),
                    Action::Save => FormAction::Submit,
                    Action::Cancel => FormAction::Cancel,
                };
                let label = format!(
                    "{} {}",
                    action.shortcut.label(),
                    action.label.render_current()
                );
                let mut button = FormButton::new(action.id, label, kind);
                button.disabled = !description.editable && action.action != Action::Cancel;
                button
            })
            .collect();
        form.with_interaction(self.interaction.clone())
    }

    pub fn activate_shortcut(
        &self,
        form: &mut crate::components::FormDialog,
        key: &crate::KeyEvent,
    ) -> Option<crate::components::FormEvent> {
        use crate::components::{AppShortcut, FormEvent};

        let shortcut = key.shortcut()?;
        let index = self
            .description
            .fields
            .iter()
            .map(|field| field.shortcut)
            .chain(
                self.description
                    .actions
                    .iter()
                    .map(|action| Some(action.shortcut)),
            )
            .position(|key| key == Some(shortcut))?;
        if key.phase != crate::InputPhase::Press {
            return Some(FormEvent::None);
        }
        form.interaction.cancel_pointer();
        form.selected = index;
        form.field_scroll = None;
        Some(if let Some(button) = index.checked_sub(form.fields.len()) {
            form.activate_button(button)
        } else {
            form.activate_field(index)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorQuickMenuViewModel {
    /// Absolute terminal-cell coordinate used to anchor the popup.
    pub anchor: (u16, u16),
    pub block_actions_enabled: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EditorSpanColor {
    #[default]
    Normal,
    Accent,
    Muted,
    Warning,
    Error,
}

/// A half-open UTF-8 byte range in the canonical editor source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EditorSourceRange {
    pub start: usize,
    pub end: usize,
}

/// Mode-aware document coordinate used by input routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorDocumentPosition {
    Rich(RichPosition),
    /// UTF-8 byte boundary in Source mode.
    Source(usize),
}

impl EditorSourceRange {
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }
}

/// A semantic inline run. The application does not need to construct Ratatui styles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorRenderSpan {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub underlined: bool,
    pub inline_code: bool,
    pub link: bool,
    pub color: EditorSpanColor,
    /// Optional mapping back to the exact Markdown/plain-text source.
    /// This is a legacy/Source-mode compatibility field; Rich input routing
    /// uses `rich_range` exclusively.
    pub source_range: Option<EditorSourceRange>,
    /// Logical range in the in-memory rich document. Its length is measured in
    /// grapheme clusters and normally matches the visible text in this span.
    pub rich_range: Option<RichRange>,
    /// Prepared inline graphic. `text` remains its readable and copyable fallback.
    pub media: Option<EditorPreviewGraphic>,
}

impl EditorRenderSpan {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn strong(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            bold: true,
            ..Self::default()
        }
    }

    pub fn emphasis(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            italic: true,
            ..Self::default()
        }
    }

    pub fn code(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            inline_code: true,
            ..Self::default()
        }
    }

    pub fn with_link(mut self) -> Self {
        self.link = true;
        self.underlined = true;
        self.color = EditorSpanColor::Accent;
        self
    }

    pub fn with_source_range(mut self, source_range: EditorSourceRange) -> Self {
        self.source_range = Some(source_range);
        self
    }

    pub fn with_rich_range(mut self, rich_range: RichRange) -> Self {
        self.rich_range = Some(rich_range);
        self
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EditorTableAlignment {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorTableCell {
    pub spans: Vec<EditorRenderSpan>,
}

impl EditorTableCell {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            spans: vec![EditorRenderSpan::plain(text)],
        }
    }
}

/// Semantic Markdown blocks consumed by the terminal renderer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorRenderBlock {
    Paragraph(Vec<EditorRenderSpan>),
    Heading {
        level: u8,
        spans: Vec<EditorRenderSpan>,
    },
    PreviewHeading {
        level: u8,
        spans: Vec<EditorRenderSpan>,
        graphic: EditorPreviewGraphic,
    },
    BulletListItem {
        depth: u8,
        checked: Option<bool>,
        spans: Vec<EditorRenderSpan>,
    },
    OrderedListItem {
        depth: u8,
        number: u64,
        spans: Vec<EditorRenderSpan>,
    },
    Quote {
        depth: u8,
        spans: Vec<EditorRenderSpan>,
    },
    CodeBlock {
        language: Option<String>,
        lines: Vec<String>,
    },
    RichCodeBlock {
        language: Option<String>,
        lines: Vec<EditorRenderSpan>,
    },
    Table {
        header: Vec<EditorTableCell>,
        rows: Vec<Vec<EditorTableCell>>,
        alignments: Vec<EditorTableAlignment>,
    },
    /// A table projected from the native rich document model.
    ///
    /// Unlike the legacy [`EditorRenderBlock::Table`] payload, this variant
    /// has a stable identity and never requires a Markdown source range for
    /// layout, resizing, or structural edge commands.
    RichTable {
        table_id: NodeId,
        header: Vec<EditorTableCell>,
        rows: Vec<Vec<EditorTableCell>>,
        alignments: Vec<EditorTableAlignment>,
    },
    HorizontalRule,
    RawHtml(String),
    /// The original Markdown is rendered verbatim until an image protocol overlay is available.
    Image {
        markdown: String,
    },
    Picture {
        id: u64,
        image: document_engine::PreviewImage,
    },
    PreviewGraphic {
        graphic: EditorPreviewGraphic,
        kind: EditorPreviewGraphicKind,
        fallback: String,
        range: Option<RichRange>,
    },
    Footnote {
        label: String,
        spans: Vec<EditorRenderSpan>,
    },
    Blank,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorPreviewGraphic {
    pub id: u64,
    pub image: Arc<document_engine::PreviewImage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorPreviewGraphicKind {
    Picture,
    Math,
    Mermaid,
}

impl EditorRenderBlock {
    pub fn paragraph(text: impl Into<String>) -> Self {
        Self::Paragraph(vec![EditorRenderSpan::plain(text)])
    }

    pub fn heading(level: u8, text: impl Into<String>) -> Self {
        Self::Heading {
            level: level.clamp(1, 6),
            spans: vec![EditorRenderSpan::plain(text)],
        }
    }

    /// Returns the stable native-document identity for Rich tables.
    pub const fn table_id(&self) -> Option<NodeId> {
        match self {
            Self::RichTable { table_id, .. } => Some(*table_id),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct EditorTextPosition {
    /// A line in the flattened, rendered document (before vertical scrolling).
    pub line: usize,
    /// A terminal-cell column in that line (before horizontal scrolling).
    pub column: usize,
}

impl EditorTextPosition {
    pub const fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorSelection {
    pub anchor: EditorTextPosition,
    pub active: EditorTextPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorSourceSelection {
    pub anchor: usize,
    pub active: usize,
}

impl EditorSourceSelection {
    pub const fn new(anchor: usize, active: usize) -> Self {
        Self { anchor, active }
    }

    pub const fn normalized(self) -> EditorSourceRange {
        EditorSourceRange::new(
            if self.anchor < self.active {
                self.anchor
            } else {
                self.active
            },
            if self.anchor > self.active {
                self.anchor
            } else {
                self.active
            },
        )
    }
}

/// Source metadata for one entry in [`EditorViewModel::blocks`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EditorBlockSourceMap {
    pub source_range: EditorSourceRange,
    pub content_range: Option<EditorSourceRange>,
}

impl EditorBlockSourceMap {
    pub const fn new(source_range: EditorSourceRange) -> Self {
        Self {
            source_range,
            content_range: None,
        }
    }

    pub const fn with_content_range(mut self, content_range: EditorSourceRange) -> Self {
        self.content_range = Some(content_range);
        self
    }

    pub(super) const fn anchor(self) -> usize {
        match self.content_range {
            Some(range) => range.start,
            None => self.source_range.start,
        }
    }
}

impl EditorSelection {
    pub const fn new(anchor: EditorTextPosition, active: EditorTextPosition) -> Self {
        Self { anchor, active }
    }

    pub fn normalized(self) -> (EditorTextPosition, EditorTextPosition) {
        if self.anchor <= self.active {
            (self.anchor, self.active)
        } else {
            (self.active, self.anchor)
        }
    }

    pub fn contains(self, position: EditorTextPosition) -> bool {
        let (start, end) = self.normalized();
        start <= position && position < end
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EditorImageProtocolStatus {
    Detecting,
    #[default]
    Unsupported,
    Available,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorVimInstallViewModel {
    pub progress: tundra_sdk::install::Progress,
    pub cancelling: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorScriptBreakpoint {
    /// One-based logical source line, independent of soft wrapping.
    pub line: usize,
    pub enabled: bool,
    pub verified: bool,
    pub rejected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorViewModel {
    pub pdf: Option<EditorPdfViewModel>,
    pub video: Option<EditorVideoViewModel>,
    pub picture_zoom: Option<EditorPreviewZoom>,
    pub script_available: bool,
    pub script_settings_available: bool,
    pub script_breakpoints: Option<Arc<[EditorScriptBreakpoint]>>,
    pub script_execution_line: Option<usize>,
    pub vim_available: bool,
    pub vim_mode: Option<EditorVimMode>,
    pub vim_terminal: Option<Arc<crate::CommandLineTerminalSnapshot>>,
    pub vim_install: Option<EditorVimInstallViewModel>,
    pub search_bar: Option<EditorSearchBar>,
    pub selected_menu: EditorMenu,
    pub selected_menu_action: usize,
    pub status_actions: Vec<(EditorMenuAction, String)>,
    pub configuration: bool,
    pub config_form: Option<Box<crate::ManagementViewModel>>,
    pub file_name: String,
    pub path_hint: Option<String>,
    pub dirty: bool,
    pub read_only: bool,
    /// Byte range currently loaded for a read-only, potentially tailed document.
    pub read_window: Option<EditorReadWindowViewModel>,
    /// Whether the backing diagnostic document can be reloaded from the editor.
    pub reload_available: bool,
    /// `None` hides the toggle, `Some(false)` shows Source, and `Some(true)` shows Reading.
    pub markdown_reading: Option<bool>,
    pub mode: EditorMode,
    pub focus: EditorFocus,
    pub open_menu: Option<EditorMenu>,
    pub context_menu_anchor: Option<(u16, u16)>,
    pub settings: Option<EditorSettingsViewModel>,
    pub quick_menu: Option<EditorQuickMenuViewModel>,
    pub selected_toolbar_action: Option<EditorToolbarAction>,
    pub blocks: Vec<EditorRenderBlock>,
    /// Optional shared Rich projection. When present this is authoritative
    /// over the legacy `blocks` vector, allowing callers to reuse a cached
    /// projection without deep-cloning every block for each frame.
    pub shared_blocks: Option<Arc<[EditorRenderBlock]>>,
    pub read_only_layout: Option<EditorReadOnlyLayoutState>,
    pub source_lines: Vec<String>,
    /// Cached half-open byte ranges for Source-mode lines. This is populated
    /// alongside `source_lines` by [`EditorViewModel::source`] so layout can
    /// prepare a viewport without rescanning or allocating for the full file.
    pub source_line_ranges: Vec<EditorSourceRange>,
    /// Optional viewport-only Source data. When present it is authoritative
    /// for layout and avoids materializing the full document in the UI model.
    pub source_window: Option<EditorSourceWindow>,
    /// LSH token ranges in canonical source bytes, shared across frames.
    pub syntax_highlights: Arc<[document_engine::syntax::SyntaxToken]>,
    pub search_matches: Arc<[std::ops::Range<usize>]>,
    pub soft_wrap: bool,
    pub wrap_layout: Option<Arc<document_engine::soft_wrap::WrapLayout>>,
    /// Legacy projection retained for integrations; rendering uses `syntax_highlights`.
    pub c_highlights: Arc<[document_engine::c_syntax::CToken]>,
    /// Saved-text differences indexed by absolute source line; empty for clean files.
    pub line_markers: Arc<[document_engine::line_changes::LineMarker]>,
    pub scroll_line: usize,
    pub horizontal_scroll: usize,
    /// Source-mode horizontal extent in terminal cells: the widest line plus
    /// its trailing caret cell, with an empty document therefore measuring
    /// one cell. Viewport-only callers supply this from the document model so
    /// layout never needs to rescan a large file merely to size the scrollbar.
    pub horizontal_content_width: usize,
    pub cursor: Option<EditorTextPosition>,
    pub selection: Option<EditorSelection>,
    /// Logical Rich-mode cursor. When present, this is authoritative and the
    /// renderer never consults Markdown byte offsets.
    pub rich_cursor: Option<RichPosition>,
    /// Logical Rich-mode selection. Endpoints remain directional so callers
    /// can preserve anchor/focus semantics across blocks.
    pub rich_selection: Option<RichRange>,
    /// Canonical source used only for visual-to-byte mapping. `None` preserves
    /// the legacy visual line/column contract.
    pub source: Option<String>,
    /// Parallel to `blocks`. Missing entries simply disable source mapping for
    /// the corresponding block.
    pub block_sources: Vec<EditorBlockSourceMap>,
    /// Optional user-sized table columns, parallel to `blocks`. Empty entries
    /// keep the natural Markdown table widths. This remains for legacy
    /// source-backed table projections.
    pub table_column_widths: Vec<Vec<usize>>,
    /// User-sized Rich table columns keyed by the table's stable document ID.
    /// Inserting or removing blocks before a table therefore cannot move its
    /// width state to a different table.
    pub rich_table_column_widths: BTreeMap<NodeId, Vec<usize>>,
    pub cursor_offset: Option<usize>,
    pub selection_offsets: Option<EditorSourceSelection>,
    pub toolbar: EditorToolbarState,
    pub word_count: usize,
    pub encoding: String,
    pub line_ending: String,
    pub image_protocol: EditorImageProtocolStatus,
    pub image_cell_size: [u16; 2],
    /// Whether the terminal confirmed support for OSC 66 multi-cell text.
    pub text_sizing_protocol: bool,
    pub status_message: Option<String>,
}

impl EditorViewModel {
    pub fn new(file_name: impl Into<String>, blocks: Vec<EditorRenderBlock>) -> Self {
        Self {
            pdf: None,
            video: None,
            picture_zoom: None,
            script_available: false,
            script_settings_available: true,
            script_breakpoints: None,
            script_execution_line: None,
            vim_available: true,
            vim_mode: None,
            vim_terminal: None,
            vim_install: None,
            search_bar: None,
            selected_menu: EditorMenu::File,
            selected_menu_action: 0,
            status_actions: vec![
                (
                    EditorMenuAction::Language,
                    i18n::tr!("ui-editor-language-text"),
                ),
                (EditorMenuAction::LineEnding, "LF".into()),
                (EditorMenuAction::Encoding, "UTF-8".into()),
                (
                    EditorMenuAction::Indentation,
                    i18n::tr!("ui-editor-indent-spaces", count = 4),
                ),
            ],
            configuration: false,
            config_form: None,
            file_name: file_name.into(),
            path_hint: None,
            dirty: false,
            read_only: false,
            read_window: None,
            reload_available: false,
            markdown_reading: None,
            mode: EditorMode::Rich,
            focus: EditorFocus::Canvas,
            open_menu: None,
            context_menu_anchor: None,
            settings: None,
            quick_menu: None,
            selected_toolbar_action: None,
            blocks,
            shared_blocks: None,
            read_only_layout: None,
            source_lines: vec![String::new()],
            source_line_ranges: Vec::new(),
            source_window: None,
            c_highlights: Arc::from([]),
            syntax_highlights: Arc::from([]),
            search_matches: Arc::from([]),
            soft_wrap: false,
            wrap_layout: None,
            line_markers: Arc::from([]),
            scroll_line: 0,
            horizontal_scroll: 0,
            horizontal_content_width: 1,
            cursor: Some(EditorTextPosition::default()),
            selection: None,
            rich_cursor: None,
            rich_selection: None,
            source: None,
            block_sources: Vec::new(),
            table_column_widths: Vec::new(),
            rich_table_column_widths: BTreeMap::new(),
            cursor_offset: None,
            selection_offsets: None,
            toolbar: EditorToolbarState::default(),
            word_count: 0,
            encoding: "UTF-8".to_string(),
            line_ending: "LF".to_string(),
            image_protocol: EditorImageProtocolStatus::Unsupported,
            image_cell_size: [8, 16],
            text_sizing_protocol: false,
            status_message: None,
        }
    }

    pub(super) fn canvas_read_only(&self) -> bool {
        self.read_only || self.markdown_reading == Some(true)
    }

    pub(super) fn action_enabled(&self, action: EditorMenuAction) -> bool {
        match action {
            EditorMenuAction::ScriptSettings => self.script_settings_available,
            EditorMenuAction::Config(config) => {
                matches!(config, EditorConfigAction::Menu | EditorConfigAction::Open)
                    || self.configuration
            }
            _ => action.enabled(
                &self.toolbar,
                self.read_only,
                self.markdown_reading == Some(true),
                self.mode,
            ),
        }
    }

    pub(super) fn toolbar_action_enabled(&self, action: EditorToolbarAction) -> bool {
        self.action_enabled(EditorMenuAction::Toolbar(action))
    }

    pub fn source(file_name: impl Into<String>, source: impl AsRef<str>) -> Self {
        let source = source.as_ref();
        let mut model = Self::new(file_name, Vec::new());
        model.mode = EditorMode::Source;
        model.source = Some(source.to_owned());
        model.syntax_highlights = document_engine::syntax::highlight_text(&model.file_name, source);
        model.source_line_ranges = source_display_line_ranges(source);
        model.horizontal_content_width =
            source_horizontal_content_width(source, &model.source_line_ranges);
        model.source_lines = model
            .source_line_ranges
            .iter()
            .map(|range| {
                source
                    .get(range.start..range.end)
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect();
        if model.source_lines.is_empty() {
            model.source_lines.push(String::new());
        }
        model.word_count = source.split_whitespace().count();
        model
    }

    pub fn new_shared(file_name: impl Into<String>, blocks: Arc<[EditorRenderBlock]>) -> Self {
        let mut model = Self::new(file_name, Vec::new());
        model.shared_blocks = Some(blocks);
        model
    }

    /// Builds a Source-mode model from a bounded, globally-addressed window.
    /// The caller may update the remaining editor metadata and cursor fields
    /// exactly as it would for [`Self::source`].
    pub fn source_viewport(
        file_name: impl Into<String>,
        first_line: usize,
        total_line_count: usize,
        lines: Vec<EditorSourceWindowLine>,
    ) -> Self {
        let mut model = Self::new(file_name, Vec::new());
        model.mode = EditorMode::Source;
        // Keep the legacy projection bounded to the same window. Small
        // documents therefore preserve callers that inspect `source_lines`,
        // while large documents never regain a full-text duplicate.
        model.source_lines = lines
            .iter()
            .map(|line| line.text.as_ref().to_owned())
            .collect();
        model.scroll_line = first_line;
        model.source_window = Some(EditorSourceWindow {
            first_line,
            total_line_count,
            lines,
        });
        model
    }

    /// Returns user-specified widths for a table block. Rich tables use their
    /// stable ID; legacy tables fall back to the block-parallel source state.
    pub fn table_widths_for_block(
        &self,
        block_index: usize,
        table_id: Option<NodeId>,
    ) -> Option<&[usize]> {
        match table_id {
            Some(table_id) => self
                .rich_table_column_widths
                .get(&table_id)
                .map(Vec::as_slice),
            None => self.table_column_widths.get(block_index).map(Vec::as_slice),
        }
    }

    /// Rich blocks used by layout and rendering, regardless of whether the
    /// caller supplied the legacy owned vector or a cached shared projection.
    pub fn render_blocks(&self) -> &[EditorRenderBlock] {
        self.shared_blocks.as_deref().unwrap_or(&self.blocks)
    }
}
