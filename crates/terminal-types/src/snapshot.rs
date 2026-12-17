//! Child terminal cells and visible regions in viewport coordinates.
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandStatus {
    Pending,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CommandLineColor {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CommandLineCellStyle {
    pub foreground: CommandLineColor,
    pub background: CommandLineColor,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CommandLineCursorStyle {
    #[default]
    Default,
    BlinkingBlock,
    SteadyBlock,
    BlinkingUnderline,
    SteadyUnderline,
    BlinkingBar,
    SteadyBar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLineCell {
    /// One visible terminal cell. Empty values render as a space.
    pub symbol: String,
    pub style: CommandLineCellStyle,
    pub cursor: bool,
    pub command_status: Option<CommandStatus>,
}

impl Default for CommandLineCell {
    fn default() -> Self {
        Self {
            symbol: " ".to_string(),
            style: CommandLineCellStyle::default(),
            cursor: false,
            command_status: None,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct TerminalImageFragment<Region> {
    pub image_id: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
    /// Source rectangle in image pixels: x, y, width, height.
    pub source: [u32; 4],
    /// Transparent left, top, right and bottom margins in child-terminal pixels.
    pub padding: [u16; 4],
    /// Pixel dimensions of one child-terminal cell.
    pub cell_size: [u16; 2],
    /// Destination in terminal content cells, before the host offset is applied.
    pub area: Region,
    pub z_index: i32,
}

impl<Region: std::fmt::Debug> std::fmt::Debug for TerminalImageFragment<Region> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TerminalImageFragment")
            .field("image_id", &self.image_id)
            .field("size", &(self.width, self.height))
            .field("rgba_bytes", &self.rgba.len())
            .field("source", &self.source)
            .field("padding", &self.padding)
            .field("cell_size", &self.cell_size)
            .field("area", &self.area)
            .field("z_index", &self.z_index)
            .finish()
    }
}

/// Optional child-reported control metadata in zero-based, live PTY coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalControl<Region> {
    pub id: String,
    pub role: String,
    pub name: String,
    pub rect: Region,
    pub enabled: bool,
    pub actionable: bool,
    pub sensitive: bool,
    pub focused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLineTerminalSnapshot<Region> {
    pub columns: u16,
    pub rows: u16,
    pub cursor_style: CommandLineCursorStyle,
    /// Number of retained rows above the live terminal screen.
    pub scrollback_rows: usize,
    /// Current distance from the live screen. Zero means the newest output is
    /// visible; larger values move toward the oldest retained row.
    pub scrollback_offset: usize,
    /// Row-major cells. Missing cells intentionally render as blanks, making a
    /// partially read parser snapshot safe to display.
    pub cells: Vec<CommandLineCell>,
    pub images: Vec<TerminalImageFragment<Region>>,
    pub controls: Arc<[TerminalControl<Region>]>,
    pub mouse_reporting: bool,
    /// Sensitive areas in the visible viewport, for automation text capture only.
    pub sensitive_regions: Arc<[Region]>,
}

impl<Region> CommandLineTerminalSnapshot<Region> {
    pub fn blank(columns: u16, rows: u16) -> Self {
        Self {
            columns,
            rows,
            cursor_style: CommandLineCursorStyle::Default,
            scrollback_rows: 0,
            scrollback_offset: 0,
            cells: vec![CommandLineCell::default(); usize::from(columns) * usize::from(rows)],
            images: Vec::new(),
            controls: Arc::default(),
            mouse_reporting: false,
            sensitive_regions: Arc::default(),
        }
    }

    pub fn cell(&self, column: u16, row: u16) -> Option<&CommandLineCell> {
        if column >= self.columns || row >= self.rows {
            return None;
        }
        self.cells
            .get(usize::from(row) * usize::from(self.columns) + usize::from(column))
    }

    pub fn set_cell(&mut self, column: u16, row: u16, cell: CommandLineCell) {
        if column >= self.columns || row >= self.rows {
            return;
        }
        let index = usize::from(row) * usize::from(self.columns) + usize::from(column);
        if let Some(slot) = self.cells.get_mut(index) {
            *slot = cell;
        }
    }
}
