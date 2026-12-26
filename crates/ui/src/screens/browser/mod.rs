//! Shared page geometry for terminal rendering, automation and pointer input.
use crate::components::TextInput;
use browser_runtime::{Dialog, DownloadState, Frame, Kind, Page, Tab, Upload};
use ratatui::layout::{Rect, Size};
use std::{path::PathBuf, sync::Arc};
use tundra_sdk::install::{Progress, Recovery, Release};
pub use tundra_sdk::web::Transfer;
use tundra_sdk::web::{Label, Labels, Library as BrowserData};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

mod layout;
mod page;
mod reading;
mod render;
pub use layout::{BrowserLayout, layout, tab_capacity};
pub use render::{
    render_browser, render_browser_images, render_browser_images_with_layout,
    render_browser_with_layout,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    #[default]
    Engine,
    Web,
    Menu,
    Bookmarks,
    History,
    Downloads,
    Find,
    Bookmark(Option<usize>),
    Select(u64),
    Dialog,
    Upload,
    Save(usize),
    ConfirmHistory,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    #[default]
    Address,
    Back,
    Forward,
    Refresh,
    Go,
    Star,
    Downloads,
    More,
    Settings,
    New,
    CloseTab(u64),
    Tab(u64),
    Shortcut(usize),
    Mode,
    ZoomOut,
    ZoomIn,
    Find,
    Reading,
    Copy,
    CopyAddress,
    SystemBrowser,
    Bookmarks,
    History,
    Field,
    Url,
    Apply,
    Cancel,
    Close,
    Edit,
    Remove,
    ClearHistory,
    Install,
    CancelDownload,
    Open,
    Folder,
    Row(usize),
    Canvas,
    Scroll,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowserLine {
    pub index: usize,
    wrapped: bool,
    pub text: String,
    picture: Option<(Size, u16)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EngineView {
    pub directory: PathBuf,
    pub installed: Option<String>,
    pub damaged: bool,
    pub recovery: Recovery,
    pub available: Option<Release>,
    pub progress: Option<Progress>,
    pub busy: bool,
    pub running: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserView {
    pub page_only: bool,
    pub labels: Labels,
    pub engine: EngineView,
    pub offer_install: bool,
    pub data: Arc<BrowserData>,
    pub image_support: bool,
    pub graphical_icons: bool,
    pub graphics_override: Option<bool>,
    pub reading: bool,
    pub cell: [u16; 2],
    pub page: Arc<Page>,
    pub frame: Option<Frame>,
    pub tabs: Vec<Tab>,
    pub first_tab: usize,
    pub lines: Arc<Vec<BrowserLine>>,
    pub wrap_width: u16,
    pub transfers: Vec<Transfer>,
    pub dialog: Option<Dialog>,
    pub upload: Option<Upload>,
    pub panel: Panel,
    pub focus: Control,
    pub hover: Option<Control>,
    pub pressed: Option<Control>,
    pub address: TextInput,
    pub field: TextInput,
    pub url: TextInput,
    pub zoom: u16,
    pub scroll: usize,
    pub list_scroll: usize,
    pub selected: usize,
    pub selection: Option<((usize, u16), (usize, u16))>,
    pub editing: Option<u64>,
}

pub fn input(id: &str, name: String) -> TextInput {
    TextInput::new(id.to_owned())
        .with_capture_name(name.clone())
        .with_placeholder(name)
        .with_horizontal_scroll(true)
        .with_placeholder_when_focused(true)
}

impl Default for BrowserView {
    fn default() -> Self {
        Self {
            page_only: false,
            labels: Labels::default(),
            engine: EngineView::default(),
            offer_install: false,
            data: Arc::default(),
            image_support: false,
            graphical_icons: false,
            graphics_override: None,
            reading: false,
            cell: [8, 16],
            page: Arc::default(),
            frame: None,
            tabs: vec![],
            first_tab: 0,
            lines: Arc::default(),
            wrap_width: 0,
            transfers: vec![],
            dialog: None,
            upload: None,
            panel: Panel::Engine,
            focus: Control::Settings,
            hover: None,
            pressed: None,
            address: input("web.address", i18n::tr!("web-address"))
                .with_placeholder_when_focused(false),
            field: input("web.field", String::new()),
            url: input("web.url", i18n::tr!("web-url")),
            zoom: 100,
            scroll: 0,
            list_scroll: 0,
            selected: 0,
            selection: None,
            editing: None,
        }
    }
}

impl BrowserView {
    pub fn label(&self, key: Label) -> String {
        self.labels
            .get(&key)
            .map(|text| text.render_current())
            .unwrap_or_default()
    }

    pub fn panel_to(&mut self, panel: Panel, focus: Control) {
        self.panel = panel;
        self.focus = focus;
        self.pressed = None;
        self.hover = None;
        self.selected = 0;
        self.list_scroll = 0;
    }
    pub fn view_mode(&self) -> browser_runtime::ViewMode {
        use browser_runtime::ViewMode;
        if self.new_tab() {
            ViewMode::Text
        } else if self.reading {
            ViewMode::Reading {
                images: self.image_support,
            }
        } else if self.prefers_graphics() {
            ViewMode::Graphics
        } else {
            ViewMode::Text
        }
    }

    pub fn prefers_graphics(&self) -> bool {
        self.image_support
            && (self.page_only || self.graphics_override.unwrap_or(self.graphical_icons))
    }
    pub fn graphics(&self) -> bool {
        !self.reading && self.prefers_graphics()
    }
    pub fn resume_focus(&self) -> Control {
        if !self.reading
            && !self.graphics()
            && let Some(id) = self.editing.or(self.page.focused)
            && let Some(row) = self
                .lines
                .iter()
                .position(|line| self.page.items[line.index].id == id)
        {
            return Control::Row(row);
        }
        Control::Canvas
    }
    pub fn web(&self) -> bool {
        matches!(self.panel, Panel::Web | Panel::Find)
    }
    pub fn new_tab(&self) -> bool {
        !self.page_only
            && self.web()
            && matches!(self.page.url.as_str(), "" | "about:blank")
            && self.page.items.is_empty()
    }
    pub const SHORTCUT_COLUMNS: usize = 4;
    pub fn visible_rows(&self, height: u16) -> usize {
        if self.new_tab() {
            (usize::from(height) + 1) / 4
        } else {
            usize::from(height)
        }
    }
    pub fn modal(&self) -> bool {
        matches!(
            self.panel,
            Panel::Dialog | Panel::ConfirmHistory | Panel::Upload | Panel::Save(_)
        )
    }
    pub fn indices(&self) -> Vec<usize> {
        match self.panel {
            Panel::Bookmarks | Panel::History => {
                let list = if self.panel == Panel::Bookmarks {
                    &self.data.bookmarks
                } else {
                    &self.data.history
                };
                let query = self.field.value().to_lowercase();
                list.iter()
                    .enumerate()
                    .filter(|(_, b)| {
                        query.is_empty()
                            || b.title.to_lowercase().contains(&query)
                            || b.url.to_lowercase().contains(&query)
                    })
                    .map(|(i, _)| i)
                    .collect()
            }
            Panel::Downloads => (0..self.transfers.len()).rev().collect(),
            Panel::Select(id) => self
                .page
                .items
                .iter()
                .find_map(|item| match &item.kind {
                    Kind::Select(options) if item.id == id => {
                        let query = self.field.value().to_lowercase();
                        Some(
                            options
                                .iter()
                                .enumerate()
                                .filter(|(_, (name, _))| {
                                    query.is_empty() || name.to_lowercase().contains(&query)
                                })
                                .map(|(index, _)| index)
                                .collect(),
                        )
                    }
                    _ => None,
                })
                .unwrap_or_default(),
            _ => vec![],
        }
    }
    pub fn selected_item(&self) -> Option<usize> {
        self.indices().get(self.selected).copied()
    }
    pub fn current_bookmark(&self) -> Option<usize> {
        self.data
            .bookmarks
            .iter()
            .position(|b| b.url == self.page.url)
    }
    pub fn content_len(&self) -> usize {
        if self.new_tab() {
            self.data.bookmarks.len().div_ceil(Self::SHORTCUT_COLUMNS)
        } else if self.web() {
            if self.graphics() { 0 } else { self.lines.len() }
        } else {
            self.indices().len()
        }
    }
    pub fn offset(&self) -> usize {
        if self.web() {
            self.scroll
        } else {
            self.list_scroll
        }
    }
    pub fn set_offset(&mut self, n: usize, height: u16) {
        let offset = n.min(self.content_len().saturating_sub(self.visible_rows(height)));
        if self.web() {
            self.scroll = offset;
        } else {
            self.list_scroll = offset;
        }
    }
    pub fn provider(&self) -> &'static str {
        self.data.search_engine.name()
    }
    pub fn reflow(&mut self, width: u16) {
        let width = width.max(4);
        if self.wrap_width == width {
            return;
        }
        let focused = match self.focus {
            Control::Row(row) if self.web() && self.wrap_width != 0 => {
                self.lines.get(row).map(|line| line.index)
            }
            _ => None,
        };
        let anchor = self.lines.get(self.scroll).map(|line| line.index);
        self.selection = None;
        self.wrap_width = width;
        let mut lines = Vec::new();
        for (index, item) in self.page.items.iter().enumerate() {
            if self.reading {
                if !item.kind.readable() {
                    continue;
                }
                if item.kind == Kind::Image
                    && self.image_support
                    && let Some(image) = self.page.images.get(&item.url)
                {
                    let size = reading::picture_size(image, width, self.cell);
                    for row in 0..size.height {
                        lines.push(BrowserLine {
                            index,
                            wrapped: row != 0,
                            picture: Some((size, row)),
                            ..Default::default()
                        });
                    }
                    continue;
                }
            }
            let text = match &item.kind {
                Kind::Input | Kind::Textarea | Kind::Password => format!(
                    "{}  {}",
                    if item.text.is_empty() {
                        if item.kind == Kind::Password {
                            i18n::tr!("web-password")
                        } else {
                            i18n::tr!("web-input")
                        }
                    } else {
                        item.text.clone()
                    },
                    if item.kind == Kind::Password {
                        "•".repeat(item.value.chars().count())
                    } else {
                        item.value.replace(['\n', '\r'], " ")
                    }
                ),
                Kind::Button if item.text.trim().is_empty() => i18n::tr!("web-button"),
                Kind::File => format!("{}  {}", i18n::tr!("web-choose"), item.text),
                Kind::Select(options) => format!(
                    "{}  {} ▾",
                    item.text,
                    options
                        .iter()
                        .find(|o| o.1 == item.value)
                        .map_or(&item.value, |o| &o.0)
                ),
                Kind::Checkbox(on) | Kind::Radio(on) => {
                    format!("[{}] {}", if *on { "x" } else { " " }, item.text)
                }
                Kind::Image => format!("[{}] {}", i18n::tr!("web-image"), item.text),
                Kind::Link if !self.reading && item.text.is_empty() => item.url.clone(),
                _ => item.text.clone(),
            };
            if matches!(item.kind, Kind::Input | Kind::Password | Kind::Textarea) {
                lines.push(BrowserLine {
                    index,
                    text,
                    ..Default::default()
                });
                continue;
            }
            let limit = if self.reading {
                usize::from(width.min(reading::COLUMNS))
            } else if matches!(item.kind, Kind::Button | Kind::File) {
                usize::from(width - 2)
            } else {
                usize::from(width)
            };
            for part in text.lines() {
                let part = if self.reading { part.trim() } else { part };
                let mut size = 0;
                let mut row = BrowserLine {
                    index,
                    ..Default::default()
                };
                for word in part.split_word_bounds() {
                    let w = word.width();
                    let break_before = size > 0 && w <= limit && size + w > limit;
                    for (i, g) in word.graphemes(true).enumerate() {
                        if g.chars().any(char::is_control) {
                            continue;
                        }
                        let width = g.width();
                        if (break_before && i == 0) || (size > 0 && size + width > limit) {
                            lines.push(row);
                            row = BrowserLine {
                                index,
                                wrapped: true,
                                ..Default::default()
                            };
                            size = 0;
                        }
                        row.text.push_str(g);
                        size += width;
                    }
                }
                lines.push(row);
            }
            if !self.reading && text.is_empty() && item.interactive() {
                lines.push(BrowserLine {
                    index,
                    text: i18n::tr!("web-button"),
                    ..Default::default()
                });
            }
        }
        if self.reading {
            lines = reading::space_lines(lines);
        }
        if let Some(index) = focused
            && let Some(row) = lines.iter().position(|line| line.index == index)
        {
            self.focus = Control::Row(row);
        }
        if let Some(anchor) = anchor
            && self.lines.get(self.scroll).is_some_and(|line| {
                line.index != lines.get(self.scroll).map_or(usize::MAX, |l| l.index)
            })
            && let Some(row) = lines.iter().position(|l| l.index == anchor)
        {
            self.scroll = row;
        }
        self.lines = Arc::new(lines);
        self.scroll = self.scroll.min(self.lines.len().saturating_sub(1));
    }
    pub fn selection_columns(&self, row: usize) -> Option<(u16, u16)> {
        let (a, b) = self.selection?;
        let (start, end) = (a.min(b), a.max(b));
        if row < start.0 || row > end.0 {
            return None;
        }
        Some((
            if row == start.0 { start.1 } else { 0 },
            if row == end.0 {
                end.1.saturating_add(1)
            } else {
                u16::MAX
            },
        ))
    }
    pub fn find_text(&mut self, query: &str, backwards: bool) -> Option<usize> {
        use document_engine::search::{SearchEngine, SearchOptions};
        let search = SearchEngine::new(
            query,
            SearchOptions {
                case_sensitive: false,
                ..Default::default()
            },
        )
        .ok()?;
        let mut source = String::new();
        let mut starts = Vec::with_capacity(self.lines.len());
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 && !line.wrapped {
                source.push('\n');
            }
            starts.push(source.len());
            if self.page.items[line.index].kind != Kind::Password {
                source.push_str(&line.text);
            }
        }
        let matches = search.find_all(&source);
        let position = |byte: usize| {
            let row = starts
                .partition_point(|&start| start <= byte)
                .saturating_sub(1);
            (
                row,
                source[starts[row]..byte].width().min(u16::MAX as usize) as u16,
            )
        };
        let anchor = self.selection.map_or(
            (self.scroll, if backwards { u16::MAX } else { 0 }),
            |(a, b)| a.min(b),
        );
        let index = matches.partition_point(|m| {
            let pos = position(m.start);
            pos < anchor || (!backwards && self.selection.is_some() && pos == anchor)
        });
        let found = if backwards {
            matches[..index].last().or_else(|| matches.last())
        } else {
            matches.get(index).or_else(|| matches.first())
        }?;
        let start = position(found.start);
        // A match ending exactly at a soft wrap belongs to the preceding row.
        let end_row = starts
            .partition_point(|&byte| byte < found.end)
            .saturating_sub(1);
        let end = source[starts[end_row]..found.end].width().saturating_sub(1);
        self.selection = Some((start, (end_row, end.min(u16::MAX as usize) as u16)));
        Some(start.0)
    }

    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection?;
        let rows = self.lines.get(a.0.min(b.0)..=a.0.max(b.0))?;
        let mut text = String::new();
        for (i, line) in rows.iter().enumerate() {
            let (start, end) = self.selection_columns(i + a.0.min(b.0))?;
            if i > 0 && !line.wrapped {
                text.push('\n');
            }
            if self.page.items[line.index].kind == Kind::Password {
                continue;
            }
            let mut col = 0;
            for g in line.text.graphemes(true) {
                let next = col + g.width();
                if next > start as usize && col < end as usize {
                    text.push_str(g);
                }
                col = next;
            }
        }
        Some(text)
    }
}

fn bytes(n: u64) -> String {
    if n >= 1 << 20 {
        format!("{:.1} MiB", n as f64 / 1048576.)
    } else if n >= 1024 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}

fn transfer_summary(transfer: &Transfer) -> String {
    if let Some(path) = &transfer.saved {
        return format!("{}  {}", i18n::tr!("web-saved"), path.display());
    }
    let status = match transfer.info.state {
        DownloadState::Cancelled => i18n::tr!("web-cancelled"),
        DownloadState::Failed => transfer
            .failure
            .clone()
            .unwrap_or_else(|| i18n::tr!("web-download-failed")),
        _ if transfer.saving => i18n::tr!("web-saving"),
        _ if transfer.target.is_none() => i18n::tr!("web-waiting"),
        _ => format!(
            "{} / {}  {}/s",
            bytes(transfer.info.received),
            transfer.info.total.map_or("—".into(), bytes),
            bytes(transfer.speed)
        ),
    };
    format!("{}  {}", transfer.info.name, status)
}
