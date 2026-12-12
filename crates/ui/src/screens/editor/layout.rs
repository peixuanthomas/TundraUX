use super::document::*;
use super::source::*;
use super::*;
use crate::components::{Scrollbar, ScrollbarOrientation, terminal_width};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorMenuLayout {
    pub menu: EditorMenu,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorMenuItemLayout {
    pub action: EditorMenuAction,
    pub area: Rect,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorSettingsFieldLayout {
    pub field: EditorSettingsField,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorSettingsControlLayout {
    pub control: EditorSettingsControl,
    pub area: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSettingsLayout {
    pub main: Rect,
    pub dialog: Rect,
    pub fields: Vec<EditorSettingsFieldLayout>,
    pub controls: Vec<EditorSettingsControlLayout>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorReadWindowViewModel {
    pub start_byte: u64,
    pub total_bytes: u64,
}

/// One horizontally clipped Source-mode line. Byte offsets and display
/// columns remain global to the canonical document even though only the
/// visible text is materialized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSourceWindowLine {
    pub visible_byte_range: EditorSourceRange,
    pub start_column: usize,
    pub text: Arc<str>,
}

impl EditorSourceWindowLine {
    pub fn new(
        visible_byte_range: EditorSourceRange,
        start_column: usize,
        text: impl Into<Arc<str>>,
    ) -> Self {
        Self {
            visible_byte_range,
            start_column,
            text: text.into(),
        }
    }
}

/// Materialized Source-mode viewport. `first_line` and `total_line_count`
/// keep scrolling and hit testing in global document coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSourceWindow {
    pub first_line: usize,
    pub total_line_count: usize,
    pub lines: Vec<EditorSourceWindowLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorQuickMenuItemLayout {
    pub action: EditorQuickAction,
    pub area: Rect,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorToolbarItemLayout {
    pub action: EditorToolbarAction,
    pub area: Rect,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorModeLayout {
    pub mode: EditorMode,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorLineLayout {
    pub document_line: usize,
    pub block_index: Option<usize>,
    pub horizontally_scrollable: bool,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorBlockArea {
    pub block_index: usize,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorScrollbarLayout {
    pub track: Rect,
    pub thumb: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorTableResizeHandle {
    /// Stable Rich table identity. `None` denotes a legacy source-backed
    /// projection whose structural commands still use `block_index`.
    pub table_id: Option<NodeId>,
    pub block_index: usize,
    pub column_index: usize,
    pub width: usize,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorTableEdge {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorTableEdgeHandle {
    /// Stable Rich table identity. Present for native Rich tables even when
    /// no Markdown source mapping exists.
    pub table_id: Option<NodeId>,
    pub block_index: usize,
    pub edge: EditorTableEdge,
    /// Legacy source-backed identity. Native Rich tables leave this empty.
    pub source_range: Option<EditorSourceRange>,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorHitTarget {
    Pdf(EditorPdfAction),
    MenuScroll,
    Search(EditorSearchControl),
    SettingsControl(EditorSettingsControl),
    SettingsField(EditorSettingsField),
    SettingsDialog,
    QuickMenuAction(EditorQuickAction),
    QuickMenuPopup,
    Menu(EditorMenu),
    MenuAction(EditorMenuAction),
    MenuPopup,
    Toolbar(EditorToolbarAction),
    Mode(EditorMode),
    TableResize {
        block_index: usize,
        column_index: usize,
        width: usize,
    },
    /// Column boundary in a native Rich table.
    RichTableResize {
        table_id: NodeId,
        column_index: usize,
        width: usize,
    },
    TableEdge {
        block_index: usize,
        edge: EditorTableEdge,
        source_range: EditorSourceRange,
    },
    /// Structural left/right edge in a native Rich table.
    RichTableEdge {
        table_id: NodeId,
        edge: EditorTableEdge,
    },
    Canvas(EditorTextPosition),
    VerticalScrollbar,
    HorizontalScrollbar,
    StatusBar,
    Reload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorCanvasHit {
    pub visual: EditorTextPosition,
    pub byte_offset: usize,
    /// False when the rendered cell is synthetic or cannot be mapped to one
    /// exact source grapheme. Callers must not edit through such a hit.
    pub editable: bool,
}

/// Result of a mode-aware canvas hit test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorDocumentHit {
    pub visual: EditorTextPosition,
    pub position: EditorDocumentPosition,
    /// False for read-only or synthetic display cells. The position remains a
    /// useful cursor anchor, but callers must not mutate through it.
    pub editable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorRichBoundary {
    pub column: usize,
    pub position: RichPosition,
    pub editable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorRichLineMap {
    pub document_line: usize,
    pub boundaries: Vec<EditorRichBoundary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorSourceBoundary {
    pub column: usize,
    pub byte_offset: usize,
    /// `true` for a glyph backed by document content, `false` for a virtual
    /// bullet/border/prefix. Cursor projection prefers editable boundaries.
    pub editable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSourceLineMap {
    pub document_line: usize,
    pub boundaries: Vec<EditorSourceBoundary>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorLayout {
    pub pdf: Option<EditorPdfLayout>,
    pub video: Option<EditorVideoLayout>,
    pub picture_window: Option<EditorPreviewWindow>,
    pub vim_toggle: Rect,
    pub markdown_reading_toggle: Rect,
    pub menu_scrollbar: Option<Rect>,
    pub search_items: Vec<(EditorSearchControl, Rect)>,
    pub status_items: Vec<EditorMenuItemLayout>,
    pub wrap_layout: Option<Arc<app::editor::soft_wrap::WrapLayout>>,
    pub mode: EditorMode,
    pub area: Rect,
    pub menu_bar: Rect,
    pub toolbar: Rect,
    pub canvas_panel: Rect,
    /// Fixed source line numbers and change indicators, outside the text hit area.
    pub gutter: Rect,
    /// Text cells only; borders, gutter and optional scrollbars are excluded.
    pub canvas: Rect,
    pub status_bar: Rect,
    pub reload_button: Rect,
    pub menus: Vec<EditorMenuLayout>,
    pub menu_popup: Option<Rect>,
    pub menu_items: Vec<EditorMenuItemLayout>,
    pub settings: Option<EditorSettingsLayout>,
    pub quick_menu_popup: Option<Rect>,
    pub quick_menu_items: Vec<EditorQuickMenuItemLayout>,
    pub toolbar_items: Vec<EditorToolbarItemLayout>,
    pub modes: Vec<EditorModeLayout>,
    pub line_areas: Vec<EditorLineLayout>,
    pub block_areas: Vec<EditorBlockArea>,
    /// Subset of `block_areas` that can receive a ratatui-image overlay.
    pub image_areas: Vec<EditorBlockArea>,
    pub table_edge_handles: Vec<EditorTableEdgeHandle>,
    pub table_resize_handles: Vec<EditorTableResizeHandle>,
    pub vertical_scrollbar: Option<EditorScrollbarLayout>,
    pub horizontal_scrollbar: Option<EditorScrollbarLayout>,
    pub visible_start: usize,
    pub visible_capacity: usize,
    pub document_line_count: usize,
    pub horizontal_scroll: usize,
    pub horizontal_content_width: usize,
    pub toolbar_overflow: bool,
    pub canvas_framed: bool,
    pub source_line_maps: Vec<EditorSourceLineMap>,
    /// Rich-mode visual mapping. Unlike `source_line_maps`, this contains only
    /// stable node identities and grapheme offsets.
    pub rich_line_maps: Vec<EditorRichLineMap>,
    /// Display content prepared for this exact viewport. Keeping it in the
    /// layout lets rendering reuse layout work instead of flattening the
    /// document a second time.
    pub(super) prepared_lines: Vec<DisplayLine>,
    pub(super) prepared_start: usize,
    pub(super) read_only_layout_pending: bool,
}

impl EditorLayout {
    pub fn hit_test(&self, x: u16, y: u16) -> Option<EditorHitTarget> {
        if let Some(pdf) = &self.pdf {
            return pdf.action_at((x, y)).map(EditorHitTarget::Pdf);
        }
        if let Some(settings) = self.settings.as_ref() {
            if let Some(control) = settings
                .controls
                .iter()
                .find(|control| contains(control.area, x, y))
            {
                return Some(EditorHitTarget::SettingsControl(control.control));
            }
            if let Some(field) = settings
                .fields
                .iter()
                .find(|field| contains(field.area, x, y))
            {
                return Some(EditorHitTarget::SettingsField(field.field));
            }
            return Some(EditorHitTarget::SettingsDialog);
        }
        if let Some(item) = self
            .quick_menu_items
            .iter()
            .find(|item| item.enabled && contains(item.area, x, y))
        {
            return Some(EditorHitTarget::QuickMenuAction(item.action));
        }
        if self
            .quick_menu_popup
            .is_some_and(|area| contains(area, x, y))
        {
            return Some(EditorHitTarget::QuickMenuPopup);
        }
        if let Some(item) = self.modes.iter().find(|item| contains(item.area, x, y)) {
            return Some(EditorHitTarget::Mode(item.mode));
        }
        if contains(self.vim_toggle, x, y) {
            return Some(EditorHitTarget::MenuAction(EditorMenuAction::ToggleVim));
        }
        if let Some(item) = self.menus.iter().find(|item| contains(item.area, x, y)) {
            return Some(EditorHitTarget::Menu(item.menu));
        }
        if self
            .menu_scrollbar
            .is_some_and(|area| ScrollbarOrientation::VerticalRight.hit_test(area, (x, y)))
        {
            return Some(EditorHitTarget::MenuScroll);
        }
        if let Some(item) = self
            .menu_items
            .iter()
            .find(|item| item.enabled && contains(item.area, x, y))
        {
            return Some(EditorHitTarget::MenuAction(item.action));
        }
        if self.menu_popup.is_some_and(|area| contains(area, x, y)) {
            return Some(EditorHitTarget::MenuPopup);
        }
        if contains(self.markdown_reading_toggle, x, y) {
            return Some(EditorHitTarget::MenuAction(
                EditorMenuAction::ToggleMarkdownReading,
            ));
        }
        if let Some((control, _)) = self
            .search_items
            .iter()
            .find(|(_, area)| contains(*area, x, y))
        {
            return Some(EditorHitTarget::Search(*control));
        }
        if self.vertical_scrollbar.is_some_and(|scrollbar| {
            ScrollbarOrientation::VerticalRight.hit_test(scrollbar.track, (x, y))
        }) {
            return Some(EditorHitTarget::VerticalScrollbar);
        }
        if self.horizontal_scrollbar.is_some_and(|scrollbar| {
            ScrollbarOrientation::HorizontalBottom.hit_test(scrollbar.track, (x, y))
        }) {
            return Some(EditorHitTarget::HorizontalScrollbar);
        }
        if let Some(item) = self
            .status_items
            .iter()
            .find(|item| item.enabled && contains(item.area, x, y))
        {
            return Some(EditorHitTarget::MenuAction(item.action));
        }
        if let Some(item) = self
            .toolbar_items
            .iter()
            .find(|item| item.enabled && contains(item.area, x, y))
        {
            return Some(EditorHitTarget::Toolbar(item.action));
        }
        if let Some(handle) = self
            .table_edge_handles
            .iter()
            .find(|handle| contains(handle.area, x, y))
        {
            if let Some(table_id) = handle.table_id {
                return Some(EditorHitTarget::RichTableEdge {
                    table_id,
                    edge: handle.edge,
                });
            }
            if let Some(source_range) = handle.source_range {
                return Some(EditorHitTarget::TableEdge {
                    block_index: handle.block_index,
                    edge: handle.edge,
                    source_range,
                });
            }
        }
        if let Some(handle) = self
            .table_resize_handles
            .iter()
            .find(|handle| contains(handle.area, x, y))
        {
            if let Some(table_id) = handle.table_id {
                return Some(EditorHitTarget::RichTableResize {
                    table_id,
                    column_index: handle.column_index,
                    width: handle.width,
                });
            }
            return Some(EditorHitTarget::TableResize {
                block_index: handle.block_index,
                column_index: handle.column_index,
                width: handle.width,
            });
        }
        if !self.read_only_layout_pending && contains(self.canvas, x, y) {
            let line = self
                .visible_start
                .saturating_add(usize::from(y.saturating_sub(self.canvas.y)))
                .min(self.document_line_count.saturating_sub(1));
            let horizontal_scroll = self
                .line_areas
                .iter()
                .find(|line_area| line_area.document_line == line)
                .filter(|line_area| line_area.horizontally_scrollable)
                .map_or(0, |_| self.horizontal_scroll);
            return Some(EditorHitTarget::Canvas(EditorTextPosition::new(
                line,
                usize::from(x.saturating_sub(self.canvas.x)).saturating_add(horizontal_scroll),
            )));
        }
        if contains(self.reload_button, x, y) {
            return Some(EditorHitTarget::Reload);
        }
        contains(self.status_bar, x, y).then_some(EditorHitTarget::StatusBar)
    }

    /// Resolves a canvas cell to the canonical UTF-8 byte offset when source
    /// mapping metadata was supplied. Other hit targets and legacy unmapped
    /// models return `None`.
    pub fn hit_test_source(&self, x: u16, y: u16) -> Option<EditorCanvasHit> {
        let EditorHitTarget::Canvas(visual) = self.hit_test(x, y)? else {
            return None;
        };
        let line = self
            .source_line_maps
            .iter()
            .find(|line| line.document_line == visual.line)?;
        let boundary = nearest_source_boundary(&line.boundaries, visual.column)?;
        Some(EditorCanvasHit {
            visual,
            byte_offset: boundary.byte_offset,
            editable: boundary.editable,
        })
    }

    pub fn visual_position_for_source(&self, byte_offset: usize) -> Option<EditorTextPosition> {
        if let Some(layout) = &self.wrap_layout {
            let (line, column) = layout.position(byte_offset);
            return Some(EditorTextPosition::new(line, column));
        }
        nearest_visual_position(&self.source_line_maps, byte_offset)
    }

    /// Resolves a canvas cell to a Rich document position without consulting
    /// Markdown source text or byte offsets.
    pub fn hit_test_rich(&self, x: u16, y: u16) -> Option<EditorDocumentHit> {
        let EditorHitTarget::Canvas(visual) = self.hit_test(x, y)? else {
            return None;
        };
        let line = self
            .rich_line_maps
            .iter()
            .find(|line| line.document_line == visual.line)?;
        let boundary = nearest_rich_boundary(&line.boundaries, visual.column)?;
        let boundary = if boundary.editable {
            boundary
        } else {
            nearest_editable_rich_boundary(&self.rich_line_maps, visual, boundary.position)
                .unwrap_or(boundary)
        };
        Some(EditorDocumentHit {
            visual,
            position: EditorDocumentPosition::Rich(boundary.position),
            editable: boundary.editable,
        })
    }

    pub fn visual_position_for_rich(&self, position: RichPosition) -> Option<EditorTextPosition> {
        nearest_visual_position_for_rich(&self.rich_line_maps, position)
    }

    /// Mode-aware input mapping. Rich mode never falls back to source byte
    /// offsets; Source mode continues to return UTF-8 byte boundaries.
    pub fn hit_test_document(&self, x: u16, y: u16) -> Option<EditorDocumentHit> {
        match self.mode {
            EditorMode::Rich => self.hit_test_rich(x, y),
            EditorMode::Source => {
                let hit = self.hit_test_source(x, y)?;
                Some(EditorDocumentHit {
                    visual: hit.visual,
                    position: EditorDocumentPosition::Source(hit.byte_offset),
                    editable: hit.editable,
                })
            }
        }
    }

    pub fn visual_position_for_document(
        &self,
        position: EditorDocumentPosition,
    ) -> Option<EditorTextPosition> {
        match (self.mode, position) {
            (EditorMode::Rich, EditorDocumentPosition::Rich(position)) => {
                self.visual_position_for_rich(position)
            }
            (EditorMode::Source, EditorDocumentPosition::Source(byte_offset)) => {
                self.visual_position_for_source(byte_offset)
            }
            _ => None,
        }
    }
}

pub fn editor_vim_terminal_area(area: Rect) -> Rect {
    let inner = area;
    let header_height = u16::from(inner.height > 0);
    Rect::new(
        inner.x,
        inner.y.saturating_add(header_height),
        inner.width,
        inner.height.saturating_sub(header_height),
    )
}

enum RichLines {
    Full(Vec<DisplayLine>),
    ReadOnly(Arc<EditorReadOnlyLayout>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorReadOnlyLayoutKey {
    width: u16,
    height: u16,
    image_cell_size: [u16; 2],
    has_native_graphics: bool,
    text_sizing_protocol: bool,
    heading_cursor: Option<RichPosition>,
}

impl EditorReadOnlyLayoutKey {
    pub fn with_image_protocol(mut self, status: EditorImageProtocolStatus) -> Self {
        self.has_native_graphics = status == EditorImageProtocolStatus::Available;
        self
    }

    pub fn for_area(
        area: Rect,
        search_bar: Option<&EditorSearchBar>,
        image_cell_size: [u16; 2],
        text_sizing_protocol: bool,
        rich_cursor: Option<RichPosition>,
    ) -> Self {
        Self::for_canvas(
            editor_content_layout(area, search_bar).canvas_panel,
            image_cell_size,
            text_sizing_protocol,
            rich_cursor,
        )
    }

    fn for_canvas(
        canvas: Rect,
        image_cell_size: [u16; 2],
        text_sizing_protocol: bool,
        rich_cursor: Option<RichPosition>,
    ) -> Self {
        Self {
            width: canvas.width,
            height: canvas.height,
            image_cell_size,
            has_native_graphics: false,
            text_sizing_protocol,
            heading_cursor: rich_cursor.filter(|_| text_sizing_protocol),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct EditorReadOnlyLayout {
    key: EditorReadOnlyLayoutKey,
    canvas_width: u16,
    canvas_height: u16,
    measured: ReadOnlyRichLayout,
}

impl EditorReadOnlyLayout {
    pub fn prepare(
        key: EditorReadOnlyLayoutKey,
        model: &EditorViewModel,
        cancelled: impl Fn() -> bool,
    ) -> Option<Self> {
        if cancelled() {
            return None;
        }
        let measure = |width: u16, height: u16| {
            ReadOnlyRichLayout::measure_cancellable(
                model,
                usize::from(width.max(1)),
                usize::from(height),
                &cancelled,
            )
        };
        let (base_width, base_height) = (key.width, key.height);
        let reserve_vertical = base_width > 1
            && !rich_document_fits_height(model, usize::from(base_width), usize::from(base_height));
        let mut canvas_width = base_width.saturating_sub(u16::from(reserve_vertical));
        let mut measured = measure(canvas_width, base_height)?;
        let reserve_horizontal = base_height > 1
            && canvas_width > 0
            && measured.content_width > usize::from(canvas_width);
        let canvas_height = base_height.saturating_sub(u16::from(reserve_horizontal));
        if reserve_horizontal
            && !reserve_vertical
            && base_width > 1
            && measured.line_count() > usize::from(canvas_height)
        {
            canvas_width = base_width - 1;
            measured = measure(canvas_width, canvas_height)?;
        }
        Some(Self {
            key,
            canvas_width,
            canvas_height,
            measured,
        })
    }

    pub fn key(&self) -> EditorReadOnlyLayoutKey {
        self.key
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorReadOnlyLayoutState {
    Preparing,
    Ready(Arc<EditorReadOnlyLayout>),
    Unavailable(EditorReadOnlyLayoutKey),
}

struct EditorContentLayout {
    menu_bar: Rect,
    toolbar: Rect,
    canvas_panel: Rect,
    status_bar: Rect,
    search_items: Vec<(EditorSearchControl, Rect)>,
}

fn editor_content_layout(inner: Rect, search_bar: Option<&EditorSearchBar>) -> EditorContentLayout {
    let menu_height = u16::from(inner.height > 0);
    let toolbar_height = if inner.height >= 10 {
        toolbar_layout(Rect::new(0, 0, inner.width, u16::MAX), None)
            .0
            .iter()
            .map(|item| item.area.bottom())
            .max()
            .unwrap_or(0)
            .min(inner.height.saturating_sub(4))
    } else {
        0
    };
    let status_height = u16::from(inner.height >= 3);
    let menu_bar = Rect::new(inner.x, inner.y, inner.width, menu_height);
    let search_items = editor_search_layout(
        Rect::new(
            inner.x,
            inner.y.saturating_add(menu_height + toolbar_height),
            inner.width,
            inner
                .height
                .saturating_sub(menu_height + toolbar_height + status_height),
        ),
        search_bar,
    );
    let search_height = search_items
        .iter()
        .map(|(_, rect)| {
            rect.bottom()
                .saturating_sub(menu_bar.bottom() + toolbar_height)
        })
        .max()
        .unwrap_or(0);
    let toolbar = Rect::new(
        inner.x,
        inner.y.saturating_add(menu_height),
        inner.width,
        toolbar_height,
    );
    let canvas_panel_y = inner
        .y
        .saturating_add(menu_height)
        .saturating_add(search_height)
        .saturating_add(toolbar_height);
    let canvas_panel_height = inner
        .height
        .saturating_sub(menu_height)
        .saturating_sub(search_height)
        .saturating_sub(toolbar_height)
        .saturating_sub(status_height);
    let canvas_panel = Rect::new(inner.x, canvas_panel_y, inner.width, canvas_panel_height);
    let status_bar = Rect::new(
        inner.x,
        inner
            .y
            .saturating_add(inner.height.saturating_sub(status_height)),
        inner.width,
        status_height,
    );
    EditorContentLayout {
        menu_bar,
        toolbar,
        canvas_panel,
        status_bar,
        search_items,
    }
}

pub fn editor_layout(area: Rect, model: &EditorViewModel) -> EditorLayout {
    if model.video.is_some() {
        return super::video::layout(area);
    }
    if let Some(pdf) = &model.pdf {
        return super::pdf::layout(area, pdf);
    }
    if let Some(terminal) = &model.vim_terminal {
        let canvas = editor_vim_terminal_area(area);
        let width = to_u16(terminal_width(&i18n::tr!("ui-editor-vim-enabled"))).min(area.width);
        let menu_height = u16::from(area.height > 0);
        return EditorLayout {
            vim_toggle: Rect::new(
                area.right().saturating_sub(width),
                area.y,
                width,
                menu_height,
            ),
            area,
            menu_bar: Rect::new(area.x, area.y, area.width, menu_height),
            canvas_panel: canvas,
            canvas,
            mode: model.mode,
            visible_capacity: usize::from(canvas.height),
            document_line_count: usize::from(terminal.rows),
            horizontal_content_width: usize::from(terminal.columns),
            ..Default::default()
        };
    }
    let EditorContentLayout {
        menu_bar,
        toolbar,
        canvas_panel,
        status_bar,
        search_items,
    } = editor_content_layout(area, model.search_bar.as_ref());

    let canvas_framed = false;
    let mut base_canvas = if canvas_framed {
        inset(canvas_panel, 1)
    } else {
        canvas_panel
    };
    let gutter_width = if model.mode == EditorMode::Source {
        (source_document_line_count(model).to_string().len() as u16
            + 2
            + if model.script_breakpoints.is_some() {
                2
            } else {
                0
            })
        .min(base_canvas.width.saturating_sub(2))
    } else {
        0
    };
    let mut gutter = Rect::new(
        base_canvas.x,
        base_canvas.y,
        gutter_width,
        base_canvas.height,
    );
    base_canvas.x = base_canvas.x.saturating_add(gutter_width);
    base_canvas.width = base_canvas.width.saturating_sub(gutter_width);
    let mut canvas = base_canvas;
    let requested_horizontal_scroll = model.horizontal_scroll;
    let mut read_only_layout_pending = false;
    let mut picture_window = None;
    let zoomed_picture = model.picture_zoom.filter(|zoom| zoom.is_zoomed());
    let (document_line_count, rich_lines, horizontal_content_width) = match model.mode {
        EditorMode::Source if model.soft_wrap => {
            // A stable scrollbar lane keeps the wrap width independent of the
            // number of display rows and prevents resize feedback loops.
            canvas.width = canvas.width.saturating_sub(u16::from(canvas.width > 1));
            (
                model
                    .wrap_layout
                    .as_ref()
                    .map_or_else(|| source_document_line_count(model), |l| l.row_count()),
                None,
                usize::from(canvas.width),
            )
        }
        EditorMode::Source => {
            let line_count = source_document_line_count(model);
            // Horizontal and vertical scrollbars affect one another: adding a
            // horizontal bar can make the document vertically overflow, while
            // adding a vertical bar can make the widest line overflow. Start
            // with the full canvas and grow reservations monotonically until
            // both decisions stabilize.
            let mut reserve_vertical = false;
            let mut reserve_horizontal = false;
            loop {
                let candidate_width = base_canvas
                    .width
                    .saturating_sub(u16::from(reserve_vertical));
                let candidate_height = base_canvas
                    .height
                    .saturating_sub(u16::from(reserve_horizontal));
                let next_vertical = base_canvas.width > 1
                    && candidate_height > 0
                    && line_count > usize::from(candidate_height);
                let next_horizontal = base_canvas.height > 1
                    && candidate_width > 0
                    && model.horizontal_content_width > usize::from(candidate_width);
                if next_vertical == reserve_vertical && next_horizontal == reserve_horizontal {
                    break;
                }
                reserve_vertical |= next_vertical;
                reserve_horizontal |= next_horizontal;
            }
            canvas.width = canvas.width.saturating_sub(u16::from(reserve_vertical));
            canvas.height = canvas.height.saturating_sub(u16::from(reserve_horizontal));
            (line_count, None, model.horizontal_content_width)
        }
        EditorMode::Rich if let Some(zoom) = zoomed_picture => {
            let size = picture::zoomed_size(model, canvas_panel, zoom);
            let vertical_lane = canvas.width > 1 && size[1] > u32::from(canvas.height);
            let width_without_scrollbar = canvas.width - u16::from(vertical_lane);
            let horizontal_lane = canvas.height > 1 && size[0] > u32::from(width_without_scrollbar);
            canvas.height -= u16::from(horizontal_lane);
            let vertical = canvas.width > 1 && size[1] > u32::from(canvas.height);
            canvas.width -= u16::from(vertical);
            picture_window = Some(zoom.window(canvas, size));
            (size[1] as usize, None, size[0] as usize)
        }
        EditorMode::Rich if model.canvas_read_only() => {
            let key = EditorReadOnlyLayoutKey::for_canvas(
                base_canvas,
                model.image_cell_size,
                model.text_sizing_protocol,
                model
                    .rich_cursor
                    .filter(|_| model.markdown_reading != Some(true)),
            )
            .with_image_protocol(model.image_protocol);
            let measured = match &model.read_only_layout {
                Some(EditorReadOnlyLayoutState::Ready(layout)) if layout.key == key => {
                    Some(Arc::clone(layout))
                }
                None => EditorReadOnlyLayout::prepare(key, model, || false).map(Arc::new),
                Some(EditorReadOnlyLayoutState::Unavailable(failed)) if *failed == key => {
                    EditorReadOnlyLayout::prepare(key, model, || false).map(Arc::new)
                }
                _ => None,
            };
            if let Some(layout) = measured {
                canvas.width = layout.canvas_width;
                canvas.height = layout.canvas_height;
                let (line_count, content_width) =
                    (layout.measured.line_count(), layout.measured.content_width);
                (line_count, Some(RichLines::ReadOnly(layout)), content_width)
            } else {
                read_only_layout_pending = true;
                (0, None, 0)
            }
        }
        EditorMode::Rich => {
            let base_width = usize::from(base_canvas.width.max(1));
            let reserve_vertical = base_canvas.width > 1
                && !rich_document_fits_height(model, base_width, usize::from(base_canvas.height));
            canvas.width = canvas.width.saturating_sub(u16::from(reserve_vertical));
            let layout_rich = |width: u16, height: u16| {
                let width = usize::from(width.max(1));
                let height = usize::from(height);
                let lines = flatten_rich_document(model, width, height);
                let count = lines.len().max(1);
                let content_width = rich_horizontal_content_width(&lines, model.source.as_deref());
                (RichLines::Full(lines), count, content_width)
            };
            let (mut lines, mut count, mut content_width) =
                layout_rich(canvas.width, base_canvas.height);
            let reserve_horizontal = base_canvas.height > 1
                && canvas.width > 0
                && content_width > usize::from(canvas.width);

            // Reserving the bottom row can introduce a vertical bar and narrow wrapping.
            if reserve_horizontal
                && !reserve_vertical
                && base_canvas.width > 1
                && count > usize::from(base_canvas.height.saturating_sub(1))
            {
                canvas.width = base_canvas.width.saturating_sub(1);
                (lines, count, content_width) =
                    layout_rich(canvas.width, base_canvas.height.saturating_sub(1));
            }
            canvas.height = canvas.height.saturating_sub(u16::from(reserve_horizontal));
            (count, Some(lines), content_width)
        }
    };
    let horizontal_scroll = if let Some(window) = picture_window {
        window.offset[0] as usize
    } else if model.soft_wrap {
        0
    } else if model.mode == EditorMode::Rich {
        requested_horizontal_scroll
            .min(horizontal_content_width.saturating_sub(usize::from(canvas.width)))
    } else {
        requested_horizontal_scroll
    };
    let visible_capacity = usize::from(canvas.height);
    let max_start = document_line_count.saturating_sub(visible_capacity);
    let visible_start = picture_window.map_or_else(
        || model.scroll_line.min(max_start),
        |window| window.offset[1] as usize,
    );
    let visible_end = visible_start
        .saturating_add(visible_capacity)
        .min(document_line_count);
    let prepared_lines = match rich_lines {
        Some(RichLines::Full(lines)) => lines
            .into_iter()
            .skip(visible_start)
            .take(visible_end.saturating_sub(visible_start))
            .collect(),
        Some(RichLines::ReadOnly(layout)) => layout
            .measured
            .materialize(model, visible_start..visible_end),
        None if read_only_layout_pending || picture_window.is_some() => Vec::new(),
        None => source_display_lines_for_viewport(model, visible_start, visible_end),
    };
    let line_end = if picture_window.is_some() {
        visible_start
    } else {
        visible_end
    };
    let line_areas = (visible_start..line_end)
        .map(|document_line| EditorLineLayout {
            document_line,
            block_index: prepared_lines
                .get(document_line.saturating_sub(visible_start))
                .and_then(|line| line.block_index),
            horizontally_scrollable: prepared_lines
                .get(document_line.saturating_sub(visible_start))
                .is_some_and(|line| {
                    (model.mode == EditorMode::Source && !model.soft_wrap) || line.no_wrap
                }),
            area: Rect::new(
                canvas.x,
                canvas
                    .y
                    .saturating_add(to_u16(document_line.saturating_sub(visible_start))),
                canvas.width,
                1,
            ),
        })
        .collect::<Vec<_>>();

    let mut block_areas: Vec<EditorBlockArea> = Vec::new();
    for line in &line_areas {
        let Some(block_index) = line.block_index else {
            continue;
        };
        if let Some(existing) = block_areas
            .iter_mut()
            .find(|entry| entry.block_index == block_index)
        {
            let bottom = max(existing.area.bottom(), line.area.bottom());
            existing.area.height = bottom.saturating_sub(existing.area.y);
        } else {
            block_areas.push(EditorBlockArea {
                block_index,
                area: line.area,
            });
        }
    }
    let image_areas = block_areas
        .iter()
        .copied()
        .filter(|entry| {
            matches!(
                model.render_blocks().get(entry.block_index),
                Some(EditorRenderBlock::Image { .. })
            )
        })
        .collect();
    let table_resize_handles = if model.canvas_read_only() {
        Vec::new()
    } else {
        table_resize_handles(canvas, horizontal_scroll, &block_areas, model)
    };
    let table_edge_handles = if model.canvas_read_only() {
        Vec::new()
    } else {
        table_edge_handles(canvas, horizontal_scroll, &block_areas, model)
    };

    let vertical_scrollbar =
        (document_line_count > visible_capacity && base_canvas.width > 1 && canvas.height > 0)
            .then(|| {
                scrollbar_layout(
                    Rect::new(
                        base_canvas.x,
                        base_canvas.y,
                        base_canvas.width,
                        canvas.height,
                    ),
                    document_line_count,
                    visible_start,
                    visible_capacity,
                )
            });
    let horizontal_scrollbar = (horizontal_content_width > usize::from(canvas.width)
        && base_canvas.height > 1
        && canvas.width > 0)
        .then(|| {
            horizontal_scrollbar_layout(
                Rect::new(canvas.x, canvas.bottom(), canvas.width, 1),
                horizontal_content_width,
                horizontal_scroll,
                usize::from(canvas.width),
            )
        });
    let vim_width = if model.vim_available {
        [
            None,
            Some(EditorVimMode::Normal),
            Some(EditorVimMode::Insert),
        ]
        .into_iter()
        .map(|mode| terminal_width(&vim_mode_label(mode)))
        .max()
        .unwrap_or(0)
    } else {
        0
    };
    let vim_toggle = Rect::new(
        menu_bar
            .right()
            .saturating_sub(to_u16(vim_width).min(menu_bar.width)),
        menu_bar.y,
        to_u16(vim_width).min(menu_bar.width),
        menu_bar.height,
    );
    let available_menu_width = vim_toggle.x.saturating_sub(menu_bar.x);
    let markdown_toggle_width = if model.markdown_reading.is_some() {
        let width = to_u16(
            terminal_width(&markdown_reading_label(false))
                .max(terminal_width(&markdown_reading_label(true)))
                .saturating_add(2),
        );
        if width <= available_menu_width {
            width
        } else {
            0
        }
    } else {
        0
    };
    let (menus, modes) = menu_layout(
        Rect {
            width: available_menu_width.saturating_sub(markdown_toggle_width),
            ..menu_bar
        },
        model.script_available,
    );
    let markdown_reading_toggle = Rect::new(
        menus.last().map_or(menu_bar.x, |item| item.area.right()),
        menu_bar.y,
        markdown_toggle_width,
        menu_bar.height,
    );
    let (menu_popup, menu_items) = menu_popup_layout(area, &menus, model);
    let settings = model
        .settings
        .as_ref()
        .and_then(|settings| settings_layout(area, settings));
    let (quick_menu_popup, quick_menu_items) = quick_menu_layout(
        area,
        (!model.canvas_read_only())
            .then_some(model.quick_menu)
            .flatten(),
    );
    let (toolbar_items, toolbar_overflow) = toolbar_layout(toolbar, Some(model));
    let rich_line_maps = if model.mode == EditorMode::Rich {
        prepared_lines
            .iter()
            .enumerate()
            .filter_map(|(relative_line, line)| {
                let horizontal_start = usize::from(line.no_wrap).saturating_mul(horizontal_scroll);
                let boundaries = display_line_rich_boundaries(
                    line,
                    model.source.as_deref(),
                    horizontal_start,
                    usize::from(canvas.width),
                );
                (!boundaries.is_empty()).then_some(EditorRichLineMap {
                    document_line: visible_start.saturating_add(relative_line),
                    boundaries,
                })
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    // Source maps are authoritative in Source mode. Rich mode retains the
    // legacy source-backed fallback only when no logical Rich mapping exists.
    let source_line_maps = if model.mode == EditorMode::Source || rich_line_maps.is_empty() {
        prepared_lines
            .iter()
            .enumerate()
            .filter_map(|(relative_line, line)| {
                let horizontal_start = usize::from(
                    (model.mode == EditorMode::Source && !model.soft_wrap) || line.no_wrap,
                )
                .saturating_mul(horizontal_scroll);
                let boundaries = display_line_source_boundaries(
                    line,
                    model.source.as_deref(),
                    horizontal_start,
                    usize::from(canvas.width),
                );
                (!boundaries.is_empty()).then_some(EditorSourceLineMap {
                    document_line: visible_start.saturating_add(relative_line),
                    boundaries,
                })
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    gutter.height = canvas.height;
    let mut status_x = status_bar.x;
    let status_items = model
        .status_actions
        .iter()
        .filter_map(|(action, label)| {
            if model.markdown_reading == Some(true)
                && matches!(
                    action,
                    EditorMenuAction::Language
                        | EditorMenuAction::LineEnding
                        | EditorMenuAction::Encoding
                        | EditorMenuAction::Indentation
                        | EditorMenuAction::GoToLine
                )
            {
                return None;
            }
            let width = to_u16(terminal_width(label).saturating_add(2));
            if status_x.saturating_add(width) > status_bar.right() {
                return None;
            }
            let item = EditorMenuItemLayout {
                action: *action,
                area: Rect::new(status_x, status_bar.y, width, status_bar.height),
                enabled: match action {
                    EditorMenuAction::ZoomOut => {
                        model.picture_zoom.is_some_and(EditorPreviewZoom::is_zoomed)
                    }
                    EditorMenuAction::ZoomIn => model
                        .picture_zoom
                        .is_some_and(EditorPreviewZoom::can_zoom_in),
                    EditorMenuAction::LineEnding => !model.read_only,
                    EditorMenuAction::Encoding => !model.read_only && !model.configuration,
                    _ => true,
                },
            };
            status_x = status_x.saturating_add(width);
            Some(item)
        })
        .collect();
    let reload_button = if model.reload_available {
        let width = crate::components::Button::new("editor.reload", i18n::tr!("ui-editor-reload"))
            .rendered_label_width()
            .min(usize::from(status_bar.right().saturating_sub(status_x)))
            as u16;
        Rect::new(
            status_bar.right().saturating_sub(width),
            status_bar.y,
            width,
            status_bar.height,
        )
    } else {
        Rect::default()
    };
    EditorLayout {
        pdf: None,
        video: None,
        picture_window,
        vim_toggle,
        markdown_reading_toggle,
        menu_scrollbar: menu_popup
            .filter(|_| {
                model
                    .open_menu
                    .is_some_and(|menu| editor_menu_actions(menu).len() > menu_items.len())
            })
            .map(|popup| {
                Rect::new(
                    popup.right().saturating_sub(2),
                    popup.y.saturating_add(1),
                    1,
                    popup.height.saturating_sub(2),
                )
            }),
        search_items,
        status_items,
        wrap_layout: model.wrap_layout.clone(),
        mode: model.mode,
        area,
        menu_bar,
        toolbar,
        canvas_panel,
        gutter,
        canvas,
        status_bar,
        reload_button,
        menus,
        menu_popup,
        menu_items,
        settings,
        quick_menu_popup,
        quick_menu_items,
        toolbar_items,
        modes,
        line_areas,
        block_areas,
        image_areas,
        table_edge_handles,
        table_resize_handles,
        vertical_scrollbar,
        horizontal_scrollbar,
        visible_start,
        visible_capacity,
        document_line_count,
        horizontal_scroll,
        horizontal_content_width,
        toolbar_overflow,
        canvas_framed,
        source_line_maps,
        rich_line_maps,
        prepared_lines,
        prepared_start: visible_start,
        read_only_layout_pending,
    }
}

pub fn editor_search_layout(
    area: Rect,
    search: Option<&EditorSearchBar>,
) -> Vec<(EditorSearchControl, Rect)> {
    use EditorSearchControl::*;
    let Some(search) = search else {
        return Vec::new();
    };
    if area.is_empty() {
        return Vec::new();
    }
    let mut items = vec![(Query, Rect::new(area.x, area.y, area.width, 1))];
    let mut y = area.y.saturating_add(1);
    if search.replace && y < area.bottom() {
        items.push((Replacement, Rect::new(area.x, y, area.width, 1)));
        y += 1;
    }
    let mut x = area.x;
    let mut placements = Vec::new();
    for control in editor_search_controls(search.replace)
        .into_iter()
        .filter(|c| !matches!(c, Query | Replacement))
    {
        let checkbox = matches!(control, MatchCase | WholeWord | Regex);
        let width =
            to_u16(terminal_width(&editor_search_label(control)) + 2 + usize::from(checkbox) * 4)
                .min(area.width);
        if x.saturating_add(width) > area.right() {
            x = area.x;
            y += 1;
        }
        placements.push((control, Rect::new(x, y, width, 1)));
        x = x.saturating_add(width);
    }
    let capacity = area
        .bottom()
        .saturating_sub(items.last().unwrap().1.bottom());
    let controls_y = items.last().unwrap().1.bottom();
    let first_row = placements
        .iter()
        .find(|(c, _)| Some(*c) == search.focus)
        .map_or(0, |(_, r)| {
            r.y.saturating_sub(items.last().unwrap().1.bottom())
                .saturating_add(1)
                .saturating_sub(capacity)
        });
    for (control, mut rect) in placements {
        if rect.y < controls_y.saturating_add(first_row) {
            continue;
        }
        rect.y = rect.y.saturating_sub(first_row);
        if rect.y < area.bottom() {
            items.push((control, rect));
        }
    }
    items
}

pub(super) fn menu_layout(
    area: Rect,
    script: bool,
) -> (Vec<EditorMenuLayout>, Vec<EditorModeLayout>) {
    if area.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let menu_specs = [
        EditorMenu::File,
        EditorMenu::Edit,
        EditorMenu::View,
        EditorMenu::Script,
        EditorMenu::Help,
    ]
    .into_iter()
    .filter(|menu| script || *menu != EditorMenu::Script)
    .map(|menu| (menu, to_u16(terminal_width(&menu_bar_label(menu)))));
    let mut menus = Vec::new();
    let mut x = area.x;
    for (menu, width) in menu_specs {
        if x.saturating_add(width) > area.right() {
            break;
        }
        menus.push(EditorMenuLayout {
            menu,
            area: Rect::new(x, area.y, width, 1),
        });
        x = x.saturating_add(width);
    }
    (menus, Vec::new())
}

pub(super) fn menu_popup_layout(
    area: Rect,
    menus: &[EditorMenuLayout],
    model: &EditorViewModel,
) -> (Option<Rect>, Vec<EditorMenuItemLayout>) {
    let Some(menu) = model.open_menu else {
        return (None, Vec::new());
    };
    let anchor = model.context_menu_anchor.or_else(|| {
        menus
            .iter()
            .find(|item| item.menu == menu)
            .map(|item| (item.area.x, item.area.bottom()))
    });
    let Some((anchor_x, anchor_y)) = anchor else {
        return (None, Vec::new());
    };
    let actions = editor_menu_actions(menu);
    let desired_width = actions
        .iter()
        .map(|action| terminal_width(&menu_action_label(*action)))
        .max()
        .unwrap_or_default()
        .saturating_add(4);
    let width = to_u16(desired_width).min(area.width);
    let y = if model.context_menu_anchor.is_some() {
        anchor_y
            .min(
                area.bottom()
                    .saturating_sub(to_u16(actions.len().saturating_add(2)).min(area.height)),
            )
            .max(area.y)
    } else {
        anchor_y
    };
    let available_height = area.bottom().saturating_sub(y);
    let height = to_u16(actions.len().saturating_add(2)).min(available_height);
    if width < 3 || height < 3 {
        return (None, Vec::new());
    }
    let x = anchor_x.min(area.right().saturating_sub(width)).max(area.x);
    let popup = Rect::new(x, y, width, height);
    let visible_items = usize::from(height.saturating_sub(2)).min(actions.len());
    let first = model
        .selected_menu_action
        .saturating_add(1)
        .saturating_sub(visible_items);
    let items = actions
        .into_iter()
        .skip(first)
        .take(visible_items)
        .enumerate()
        .map(|(index, action)| EditorMenuItemLayout {
            action,
            area: Rect::new(
                popup.x.saturating_add(1),
                popup.y.saturating_add(1).saturating_add(to_u16(index)),
                popup
                    .width
                    .saturating_sub(2 + u16::from(editor_menu_actions(menu).len() > visible_items)),
                1,
            ),
            enabled: match action {
                EditorMenuAction::Toolbar(action) => model.toolbar_action_enabled(action),
                EditorMenuAction::Mode(_) => true,
                EditorMenuAction::ScriptSettings => model.script_settings_available,
                EditorMenuAction::ToggleWrap => {
                    model.mode == EditorMode::Source && model.markdown_reading != Some(true)
                }
                EditorMenuAction::GoToLine => model.markdown_reading != Some(true),
                EditorMenuAction::Replace => !model.canvas_read_only(),
                EditorMenuAction::FormatJson => {
                    !model.canvas_read_only() && model.mode == EditorMode::Source
                }
                EditorMenuAction::Config(action) => {
                    matches!(action, EditorConfigAction::Menu | EditorConfigAction::Open)
                        || model.configuration
                }
                EditorMenuAction::Cut => model.toolbar.can_cut && !model.canvas_read_only(),
                EditorMenuAction::Copy => model.toolbar.can_copy,
                EditorMenuAction::Paste => model.toolbar.can_paste && !model.canvas_read_only(),
                EditorMenuAction::SaveAs => !model.read_only,
                EditorMenuAction::LineEnding | EditorMenuAction::Encoding => {
                    !model.canvas_read_only()
                }
                _ => true,
            },
        })
        .collect();
    (Some(popup), items)
}

pub(super) fn settings_layout(
    area: Rect,
    settings: &EditorSettingsViewModel,
) -> Option<EditorSettingsLayout> {
    let form = settings.dialog();
    let layout = form.layout(area);
    let mut fields = layout
        .fields
        .iter()
        .map(|(index, area)| EditorSettingsFieldLayout {
            field: EditorSettingsField::ALL[*index],
            area: *area,
        })
        .collect::<Vec<_>>();
    let mut controls = Vec::new();
    if let Some((_, area)) = layout.fields.iter().find(|(index, _)| *index == 0) {
        controls.push(EditorSettingsControlLayout {
            control: EditorSettingsControl::ToggleEnabled,
            area: *area,
        });
    }
    for (index, _) in layout.fields.iter().filter(|(index, _)| *index > 0) {
        for (control, area) in [
            EditorSettingsControl::Decrease(EditorSettingsField::ALL[*index]),
            EditorSettingsControl::Increase(EditorSettingsField::ALL[*index]),
        ]
        .into_iter()
        .zip(crate::management_number_buttons(
            &layout,
            *index,
            &form.fields[*index],
        )) {
            controls.push(EditorSettingsControlLayout { control, area });
        }
    }
    for (index, area) in &layout.form_buttons {
        fields.push(EditorSettingsFieldLayout {
            field: EditorSettingsField::ALL[5 + index],
            area: *area,
        });
        controls.push(EditorSettingsControlLayout {
            control: [
                EditorSettingsControl::RestoreDefaults,
                EditorSettingsControl::Save,
                EditorSettingsControl::Cancel,
            ][*index],
            area: *area,
        });
    }
    Some(EditorSettingsLayout {
        main: area,
        dialog: layout.form,
        fields,
        controls,
    })
}

pub(super) fn quick_menu_layout(
    area: Rect,
    menu: Option<EditorQuickMenuViewModel>,
) -> (Option<Rect>, Vec<EditorQuickMenuItemLayout>) {
    let Some(menu) = menu else {
        return (None, Vec::new());
    };
    if area.is_empty() || !contains(area, menu.anchor.0, menu.anchor.1) {
        return (None, Vec::new());
    }

    let actions = [
        EditorQuickAction::Bold,
        EditorQuickAction::Italic,
        EditorQuickAction::Paragraph,
        EditorQuickAction::Heading(1),
        EditorQuickAction::Heading(2),
        EditorQuickAction::Heading(3),
    ];
    let item_widths =
        actions.map(|action| to_u16(terminal_width(&quick_action_label(action)).saturating_add(2)));
    let available_inner_width = area.width.saturating_sub(2);
    let minimum_inner_width = item_widths.iter().copied().max().unwrap_or_default();
    if available_inner_width < minimum_inner_width {
        return (None, Vec::new());
    }
    let desired_inner_width = item_widths.iter().copied().fold(0u16, u16::saturating_add);
    let inner_width = desired_inner_width.min(available_inner_width);

    let mut placements = Vec::with_capacity(actions.len());
    let mut row = 0u16;
    let mut column = 0u16;
    for (action, width) in actions.into_iter().zip(item_widths) {
        if column > 0 && column.saturating_add(width) > inner_width {
            row = row.saturating_add(1);
            column = 0;
        }
        placements.push((action, column, row, width));
        column = column.saturating_add(width);
    }

    let width = inner_width.saturating_add(2);
    let height = row.saturating_add(3);
    if width > area.width || height > area.height {
        return (None, Vec::new());
    }
    let below_y = menu.anchor.1.saturating_add(1);
    let y = if below_y <= area.bottom().saturating_sub(height) {
        below_y
    } else if menu.anchor.1 >= area.y.saturating_add(height) {
        menu.anchor.1.saturating_sub(height)
    } else {
        return (None, Vec::new());
    };
    let x = menu
        .anchor
        .0
        .max(area.x)
        .min(area.right().saturating_sub(width));
    let popup = Rect::new(x, y, width, height);
    let items = placements
        .into_iter()
        .map(|(action, column, row, width)| EditorQuickMenuItemLayout {
            action,
            area: Rect::new(
                popup.x.saturating_add(1).saturating_add(column),
                popup.y.saturating_add(1).saturating_add(row),
                width,
                1,
            ),
            enabled: match action {
                EditorQuickAction::Bold | EditorQuickAction::Italic => true,
                EditorQuickAction::Paragraph | EditorQuickAction::Heading(_) => {
                    menu.block_actions_enabled
                }
            },
        })
        .collect();
    (Some(popup), items)
}

pub fn editor_menu_actions(menu: EditorMenu) -> Vec<EditorMenuAction> {
    use EditorMenuAction::Toolbar;
    use EditorToolbarAction as ToolbarAction;
    match menu {
        EditorMenu::File => vec![
            Toolbar(ToolbarAction::New),
            Toolbar(ToolbarAction::Open),
            Toolbar(ToolbarAction::Save),
            EditorMenuAction::SaveAs,
            EditorMenuAction::Preferences,
            EditorMenuAction::Close,
            EditorMenuAction::Exit,
            #[cfg(target_os = "linux")]
            EditorMenuAction::Config(EditorConfigAction::Menu),
        ],
        EditorMenu::Edit => vec![
            Toolbar(ToolbarAction::Undo),
            Toolbar(ToolbarAction::Redo),
            EditorMenuAction::Cut,
            EditorMenuAction::Copy,
            EditorMenuAction::Paste,
            Toolbar(ToolbarAction::Find),
            EditorMenuAction::Replace,
            EditorMenuAction::SelectAll,
        ],
        EditorMenu::Insert => vec![
            Toolbar(ToolbarAction::Link),
            Toolbar(ToolbarAction::Image),
            Toolbar(ToolbarAction::Table),
        ],
        EditorMenu::Format => vec![
            EditorMenuAction::FormatJson,
            Toolbar(ToolbarAction::ParagraphStyle),
            Toolbar(ToolbarAction::Bold),
            Toolbar(ToolbarAction::Italic),
            Toolbar(ToolbarAction::Strikethrough),
            Toolbar(ToolbarAction::InlineCode),
            Toolbar(ToolbarAction::BulletList),
            Toolbar(ToolbarAction::OrderedList),
            Toolbar(ToolbarAction::Quote),
        ],
        EditorMenu::View => vec![
            EditorMenuAction::FocusStatus,
            EditorMenuAction::GoToFile,
            EditorMenuAction::GoToLine,
            EditorMenuAction::ToggleWrap,
        ],
        EditorMenu::Script => vec![
            EditorMenuAction::ScriptWorkspace,
            EditorMenuAction::ScriptSettings,
        ],
        EditorMenu::Settings => Vec::new(),
        EditorMenu::Help => vec![EditorMenuAction::VimHelp, EditorMenuAction::About],
    }
}

pub(super) fn quick_action_label(action: EditorQuickAction) -> String {
    match action {
        EditorQuickAction::Bold => "B".to_owned(),
        EditorQuickAction::Italic => "I".to_owned(),
        EditorQuickAction::Paragraph => i18n::tr!("ui-editor-normal"),
        EditorQuickAction::Heading(1) => "H1".to_owned(),
        EditorQuickAction::Heading(2) => "H2".to_owned(),
        EditorQuickAction::Heading(3) => "H3".to_owned(),
        EditorQuickAction::Heading(_) => "H".to_owned(),
    }
}

pub(super) fn toolbar_layout(
    area: Rect,
    model: Option<&EditorViewModel>,
) -> (Vec<EditorToolbarItemLayout>, bool) {
    if area.is_empty() {
        return (Vec::new(), false);
    }
    let mut items = Vec::new();
    let mut x = area.x;
    let mut y = area.y;
    let mut overflow = false;
    for (action, _, width) in toolbar_specs() {
        let width = width.min(area.width);
        if x > area.x && x.saturating_add(width) > area.right() {
            x = area.x;
            y = y.saturating_add(1);
        }
        if y >= area.bottom() {
            overflow = true;
            break;
        }
        items.push(EditorToolbarItemLayout {
            action,
            area: Rect::new(x, y, width, 1),
            enabled: model.is_none_or(|model| model.toolbar_action_enabled(action)),
        });
        x = x.saturating_add(width);
    }
    (items, overflow)
}

pub(super) fn toolbar_specs() -> Vec<(EditorToolbarAction, String, u16)> {
    vec![
        toolbar_spec(EditorToolbarAction::New),
        toolbar_spec(EditorToolbarAction::Open),
        toolbar_spec(EditorToolbarAction::Save),
        toolbar_spec(EditorToolbarAction::Undo),
        toolbar_spec(EditorToolbarAction::Redo),
        toolbar_spec(EditorToolbarAction::Find),
    ]
}

pub(super) fn toolbar_spec(action: EditorToolbarAction) -> (EditorToolbarAction, String, u16) {
    let label = toolbar_label(action);
    let width = to_u16(terminal_width(&label));
    (action, label, width)
}

pub(super) fn toolbar_label(action: EditorToolbarAction) -> String {
    let label = match action {
        EditorToolbarAction::New => i18n::tr!("ui-editor-new-padded"),
        EditorToolbarAction::Open => i18n::tr!("ui-editor-open-padded"),
        EditorToolbarAction::Save => i18n::tr!("ui-editor-save-padded"),
        EditorToolbarAction::Undo => i18n::tr!("ui-editor-undo-padded"),
        EditorToolbarAction::Redo => i18n::tr!("ui-editor-redo-padded"),
        EditorToolbarAction::ParagraphStyle => i18n::tr!("ui-editor-normal-padded"),
        EditorToolbarAction::Bold => " B ".to_owned(),
        EditorToolbarAction::Italic => " I ".to_owned(),
        EditorToolbarAction::Strikethrough => " S ".to_owned(),
        EditorToolbarAction::InlineCode => i18n::tr!("ui-editor-code-padded"),
        EditorToolbarAction::BulletList => i18n::tr!("ui-editor-bullets-padded"),
        EditorToolbarAction::OrderedList => i18n::tr!("ui-editor-numbered-padded"),
        EditorToolbarAction::Quote => i18n::tr!("ui-editor-quote-padded"),
        EditorToolbarAction::Link => i18n::tr!("ui-editor-link-padded"),
        EditorToolbarAction::Image => i18n::tr!("ui-editor-image-padded"),
        EditorToolbarAction::Table => i18n::tr!("ui-editor-table-padded"),
        EditorToolbarAction::Find => i18n::tr!("ui-editor-find-padded"),
        EditorToolbarAction::More => i18n::tr!("ui-editor-more-padded"),
    };
    match toolbar_shortcut(action) {
        Some(shortcut) => format!(" {shortcut} {} ", label.trim()),
        None => label,
    }
}

fn toolbar_shortcut(action: EditorToolbarAction) -> Option<&'static str> {
    match action {
        EditorToolbarAction::New => Some(if cfg!(target_os = "macos") {
            "Cmd+N"
        } else {
            "Ctrl+N"
        }),
        EditorToolbarAction::Open => Some(if cfg!(target_os = "macos") {
            "Cmd+O"
        } else {
            "Ctrl+O"
        }),
        EditorToolbarAction::Save => Some(if cfg!(target_os = "macos") {
            "Cmd+S"
        } else {
            "Ctrl+S"
        }),
        EditorToolbarAction::Undo => Some(if cfg!(target_os = "macos") {
            "Cmd+Z"
        } else {
            "Ctrl+Z"
        }),
        EditorToolbarAction::Redo => Some(if cfg!(target_os = "macos") {
            "Cmd+Y"
        } else {
            "Ctrl+Y"
        }),
        EditorToolbarAction::Find => Some(if cfg!(target_os = "macos") {
            "Cmd+F"
        } else {
            "Ctrl+F"
        }),
        _ => None,
    }
}

pub(super) fn menu_label(menu: EditorMenu) -> String {
    match menu {
        EditorMenu::File => i18n::tr!("ui-editor-file"),
        EditorMenu::Edit => i18n::tr!("ui-editor-edit"),
        EditorMenu::Insert => i18n::tr!("ui-editor-insert"),
        EditorMenu::Format => i18n::tr!("ui-editor-format"),
        EditorMenu::View => i18n::tr!("ui-editor-view"),
        EditorMenu::Script => i18n::tr!("script-menu"),
        EditorMenu::Settings => i18n::tr!("ui-editor-settings"),
        EditorMenu::Help => i18n::tr!("ui-editor-help"),
    }
}

pub(super) fn menu_bar_label(menu: EditorMenu) -> String {
    let key = match menu {
        EditorMenu::File => "F",
        EditorMenu::Edit => "E",
        EditorMenu::View => "V",
        EditorMenu::Script => "S",
        EditorMenu::Help => "H",
        _ => "",
    };
    format!(" {}({key}) ", menu_label(menu))
}

pub(super) fn markdown_reading_label(reading: bool) -> String {
    i18n::tr!(if reading {
        "ui-editor-markdown-edit-source"
    } else {
        "ui-editor-markdown-read"
    })
}

pub(super) fn menu_action_label(action: EditorMenuAction) -> String {
    let label = match action {
        EditorMenuAction::ScriptWorkspace => i18n::tr!("script-workspace"),
        EditorMenuAction::ScriptSettings => i18n::tr!("script-settings"),
        EditorMenuAction::ToggleVim => i18n::tr!("ui-editor-vim-toggle"),
        EditorMenuAction::ToggleMarkdownReading => markdown_reading_label(false),
        EditorMenuAction::VimHelp => i18n::tr!("ui-editor-vim-help"),
        EditorMenuAction::SaveAs => i18n::tr!("ui-editor-save-as"),
        EditorMenuAction::Close => i18n::tr!("ui-editor-close"),
        EditorMenuAction::Exit => i18n::tr!("ui-editor-exit"),
        EditorMenuAction::Cut => i18n::tr!("ui-editor-cut"),
        EditorMenuAction::Copy => i18n::tr!("ui-editor-copy"),
        EditorMenuAction::Paste => i18n::tr!("ui-editor-paste"),
        EditorMenuAction::SelectAll => i18n::tr!("ui-editor-select-all"),
        EditorMenuAction::GoToLine => i18n::tr!("ui-editor-go-to-line"),
        EditorMenuAction::GoToFile => i18n::tr!("ui-editor-go-to-file"),
        EditorMenuAction::FocusStatus => i18n::tr!("ui-editor-focus-status"),
        EditorMenuAction::Preferences => i18n::tr!("ui-editor-settings"),
        EditorMenuAction::About => i18n::tr!("ui-editor-about"),
        EditorMenuAction::Language => i18n::tr!("ui-editor-language"),
        EditorMenuAction::LineEnding => i18n::tr!("ui-editor-line-ending"),
        EditorMenuAction::Encoding => i18n::tr!("ui-editor-encoding"),
        EditorMenuAction::Indentation => i18n::tr!("ui-editor-indentation"),
        EditorMenuAction::ZoomOut => i18n::tr!("ui-editor-preview-zoom-out"),
        EditorMenuAction::ZoomIn => i18n::tr!("ui-editor-preview-zoom-in"),
        EditorMenuAction::Replace => i18n::tr!("ui-editor-replace"),
        EditorMenuAction::ToggleWrap => i18n::tr!("ui-editor-wrap"),
        EditorMenuAction::FormatJson => i18n::tr!("ui-editor-format-json"),
        EditorMenuAction::Config(action) => i18n::tr!(format!(
            "config-editor-{}",
            match action {
                EditorConfigAction::Menu => "menu",
                EditorConfigAction::Open => "open",
                EditorConfigAction::Preview => "preview",
                EditorConfigAction::Check => "check",
                EditorConfigAction::Properties => "properties",
                EditorConfigAction::History => "history",
                EditorConfigAction::Reload => "reload",
                EditorConfigAction::Logs => "logs",
            }
        )),
        EditorMenuAction::Toolbar(EditorToolbarAction::New) => i18n::tr!("ui-editor-new"),
        EditorMenuAction::Toolbar(EditorToolbarAction::Open) => i18n::tr!("ui-editor-open"),
        EditorMenuAction::Toolbar(EditorToolbarAction::Save) => i18n::tr!("ui-editor-save"),
        EditorMenuAction::Toolbar(EditorToolbarAction::Undo) => i18n::tr!("ui-editor-undo"),
        EditorMenuAction::Toolbar(EditorToolbarAction::Redo) => i18n::tr!("ui-editor-redo"),
        EditorMenuAction::Toolbar(EditorToolbarAction::ParagraphStyle) => {
            i18n::tr!("ui-editor-normal-text")
        }
        EditorMenuAction::Toolbar(EditorToolbarAction::Bold) => i18n::tr!("ui-editor-bold"),
        EditorMenuAction::Toolbar(EditorToolbarAction::Italic) => i18n::tr!("ui-editor-italic"),
        EditorMenuAction::Toolbar(EditorToolbarAction::Strikethrough) => {
            i18n::tr!("ui-editor-strikethrough")
        }
        EditorMenuAction::Toolbar(EditorToolbarAction::InlineCode) => {
            i18n::tr!("ui-editor-inline-code")
        }
        EditorMenuAction::Toolbar(EditorToolbarAction::BulletList) => {
            i18n::tr!("ui-editor-bulleted-list")
        }
        EditorMenuAction::Toolbar(EditorToolbarAction::OrderedList) => {
            i18n::tr!("ui-editor-numbered-list")
        }
        EditorMenuAction::Toolbar(EditorToolbarAction::Quote) => i18n::tr!("ui-editor-quote"),
        EditorMenuAction::Toolbar(EditorToolbarAction::Link) => i18n::tr!("ui-editor-link"),
        EditorMenuAction::Toolbar(EditorToolbarAction::Image) => i18n::tr!("ui-editor-image"),
        EditorMenuAction::Toolbar(EditorToolbarAction::Table) => i18n::tr!("ui-editor-table"),
        EditorMenuAction::Toolbar(EditorToolbarAction::Find) => i18n::tr!("ui-editor-find"),
        EditorMenuAction::Toolbar(EditorToolbarAction::More) => i18n::tr!("ui-editor-more"),
        EditorMenuAction::Mode(EditorMode::Rich) => i18n::tr!("ui-editor-rich-view"),
        EditorMenuAction::Mode(EditorMode::Source) => i18n::tr!("ui-editor-source-view"),
    };
    let shortcut = match action {
        EditorMenuAction::SaveAs => Some("Ctrl+Shift+S"),
        EditorMenuAction::Close => Some("Ctrl+W"),
        EditorMenuAction::Exit => Some("Ctrl+Q"),
        EditorMenuAction::Cut => Some("Ctrl+X"),
        EditorMenuAction::Copy => Some("Ctrl+C"),
        EditorMenuAction::Paste => Some("Ctrl+V"),
        EditorMenuAction::SelectAll => Some("Ctrl+A"),
        EditorMenuAction::GoToLine => Some("Ctrl+G"),
        EditorMenuAction::GoToFile => Some("Ctrl+P"),
        EditorMenuAction::Replace => Some("Ctrl+R"),
        EditorMenuAction::ToggleWrap => Some("Alt+Z"),
        EditorMenuAction::FormatJson => Some("Ctrl+Shift+J"),
        EditorMenuAction::Toolbar(action) => toolbar_shortcut(action),
        EditorMenuAction::Config(EditorConfigAction::Menu) if cfg!(target_os = "linux") => {
            Some("Ctrl+F10")
        }
        _ => None,
    };
    shortcut.map_or_else(|| label.clone(), |shortcut| format!("{shortcut} {label}"))
}

pub(super) fn mode_label(mode: EditorMode) -> String {
    match mode {
        EditorMode::Rich => i18n::tr!("ui-editor-rich"),
        EditorMode::Source => i18n::tr!("ui-editor-source"),
    }
}

pub(super) fn vim_mode_label(mode: Option<EditorVimMode>) -> String {
    i18n::tr!(match mode {
        None => "ui-editor-vim-off",
        Some(_) => "ui-editor-vim-enabled",
    })
}

pub(super) fn scrollbar_layout(
    base_canvas: Rect,
    total: usize,
    start: usize,
    capacity: usize,
) -> EditorScrollbarLayout {
    let track = Rect::new(
        base_canvas.right().saturating_sub(1),
        base_canvas.y,
        1,
        base_canvas.height,
    );
    let (offset, thumb_height) = Scrollbar::new(total, capacity, start).thumb_range(track);
    EditorScrollbarLayout {
        track,
        thumb: Rect::new(track.x, track.y.saturating_add(offset), 1, thumb_height),
    }
}

pub(super) fn horizontal_scrollbar_layout(
    track: Rect,
    content_total: usize,
    start: usize,
    capacity: usize,
) -> EditorScrollbarLayout {
    // A viewport-only Source window has already been clipped at `start` by
    // the caller. Keep that raw offset authoritative even if content metadata
    // is temporarily stale, while still keeping the thumb within its track.
    let total = content_total.max(start.saturating_add(capacity));
    let (offset, thumb_width) = Scrollbar::new(total, capacity, start)
        .orientation(ScrollbarOrientation::HorizontalBottom)
        .thumb_range(track);
    EditorScrollbarLayout {
        track,
        thumb: Rect::new(track.x.saturating_add(offset), track.y, thumb_width, 1),
    }
}

pub(super) fn inset(area: Rect, amount: u16) -> Rect {
    Rect::new(
        area.x.saturating_add(amount),
        area.y.saturating_add(amount),
        area.width.saturating_sub(amount.saturating_mul(2)),
        area.height.saturating_sub(amount.saturating_mul(2)),
    )
}

pub(super) fn contains(area: Rect, x: u16, y: u16) -> bool {
    area.width > 0
        && area.height > 0
        && x >= area.x
        && x < area.right()
        && y >= area.y
        && y < area.bottom()
}

pub(super) fn to_u16(value: usize) -> u16 {
    min(value, usize::from(u16::MAX)) as u16
}
