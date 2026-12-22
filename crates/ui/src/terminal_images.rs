//! Image preparation stays separate from child protocols and terminal I/O.
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::{Arc, Weak};

use image::{DynamicImage, Pixel, Rgba, RgbaImage, imageops::FilterType};
use ratatui::Frame;
use ratatui::buffer::{Cell, CellDiffOption};
use ratatui::layout::{Rect, Size};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Clear;
use ratatui_image::Image;
use ratatui_image::protocol::{Protocol, halfblocks::Halfblocks, sixel::Sixel};
use ratatui_image::sliced::{SlicedImage, SlicedProtocol};

use crate::editor_media::ICON_PREVIEW_FLAG;
use crate::{
    CommandLineColor, CommandLineTerminalSnapshot, EDITOR_IMAGE_MAX_PIXELS, EditorGraphicsProtocol,
    EditorImagePicker, TerminalImageFragment,
};

mod kitty;

const CACHE_BUDGET: usize = 128 * 1024 * 1024;
const FITTED_PREVIEW_BUDGET: usize = 16 * 1024 * 1024;
const ENTRY_OVERHEAD: usize = size_of::<ImageKey>() + size_of::<PreparedImage>() + 64;
const ALPHA_CACHE_MAX_ENTRIES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ImageKey {
    id: u64,
    data: usize,
    source: [u32; 4],
    image_size: (u32, u32),
    area_size: Size,
    padding: [u16; 4],
    source_cell_size: [u16; 2],
    crop: [u32; 4],
    size: Size,
    scrolling: bool,
    single_preview: Option<Rect>,
    backend: Option<EditorGraphicsProtocol>,
    cell_size: (u16, u16),
    tmux: bool,
    backgrounds: Vec<[Color; 2]>,
}

#[derive(Clone)]
struct PreviewPlacement {
    id: u64,
    key: ImageKey,
    area: Rect,
}

#[derive(PartialEq, Eq)]
enum PieceStatus {
    Finished,
    Pending,
    OverBudget,
}

struct PreparedImage {
    protocol: PreparedProtocol,
    _rgba: Arc<[u8]>,
    kitty: Option<(u32, bool)>,
    kitty_upload: Option<String>,
    bytes: usize,
    last_used: u64,
    transparent_cells: Vec<(u16, u16)>,
}

impl PreparedImage {
    fn take_kitty_upload(&mut self) -> Option<String> {
        let upload = self.kitty_upload.take()?;
        self.bytes = self.bytes.saturating_sub(upload.capacity());
        Some(upload)
    }

    fn render(&mut self, frame: &mut Frame<'_>, target: Rect, first_row: u16) {
        self.protocol.render(frame, target, first_row);
        if let Some(mut upload) = self.take_kitty_upload() {
            let cell = &mut frame.buffer_mut()[(target.x, target.y)];
            upload.push_str(cell.symbol());
            cell.set_symbol(&upload);
        }
    }
}

enum PreparedProtocol {
    Fixed(Protocol),
    KittyPreview(String),
    KittyRows(SlicedProtocol),
    Rows(Vec<Protocol>),
}

impl PreparedProtocol {
    fn render(&self, frame: &mut Frame<'_>, target: Rect, first_row: u16) {
        match self {
            Self::Fixed(protocol) => render_protocol(frame, protocol, target),
            Self::KittyPreview(command) => {
                frame.buffer_mut()[(target.x, target.y)]
                    .set_symbol(command)
                    .set_diff_option(CellDiffOption::ForcedWidth(std::num::NonZeroU16::MIN));
            }
            Self::KittyRows(rows) => {
                frame.render_widget(
                    SlicedImage::new(rows, (0, -(first_row as i16)).into()),
                    target,
                );
                if target.width == 1 {
                    restore_anchor_cursor(frame, target, target.height);
                }
            }
            Self::Rows(rows) => {
                for (y, row) in (target.y..target.bottom()).zip(&rows[usize::from(first_row)..]) {
                    render_protocol(frame, row, Rect::new(target.x, y, target.width, 1));
                }
            }
        }
    }
}

/// A native placement that can be encoded off the terminal thread.
#[derive(Clone)]
pub struct WorkspaceImageRequest {
    preview: Option<(u64, Rect)>,
    replacing: bool,
    key: ImageKey,
    image: TerminalImageFragment,
    bytes: usize,
    working: usize,
}

impl PartialEq for WorkspaceImageRequest {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

#[derive(Default)]
pub struct EncodedWorkspaceImage(Option<PreparedImage>);
type WorkspaceEncoder<'a> = dyn FnMut(&WorkspaceImageRequest) -> Option<EncodedWorkspaceImage> + 'a;

impl WorkspaceImageRequest {
    /// An in-flight preview can still be displayed while a newer frame or crop waits.
    pub fn serves(&self, next: &Self) -> bool {
        self == next
            || (self.preview.is_some()
                && self.preview == next.preview
                && self.key.backend == next.key.backend
                && self.key.cell_size == next.key.cell_size
                && self.key.tmux == next.key.tmux)
    }

    pub fn encode(&self) -> EncodedWorkspaceImage {
        EncodedWorkspaceImage(prepare_image(
            &self.image,
            &self.key,
            &mut None,
            self.bytes,
            self.replacing,
        ))
    }
}

/// One page's image placements, source opacity, and fitted preview pixels.
#[derive(Default)]
pub struct TerminalImageCache {
    entries: HashMap<ImageKey, PreparedImage>,
    failed: HashSet<ImageKey>,
    frame_number: u64,
    image_alpha: HashMap<usize, (Weak<[u8]>, bool)>,
    image_alpha_bytes: usize,
    cleanup: Vec<u8>,
    workspace_origin: Option<Rect>,
    workspace_images: Vec<workspace_protocol::Image>,
    workspace_media: Option<workspace_protocol::JpegFrame>,
    pub(crate) scroll: Option<workspace_protocol::ImageScroll>,
    fitted_previews: HashMap<(u64, u32, u32), FittedPreview>,
    fitted_preview_bytes: usize,
    preview_placements: Vec<PreviewPlacement>,
}

struct FittedPreview {
    id: u64,
    pixels: Arc<[u8]>,
    last_used: u64,
}

pub(crate) fn draw_opaque_blocks(
    frame: &mut Frame<'_>,
    area: Rect,
    [left, top]: [u32; 2],
    [columns, rows]: [usize; 2],
    pixels: &[u8],
    [width, height]: [usize; 2],
    context: &crate::RenderContext,
) {
    let color = |x: usize, y: usize| {
        let x = ((2 * x + 1) * width) / (2 * columns);
        let y = ((2 * y + 1) * height) / (4 * rows);
        let offset = (y * width + x) * 4;
        Color::Rgb(pixels[offset], pixels[offset + 1], pixels[offset + 2])
    };
    let ansi = context.capabilities.color == crate::ColorCapability::Ansi;
    let colors = context.capabilities.terminal_colors;
    let visible = area.intersection(frame.area());
    for y in visible.y..visible.bottom() {
        for x in visible.x..visible.right() {
            let column = left as usize + usize::from(x - area.x);
            let half_row = 2 * (top as usize + usize::from(y - area.y));
            let (mut top, mut bottom) = (color(column, half_row), color(column, half_row + 1));
            if ansi {
                top = colors.nearest_ansi(top);
                bottom = colors.nearest_ansi(bottom);
            }
            let cell = &mut frame.buffer_mut()[(x, y)];
            cell.reset();
            cell.set_symbol(if top == bottom { " " } else { "▀" })
                .set_fg(top)
                .set_bg(bottom);
        }
    }
}

impl TerminalImageCache {
    pub fn take_workspace_media(&mut self) -> Option<workspace_protocol::JpegFrame> {
        self.workspace_media.take()
    }

    pub(crate) fn capture_media(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        jpeg: &Arc<[u8]>,
        context: &crate::RenderContext,
    ) {
        if let Some(pane) = self
            .workspace_origin
            .filter(|pane| area.intersection(*pane) == area)
        {
            self.workspace_media = Some(workspace_protocol::JpegFrame {
                area: workspace_protocol::Rect {
                    x: area.x - pane.x,
                    y: area.y - pane.y,
                    width: area.width,
                    height: area.height,
                },
                jpeg: jpeg.clone(),
            });
        } else {
            draw_media_blocks(frame, area, area.intersection(frame.area()), jpeg, context);
        }
    }

    /// Browser and video frames arrive opaque and cover their whole placement.
    pub(crate) fn render_media_frame(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        image: &TerminalImageFragment,
        preview_id: u64,
        context: &crate::RenderContext,
        picker: Option<&EditorImagePicker>,
    ) {
        if area.is_empty()
            || image.rgba.len() as u64 != u64::from(image.width) * u64::from(image.height) * 4
            || image.width == 0
            || image.height == 0
        {
            self.clear();
            return;
        }
        if picker.is_some() {
            self.capture_workspace(area);
        }
        self.capture_preview(area, frame.area(), image, preview_id, None);
        draw_opaque_blocks(
            frame,
            area,
            [0, 0],
            [area.width.into(), area.height.into()],
            &image.rgba,
            [image.width as usize, image.height as usize],
            context,
        );
        if let Some(picker) = picker {
            let images = self.take_workspace_images();
            self.render_workspace_with(frame, area, &images, picker, context.theme.canvas, None);
        } else {
            self.clear();
        }
    }

    pub fn render(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        terminal: &CommandLineTerminalSnapshot,
        picker: Option<&EditorImagePicker>,
    ) {
        self.render_fragments(frame, area, &terminal.images, Some(terminal), picker);
    }

    pub(crate) fn render_fragments(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        fragments: &[TerminalImageFragment],
        terminal: Option<&CommandLineTerminalSnapshot>,
        picker: Option<&EditorImagePicker>,
    ) {
        struct VisibleImage<'a> {
            image: &'a TerminalImageFragment,
            bounds: Rect,
            pieces: Vec<Rect>,
            overlaps: bool,
        }

        let clipped = area.intersection(frame.area());
        let viewport = Rect::new(
            clipped.x.saturating_sub(area.x),
            clipped.y.saturating_sub(area.y),
            clipped.width,
            clipped.height,
        );
        let mut used = HashSet::new();
        let mut images = fragments
            .iter()
            .filter_map(|image| {
                let bounds = image.area.intersection(viewport);
                let pieces = match terminal {
                    Some(terminal) => visible_pieces(image, bounds, terminal),
                    None if bounds.is_empty() => return None,
                    None => vec![bounds],
                };
                (!pieces.is_empty()).then_some(VisibleImage {
                    image,
                    bounds,
                    pieces,
                    overlaps: false,
                })
            })
            .collect::<Vec<_>>();
        if !self.image_alpha.is_empty() {
            let visible_sources = images
                .iter()
                .map(|visible| visible.image.rgba.as_ptr() as usize)
                .collect::<HashSet<_>>();
            self.image_alpha
                .retain(|data, _| visible_sources.contains(data));
            self.image_alpha_bytes = self
                .image_alpha
                .values()
                .map(|(rgba, _)| rgba.as_ptr().len())
                .sum();
        }
        let native_requested = picker.is_some() || self.workspace_origin.is_some();
        if native_requested && images.len() > 1 {
            // Native payloads clear cells or span placeholders; only overlapping layers must compose together.
            let mut by_x = (0..images.len()).collect::<Vec<_>>();
            by_x.sort_unstable_by_key(|&index| images[index].bounds.x);
            for (position, &a) in by_x.iter().enumerate() {
                for &b in &by_x[position + 1..] {
                    let left = &images[a];
                    let right = &images[b];
                    if right.bounds.x >= left.bounds.right() {
                        break;
                    }
                    if (!left.overlaps || !right.overlaps)
                        && left.bounds.intersects(right.bounds)
                        && left
                            .pieces
                            .iter()
                            .any(|a| right.pieces.iter().any(|b| a.intersects(*b)))
                    {
                        images[a].overlaps = true;
                        images[b].overlaps = true;
                    }
                }
            }
        }
        images.sort_by_key(|visible| visible.image.z_index);
        for VisibleImage {
            image,
            pieces,
            overlaps,
            ..
        } in images
        {
            let native = native_requested
                && !overlaps
                && image.padding == [0; 4]
                && (terminal.is_none() || !self.resource_has_alpha(&image.rgba));
            let picker = picker.filter(|_| native);
            if native && let Some(origin) = self.workspace_origin {
                self.capture_workspace_image(area, origin, image, &pieces, None, None);
            }
            let mut canvas = None;
            for piece in pieces {
                let Some(crop) = source_for_area(image, piece) else {
                    continue;
                };
                let Some((stored, working)) =
                    preparation_cost(image, piece.as_size(), crop, picker)
                else {
                    continue;
                };
                if image
                    .rgba
                    .len()
                    .saturating_add(stored)
                    .saturating_add(working)
                    > CACHE_BUDGET
                {
                    continue;
                }
                let key_bytes = if picker.is_none() {
                    usize::from(piece.width)
                        * usize::from(piece.height)
                        * std::mem::size_of::<[Color; 2]>()
                } else {
                    0
                };
                if key_bytes != 0 && self.cached_bytes().saturating_add(key_bytes) > CACHE_BUDGET {
                    self.retain_used(&used, false);
                    if self.cached_bytes().saturating_add(key_bytes) > CACHE_BUDGET {
                        continue;
                    }
                }
                let target = offset_rect(piece, area.x, area.y);
                let key = ImageKey::new(image, crop, target, frame, picker);
                self.render_piece(
                    frame,
                    image,
                    &mut canvas,
                    target,
                    0,
                    key,
                    stored,
                    working,
                    &mut used,
                    None,
                    None,
                );
            }
        }
        self.retain_used(&used, false);
    }

    fn resource_has_alpha(&mut self, rgba: &Arc<[u8]>) -> bool {
        let data = rgba.as_ptr() as usize;
        if let Some((_, alpha)) = self.image_alpha.get(&data) {
            return *alpha;
        }
        let alpha = rgba.chunks_exact(4).any(|pixel| pixel[3] != 255);
        if self.image_alpha.len() < ALPHA_CACHE_MAX_ENTRIES
            && self.image_alpha_bytes.saturating_add(rgba.len()) <= CACHE_BUDGET
        {
            // Weak ownership prevents stale address hits after Arc::make_mut but pins the allocation.
            self.image_alpha.insert(data, (Arc::downgrade(rgba), alpha));
            self.image_alpha_bytes += rgba.len();
        }
        alpha
    }

    /// Collects native image placements in pane-local coordinates while retaining raster fallback.
    pub fn capture_workspace(&mut self, area: Rect) {
        self.workspace_media = None;
        self.frame_number += 1;
        self.workspace_origin = Some(area);
        self.workspace_images.clear();
    }

    pub fn take_workspace_images(&mut self) -> Vec<workspace_protocol::Image> {
        self.workspace_origin = None;
        let mut images = std::mem::take(&mut self.workspace_images);
        for image in &mut images {
            let width = u32::from(image.area.width) * u32::from(image.cell_size[0]);
            let height = u32::from(image.area.height) * u32::from(image.cell_size[1]);
            // A fitted preview only needs the pixels the terminal can show. Crops keep the source for panning.
            if image.rows.is_some()
                || image.preview_id.is_none()
                || image.source != [0, 0, image.width, image.height]
                || width > image.width
                || height > image.height
                || u64::from(width) * u64::from(height)
                    > u64::from(image.width) * u64::from(image.height) / 2
            {
                continue;
            }
            let Some((id, rgba)) = self.fitted_preview_pixels(
                image.image_id,
                &image.rgba,
                [image.width, image.height],
                [width, height],
            ) else {
                continue;
            };
            image.image_id = id;
            image.rgba = rgba;
            image.width = width;
            image.height = height;
            image.source = [0, 0, width, height];
        }
        images
    }

    pub fn take_image_scroll(&mut self) -> Option<workspace_protocol::ImageScroll> {
        self.scroll.take()
    }

    pub(crate) fn fitted_preview_pixels(
        &mut self,
        id: u64,
        rgba: &[u8],
        [source_width, source_height]: [u32; 2],
        [width, height]: [u32; 2],
    ) -> Option<(u64, Arc<[u8]>)> {
        let key = (id, width, height);
        if let Some(fitted) = self.fitted_previews.get_mut(&key) {
            fitted.last_used = self.frame_number;
            return Some((fitted.id, fitted.pixels.clone()));
        }
        let bytes = bounded_pixels(u64::from(width), u64::from(height))? as usize * 4;
        if bytes > FITTED_PREVIEW_BUDGET {
            return None;
        }
        let pixels = crate::editor_media::resize_preview_pixels(
            rgba,
            (source_width, source_height),
            [width, height],
        )?;
        while self.fitted_preview_bytes + bytes > FITTED_PREVIEW_BUDGET
            || self.fitted_previews.len() >= 512
        {
            let oldest = *self
                .fitted_previews
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)?
                .0;
            self.fitted_preview_bytes -= self.fitted_previews.remove(&oldest)?.pixels.len();
        }
        let id = (1 << 63) | u64::from(crate::editor_media::next_kitty_image_id());
        let pixels: Arc<[u8]> = pixels.into_raw().into();
        self.fitted_preview_bytes += bytes;
        self.fitted_previews.insert(
            key,
            FittedPreview {
                id,
                pixels: pixels.clone(),
                last_used: self.frame_number,
            },
        );
        Some((id, pixels))
    }

    pub(crate) fn capturing_workspace(&self) -> bool {
        self.workspace_origin.is_some()
    }

    /// Registers an editor preview together with its separately drawn cell fallback.
    pub(crate) fn capture_preview(
        &mut self,
        area: Rect,
        frame_area: Rect,
        image: &TerminalImageFragment,
        preview_id: u64,
        rows: Option<workspace_protocol::ImageRows>,
    ) {
        if let Some(origin) = self.workspace_origin {
            let clipped = area.intersection(frame_area);
            let visible = image.area.intersection(Rect::new(
                clipped.x.saturating_sub(area.x),
                clipped.y.saturating_sub(area.y),
                clipped.width,
                clipped.height,
            ));
            self.capture_workspace_image(area, origin, image, &[visible], Some(preview_id), rows);
        }
    }

    fn capture_workspace_image(
        &mut self,
        terminal_area: Rect,
        content: Rect,
        image: &TerminalImageFragment,
        pieces: &[Rect],
        preview_id: Option<u64>,
        rows: Option<workspace_protocol::ImageRows>,
    ) {
        fn wire_rect(rect: Rect, content: Rect) -> workspace_protocol::Rect {
            workspace_protocol::Rect {
                x: rect.x - content.x,
                y: rect.y - content.y,
                width: rect.width,
                height: rect.height,
            }
        }

        let area = offset_rect(image.area, terminal_area.x, terminal_area.y);
        if !content.contains((area.x, area.y).into()) {
            return;
        }
        let visible = pieces
            .iter()
            .filter_map(|piece| {
                let clipped =
                    offset_rect(*piece, terminal_area.x, terminal_area.y).intersection(content);
                (!clipped.is_empty()).then(|| wire_rect(clipped, content))
            })
            .collect::<Vec<_>>();
        if visible.is_empty() {
            return;
        }
        self.workspace_images.push(workspace_protocol::Image {
            image_id: image.image_id,
            preview_id,
            rows,
            width: image.width,
            height: image.height,
            rgba: image.rgba.clone(),
            source: image.source,
            padding: image.padding,
            cell_size: image.cell_size,
            area: wire_rect(area, content),
            visible,
            z_index: image.z_index,
        });
    }

    /// Keep the result under its original key even if the displayed source has advanced.
    /// Send the returned Kitty image before synchronizing its placement.
    #[must_use]
    pub fn finish_workspace_image(
        &mut self,
        request: WorkspaceImageRequest,
        encoded: EncodedWorkspaceImage,
    ) -> Option<String> {
        let key = request.key;
        if let Some(mut image) = encoded.0 {
            if let Some((id, area)) = request.preview {
                self.preview_placements.push(PreviewPlacement {
                    id,
                    key: key.clone(),
                    area,
                });
            }
            let upload = image.take_kitty_upload();
            self.entries.insert(key, image);
            upload
        } else {
            self.failed.insert(key);
            None
        }
    }

    /// Encodes the worker's visible image fragments with the host's native graphics protocol.
    pub fn render_workspace(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        images: &[workspace_protocol::Image],
        picker: &EditorImagePicker,
    ) {
        self.render_workspace_with(frame, area, images, picker, Color::Reset, None);
    }

    /// The encoder returns `None` while a placement is pending. A preview keeps its last complete image.
    /// Returns whether retiring stale entries may have made more requests admissible.
    pub fn render_workspace_with(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        images: &[workspace_protocol::Image],
        picker: &EditorImagePicker,
        background: Color,
        mut encode: Option<&mut WorkspaceEncoder<'_>>,
    ) -> bool {
        if picker.protocol().is_none() {
            self.clear();
            return false;
        }
        self.frame_number += 1;
        let viewport = area.intersection(frame.area());
        let mut used = HashSet::new();
        let mut budget_blocked = false;
        let previous_previews = std::mem::take(&mut self.preview_placements);
        for asset in images {
            let mut image = TerminalImageFragment {
                image_id: asset.image_id,
                width: asset.width,
                height: asset.height,
                rgba: asset.rgba.clone(),
                source: asset.source,
                padding: asset.padding,
                cell_size: asset.cell_size,
                area: Rect::new(
                    asset.area.x,
                    asset.area.y,
                    asset.area.width,
                    asset.area.height,
                ),
                z_index: asset.z_index,
            };
            let placement = image.area;
            let is_icon = asset
                .preview_id
                .is_some_and(|id| id & ICON_PREVIEW_FLAG != 0);
            let rows = asset.rows.filter(|rows| {
                asset.preview_id.is_some()
                    && image.padding == [0; 4]
                    && (image.cell_size[0], image.cell_size[1]) == picker.cell_size()
                    && rows
                        .first
                        .checked_add(placement.height)
                        .is_some_and(|end| end <= rows.total)
                    && (picker.protocol() != Some(EditorGraphicsProtocol::Kitty)
                        || rows.total <= 297)
            });
            if let Some(rows) = rows {
                image.area.height = rows.total;
                image.source[1] = 0;
                image.source[3] = image.height;
            }
            let mut canvas = None;
            for visible in &asset.visible {
                let local = Rect::new(visible.x, visible.y, visible.width, visible.height);
                let piece = offset_rect(local.intersection(placement), area.x, area.y)
                    .intersection(viewport);
                if piece.is_empty() {
                    continue;
                }
                let mut local = Rect::new(
                    piece.x - area.x,
                    piece.y - area.y,
                    piece.width,
                    piece.height,
                );
                let first_row = rows.map_or(0, |rows| {
                    let first = rows.first + (local.y - placement.y);
                    local.y = placement.y;
                    local.height = rows.total;
                    first
                });
                let Some(crop) = source_for_area(&image, local) else {
                    continue;
                };
                let Some((stored, working)) =
                    preparation_cost(&image, local.as_size(), crop, Some(picker))
                else {
                    continue;
                };
                let mut key = ImageKey::new(&image, crop, piece, frame, Some(picker));
                if rows.is_some() {
                    key.scrolling = true;
                    key.size = local.as_size();
                    // The wire ID identifies the pixels even after they leave and re-enter a frame.
                    key.data = 0;
                } else if !key.tmux
                    && encode.is_some()
                    && !is_icon
                    && asset.preview_id.is_some()
                    && images.len() == 1
                    && asset.visible == [asset.area]
                {
                    // A packet that overwrites a preview in place must not be reused after a move.
                    key.single_preview = Some(piece);
                }
                let preview =
                    asset
                        .preview_id
                        .filter(|_| rows.is_none())
                        .map(|id| PreviewPlacement {
                            id,
                            key: key.clone(),
                            area: piece,
                        });
                let status = self.render_piece(
                    frame,
                    &image,
                    &mut canvas,
                    piece,
                    first_row,
                    key,
                    stored,
                    working,
                    &mut used,
                    encode.as_deref_mut(),
                    asset.preview_id.map(|id| (id, background)),
                );
                budget_blocked |= status == PieceStatus::OverBudget;
                if let Some(preview) = preview {
                    if status == PieceStatus::Pending {
                        let previous = previous_previews.iter().rev().find(|old| {
                            old.id == preview.id
                                && old.key.backend == preview.key.backend
                                && old.key.cell_size == preview.key.cell_size
                                && old.key.tmux == preview.key.tmux
                                && (old.area == piece
                                    || !is_icon && old.area.intersection(piece) == old.area)
                                && self.entries.contains_key(&old.key)
                        });
                        // A new icon keeps its cell drawing until the first native image arrives.
                        if !is_icon || previous.is_some() {
                            clear_preview(frame, piece, background);
                        }
                        if let Some(old) = previous {
                            self.entries
                                .get_mut(&old.key)
                                .unwrap()
                                .render(frame, old.area, 0);
                            used.insert(old.key.clone());
                            self.preview_placements.push(old.clone());
                        }
                    } else if self.entries.contains_key(&preview.key) {
                        self.preview_placements.push(preview);
                    }
                }
            }
        }
        let entries = self.entries.len();
        // Keep offscreen strips for scrolling unless a visible request needs their space.
        self.retain_used(&used, !budget_blocked);
        while self.entries.len() > 128 && self.evict_oldest_unused(&used) {}
        self.failed.retain(|key| used.contains(key));
        budget_blocked && self.entries.len() < entries
    }

    #[allow(clippy::too_many_arguments)]
    fn render_piece(
        &mut self,
        frame: &mut Frame<'_>,
        image: &TerminalImageFragment,
        canvas: &mut Option<Option<RgbaImage>>,
        target: Rect,
        first_row: u16,
        key: ImageKey,
        stored: usize,
        working: usize,
        used: &mut HashSet<ImageKey>,
        encode: Option<&mut WorkspaceEncoder<'_>>,
        preview: Option<(u64, Color)>,
    ) -> PieceStatus {
        if !self.entries.contains_key(&key) {
            if self.failed.contains(&key) {
                used.insert(key);
                return PieceStatus::Finished;
            }
            if image
                .rgba
                .len()
                .saturating_add(stored)
                .saturating_add(working)
                > CACHE_BUDGET
            {
                return PieceStatus::Finished;
            }
            let needed = |cache: &Self| {
                let source = if cache
                    .entries
                    .values()
                    .any(|entry| Arc::ptr_eq(&entry._rgba, &image.rgba))
                {
                    0
                } else {
                    image.rgba.len()
                };
                cache
                    .cached_bytes()
                    .saturating_add(source)
                    .saturating_add(stored)
                    .saturating_add(working)
            };
            while needed(self) > CACHE_BUDGET {
                if encode.is_some() {
                    // Later placements may still use these entries. Recheck after the draw.
                    return PieceStatus::OverBudget;
                }
                if !self.evict_oldest_unused(used) {
                    return PieceStatus::Finished;
                }
            }
            let prepared = if let Some(encode) = encode {
                let request = WorkspaceImageRequest {
                    replacing: false,
                    // A late hover color must never replace the last displayed icon.
                    preview: preview
                        .filter(|(id, _)| !key.scrolling && id & ICON_PREVIEW_FLAG == 0)
                        .map(|(id, _)| (id, target)),
                    key: key.clone(),
                    image: image.clone(),
                    bytes: stored,
                    working,
                };
                match encode(&request) {
                    Some(EncodedWorkspaceImage(Some(prepared))) => prepared,
                    Some(EncodedWorkspaceImage(None)) => {
                        self.failed.insert(key.clone());
                        used.insert(key);
                        return PieceStatus::Finished;
                    }
                    None => return PieceStatus::Pending,
                }
            } else {
                let Some(prepared) = prepare_image(image, &key, canvas, stored, false) else {
                    return PieceStatus::Finished;
                };
                prepared
            };
            self.entries.insert(key.clone(), prepared);
        }
        let prepared = self.entries.get_mut(&key).unwrap();
        prepared.last_used = self.frame_number;
        if let Some((_, background)) = preview {
            clear_preview(frame, target, background);
        }
        let raster = key.backend.is_none();
        used.insert(key);
        let transparent = prepared
            .transparent_cells
            .iter()
            .map(|&(x, y)| {
                let position = (target.x + x, target.y + y);
                (position, frame.buffer_mut()[position].clone())
            })
            .collect::<Vec<_>>();
        if raster {
            for y in target.y..target.bottom() {
                for x in target.x..target.right() {
                    frame.buffer_mut()[(x, y)].reset();
                }
            }
        }
        prepared.render(frame, target, first_row);
        for (position, cell) in transparent {
            frame.buffer_mut()[position] = cell;
        }
        PieceStatus::Finished
    }

    /// Selects unique work in draw order without exceeding the cache and encoding budget.
    pub fn workspace_image_batch(
        &self,
        requests: Vec<WorkspaceImageRequest>,
        limit: usize,
    ) -> Vec<WorkspaceImageRequest> {
        if requests.is_empty() || limit == 0 {
            return Vec::new();
        }
        // Publish the first cold result without waiting for a whole batch.
        let limit = if self.entries.is_empty() && self.failed.is_empty() {
            1
        } else {
            limit
        };
        let mut selected = Vec::new();
        let mut data = HashSet::new();
        let mut bytes = self.cached_bytes_with_data(&mut data);
        let mut working = 0;
        for mut request in requests {
            if selected.len() == limit {
                break;
            }
            if selected.contains(&request) {
                continue;
            }
            let source = request.image.rgba.as_ptr() as usize;
            let source_bytes = if data.contains(&source) {
                0
            } else {
                request.image.rgba.len()
            };
            let next_bytes = bytes
                .saturating_add(source_bytes)
                .saturating_add(request.bytes);
            // Results accumulate, but the worker only encodes one placement at a time.
            let next_working = working.max(request.working);
            if next_bytes.saturating_add(next_working) <= CACHE_BUDGET {
                bytes = next_bytes;
                working = next_working;
                data.insert(source);
                request.replacing = request.key.single_preview.is_some()
                    && self
                        .preview_placements
                        .iter()
                        .any(|old| request.preview == Some((old.id, old.area)));
                selected.push(request);
            }
        }
        selected
    }

    fn cached_bytes(&self) -> usize {
        self.cached_bytes_with_data(&mut HashSet::new())
    }

    fn cached_bytes_with_data(&self, data: &mut HashSet<usize>) -> usize {
        self.entries.values().fold(0_usize, |bytes, entry| {
            bytes.saturating_add(entry.bytes).saturating_add(
                if data.insert(entry._rgba.as_ptr() as usize) {
                    entry._rgba.len()
                } else {
                    0
                },
            )
        })
    }

    fn evict_oldest_unused(&mut self, used: &HashSet<ImageKey>) -> bool {
        let Some(key) = self
            .entries
            .iter()
            .filter(|(key, _)| !used.contains(*key))
            .min_by_key(|(_, entry)| entry.last_used)
            .map(|(key, _)| key.clone())
        else {
            return false;
        };
        let evicted = self.entries.remove(&key).unwrap();
        append_cleanup(&mut self.cleanup, evicted.kitty);
        true
    }

    fn retain_used(&mut self, used: &HashSet<ImageKey>, keep_scrolling: bool) {
        self.entries.retain(|key, image| {
            if used.contains(key) || keep_scrolling && key.scrolling {
                true
            } else {
                append_cleanup(&mut self.cleanup, image.kitty);
                false
            }
        });
    }

    pub fn clear(&mut self) {
        self.preview_placements.clear();
        self.failed.clear();
        self.image_alpha.clear();
        self.image_alpha_bytes = 0;
        for (_, image) in self.entries.drain() {
            append_cleanup(&mut self.cleanup, image.kitty);
        }
    }

    /// Trusted host-resource deletion commands; no child bytes are included.
    pub fn take_cleanup(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.cleanup)
    }
}

impl ImageKey {
    fn new(
        image: &TerminalImageFragment,
        crop: [u32; 4],
        target: Rect,
        frame: &mut Frame<'_>,
        picker: Option<&EditorImagePicker>,
    ) -> Self {
        Self {
            id: image.image_id,
            data: image.rgba.as_ptr() as usize,
            source: image.source,
            image_size: (image.width, image.height),
            area_size: image.area.as_size(),
            padding: image.padding,
            source_cell_size: image.cell_size,
            crop,
            size: target.as_size(),
            scrolling: false,
            single_preview: None,
            backend: picker.and_then(EditorImagePicker::protocol),
            cell_size: picker.map_or((1, 2), EditorImagePicker::cell_size),
            tmux: picker.is_some_and(EditorImagePicker::is_tmux),
            backgrounds: if picker.is_none() {
                (target.y..target.bottom())
                    .flat_map(|y| (target.x..target.right()).map(move |x| (x, y)))
                    .map(|position| raster_background(&frame.buffer_mut()[position]))
                    .collect()
            } else {
                Vec::new()
            },
        }
    }
}

pub(crate) fn render_protocol(frame: &mut Frame<'_>, protocol: &Protocol, area: Rect) {
    frame.render_widget(Image::new(protocol), area);
    let size = protocol.size();
    if size.width != 1 || size.height > area.height {
        return;
    }
    let rows = match protocol {
        Protocol::Kitty(_) => size.height,
        Protocol::Sixel(_) | Protocol::ITerm2(_) => 1,
        Protocol::Halfblocks(_) => return,
    };
    restore_anchor_cursor(frame, area, rows);
}

fn restore_anchor_cursor(frame: &mut Frame<'_>, area: Rect, rows: u16) {
    if area.is_empty() || area.x.saturating_add(1) >= frame.area().right() {
        return;
    }
    // Crossterm assumes the next column follows a write to the anchor without a cursor move.
    for y in area.y..area.y.saturating_add(rows) {
        if let Some(cell) = frame.buffer_mut().cell_mut((area.x, y))
            && cell.symbol().contains('\x1b')
        {
            let symbol = format!(
                "{}\x1b[{};{}H",
                cell.symbol(),
                u32::from(y) + 1,
                u32::from(area.x) + 2
            );
            cell.set_symbol(&symbol);
        }
    }
}

pub fn render_workspace_media(
    frame: &mut Frame<'_>,
    pane: Rect,
    media: &workspace_protocol::JpegFrame,
    picker: Option<&EditorImagePicker>,
    context: &crate::RenderContext,
) {
    let r = media.area;
    let area = offset_rect(Rect::new(r.x, r.y, r.width, r.height), pane.x, pane.y);
    let visible = area.intersection(pane).intersection(frame.area());
    if visible.is_empty() {
        return;
    }
    if visible != area || !picker.is_some_and(EditorImagePicker::supports_inline_jpeg) {
        draw_media_blocks(frame, area, visible, &media.jpeg, context);
        return;
    }
    let mut data = String::with_capacity(media.jpeg.len().div_ceil(3) * 4 + 128);
    if cfg!(windows) {
        data.push_str("\x1b[?25h");
    }
    let _ = write!(
        data,
        "\x1b]1337;File=inline=1;size={};width={};height={};preserveAspectRatio=0;doNotMoveCursor=1:",
        media.jpeg.len(),
        r.width,
        r.height
    );
    base64_simd::STANDARD.encode_append(&media.jpeg, &mut data);
    data.push('\x07');
    if cfg!(windows) {
        data.push_str("\x1b[?25l");
    }
    let protocol = Protocol::ITerm2(ratatui_image::protocol::iterm2::Iterm2 {
        data,
        size: area.as_size(),
        is_tmux: false,
    });
    clear_preview(frame, area, context.theme.canvas);
    render_protocol(frame, &protocol, area);
}

fn draw_media_blocks(
    frame: &mut Frame<'_>,
    area: Rect,
    visible: Rect,
    jpeg: &[u8],
    context: &crate::RenderContext,
) {
    if visible.is_empty() {
        return;
    }
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(jpeg), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1920);
    limits.max_image_height = Some(1200);
    reader.limits(limits);
    if let Ok(image) = reader.decode() {
        draw_opaque_blocks(
            frame,
            visible,
            [(visible.x - area.x).into(), (visible.y - area.y).into()],
            [area.width.into(), area.height.into()],
            &image.to_rgba8(),
            [image.width() as usize, image.height() as usize],
            context,
        );
    }
}

fn clear_preview(frame: &mut Frame<'_>, area: Rect, background: Color) {
    frame.render_widget(Clear, area);
    frame
        .buffer_mut()
        .set_style(area, Style::default().bg(background));
}

fn offset_rect(rect: Rect, x: u16, y: u16) -> Rect {
    Rect::new(
        rect.x.saturating_add(x),
        rect.y.saturating_add(y),
        rect.width,
        rect.height,
    )
}

fn preparation_cost(
    image: &TerminalImageFragment,
    size: Size,
    crop: [u32; 4],
    picker: Option<&EditorImagePicker>,
) -> Option<(usize, usize)> {
    let cell_size = picker.map_or((1, 2), EditorImagePicker::cell_size);
    bounded_pixels(u64::from(image.width), u64::from(image.height))?;
    let native = picker
        .and_then(EditorImagePicker::protocol)
        .and_then(|protocol| native_raster(image, crop, cell_size, protocol));
    let (pixels, working) = if let Some(native) = native {
        let [source_width, source_height] = [native.source[2], native.source[3]].map(u64::from);
        let [width, height] = native.output.map(u64::from);
        let pixels = bounded_pixels(width, height)?;
        let encoder_working = pixels.checked_mul(16)?;
        let resize_working = if [source_width, source_height] == [width, height] {
            0
        } else {
            let source = bounded_pixels(source_width, source_height)?;
            // Resizing and native encoding use separate temporary buffers.
            let pass = bounded_pixels(source_width, height)?;
            source
                .checked_mul(4)?
                .checked_add(pass.checked_mul(16)?)?
                .checked_add(pixels.checked_mul(4)?)?
        };
        (pixels, encoder_working.max(resize_working))
    } else {
        canvas_preparation_cost(image, size, cell_size)?
    };
    let cells = u64::from(size.width) * u64::from(size.height);
    let keys = cells.checked_mul((std::mem::size_of::<[Color; 2]>() * 3 + 8) as u64)?;
    // RGBA plus its base64 upload is bounded. Sixel size depends on the palette and runs.
    let bytes_per_pixel = match picker.and_then(EditorImagePicker::protocol) {
        Some(EditorGraphicsProtocol::Kitty | EditorGraphicsProtocol::Iterm2) => 12,
        _ => 32,
    };
    let stored = pixels
        .checked_mul(bytes_per_pixel)?
        .checked_add(keys)?
        .checked_add(ENTRY_OVERHEAD as u64)?;
    Some((stored.try_into().ok()?, working.try_into().ok()?))
}

fn bounded_pixels(width: u64, height: u64) -> Option<u64> {
    let count = width.checked_mul(height)?;
    (count > 0 && count <= EDITOR_IMAGE_MAX_PIXELS).then_some(count)
}

fn canvas_preparation_cost(
    image: &TerminalImageFragment,
    size: Size,
    cell_size: (u16, u16),
) -> Option<(u64, u64)> {
    let source = bounded_pixels(u64::from(image.source[2]), u64::from(image.source[3]))?;
    let canvas_width = u64::from(image.area.width) * u64::from(image.cell_size[0]);
    let canvas_height = u64::from(image.area.height) * u64::from(image.cell_size[1]);
    let canvas = bounded_pixels(canvas_width, canvas_height)?;
    let crop_width = u64::from(size.width) * u64::from(image.cell_size[0]);
    let crop = bounded_pixels(
        crop_width,
        u64::from(size.height) * u64::from(image.cell_size[1]),
    )?;
    let target_height = u64::from(size.height) * u64::from(cell_size.1);
    let pixels = bounded_pixels(
        u64::from(size.width) * u64::from(cell_size.0),
        target_height,
    )?;
    let content_height =
        canvas_height.checked_sub(u64::from(image.padding[1]) + u64::from(image.padding[3]))?;
    // Triangle resizing allocates a floating-point row pass before the final pixels.
    let canvas_pass = bounded_pixels(u64::from(image.source[2]), content_height)?;
    let target_pass = bounded_pixels(crop_width, target_height)?;
    let working = source
        .checked_mul(4)?
        .checked_add(canvas.checked_mul(8)?)?
        .checked_add(crop.checked_mul(4)?)?
        .checked_add(pixels.checked_mul(8)?)?
        .checked_add(canvas_pass.checked_mul(16)?)?
        .checked_add(target_pass.checked_mul(16)?)?;
    Some((pixels, working))
}

struct NativeRaster {
    source: [u32; 4],
    output: [u32; 2],
}

fn native_raster(
    image: &TerminalImageFragment,
    crop: [u32; 4],
    cell_size: (u16, u16),
    protocol: EditorGraphicsProtocol,
) -> Option<NativeRaster> {
    if image.padding != [0; 4]
        || image.cell_size != [cell_size.0, cell_size.1]
        || !source_in_bounds(image, image.source)
    {
        return None;
    }
    let [x, y, width, height] = image.source;
    let [left, top, output_width, output_height] = crop;
    let (x, width) = scale_crop_axis(
        left,
        output_width,
        u32::from(image.area.width) * u32::from(cell_size.0),
        x,
        width,
    )?;
    let (y, height) = scale_crop_axis(
        top,
        output_height,
        u32::from(image.area.height) * u32::from(cell_size.1),
        y,
        height,
    )?;
    let mut output = [output_width, output_height];
    if matches!(
        protocol,
        EditorGraphicsProtocol::Iterm2 | EditorGraphicsProtocol::Kitty
    ) {
        // These protocols size placements in cells, so upscaling before transfer adds no detail.
        output = [output_width.min(width), output_height.min(height)];
    }
    Some(NativeRaster {
        source: [x, y, width, height],
        output,
    })
}

fn scale_crop_axis(
    offset: u32,
    length: u32,
    full_length: u32,
    start: u32,
    source_length: u32,
) -> Option<(u32, u32)> {
    let end = offset.checked_add(length)?;
    if length == 0 || end > full_length {
        return None;
    }
    let scale = |position| u64::from(position) * u64::from(source_length);
    let first = (scale(offset) / u64::from(full_length)) as u32;
    let last = scale(end).div_ceil(u64::from(full_length)) as u32;
    Some((start + first, last - first))
}

fn source_in_bounds(image: &TerminalImageFragment, [x, y, width, height]: [u32; 4]) -> bool {
    width > 0
        && height > 0
        && x.checked_add(width).is_some_and(|end| end <= image.width)
        && y.checked_add(height).is_some_and(|end| end <= image.height)
}

fn raster_background(cell: &Cell) -> [Color; 2] {
    let (foreground, background) = if cell.modifier.contains(Modifier::REVERSED) {
        (cell.bg, cell.fg)
    } else {
        (cell.fg, cell.bg)
    };
    match cell.symbol() {
        "▀" => [foreground, background],
        "▄" => [background, foreground],
        "█" => [foreground; 2],
        _ => [background; 2],
    }
}

fn image_canvas(image: &TerminalImageFragment) -> Option<RgbaImage> {
    let canvas_width = u32::from(image.area.width) * u32::from(image.cell_size[0]);
    let canvas_height = u32::from(image.area.height) * u32::from(image.cell_size[1]);
    if canvas_width == 0
        || canvas_height == 0
        || u64::from(canvas_width) * u64::from(canvas_height) > EDITOR_IMAGE_MAX_PIXELS
    {
        return None;
    }
    let [left, top, right, bottom] = image.padding.map(u32::from);
    let content_width = canvas_width.checked_sub(left.checked_add(right)?)?;
    let content_height = canvas_height.checked_sub(top.checked_add(bottom)?)?;
    if content_width == 0 || content_height == 0 {
        return None;
    }
    let cropped = DynamicImage::ImageRgba8(crop_image_source(image, image.source)?);
    let content = resize_rgba(cropped, content_width, content_height);
    let mut canvas = RgbaImage::new(canvas_width, canvas_height);
    image::imageops::overlay(&mut canvas, &content, i64::from(left), i64::from(top));
    Some(canvas)
}

fn crop_image_source(image: &TerminalImageFragment, source: [u32; 4]) -> Option<RgbaImage> {
    let pixels = bounded_pixels(u64::from(image.width), u64::from(image.height))?;
    if pixels.checked_mul(4)? != image.rgba.len() as u64 || !source_in_bounds(image, source) {
        return None;
    }
    let [x, y, width, height] = source;
    let pixels = if source == [0, 0, image.width, image.height] {
        image.rgba.to_vec()
    } else {
        let mut cropped = Vec::with_capacity(width as usize * height as usize * 4);
        for row in y..y + height {
            let start = (row as usize * image.width as usize + x as usize) * 4;
            cropped.extend_from_slice(&image.rgba[start..start + width as usize * 4]);
        }
        cropped
    };
    RgbaImage::from_raw(width, height, pixels)
}

fn prepare_image(
    image: &TerminalImageFragment,
    key: &ImageKey,
    canvas: &mut Option<Option<RgbaImage>>,
    bytes: usize,
    replacing: bool,
) -> Option<PreparedImage> {
    let native = key
        .backend
        .and_then(|protocol| native_raster(image, key.crop, key.cell_size, protocol));
    let tmux = key.tmux;
    let prepare_kitty = |rgba: &[u8], pixels| {
        let id = crate::editor_media::next_kitty_image_id();
        let (protocol, upload) = kitty::encode(rgba, pixels, key, id)?;
        let bytes = ENTRY_OVERHEAD + rgba.len() + upload.capacity();
        Some(PreparedImage {
            protocol,
            _rgba: image.rgba.clone(),
            kitty: Some((id, tmux)),
            kitty_upload: Some(upload),
            transparent_cells: Vec::new(),
            bytes,
            last_used: 0,
        })
    };
    if key.backend == Some(EditorGraphicsProtocol::Kitty)
        && native.as_ref().is_some_and(|native| {
            native.source == [0, 0, image.width, image.height]
                && native.output == [image.width, image.height]
                && image.rgba.len() as u64 == u64::from(image.width) * u64::from(image.height) * 4
        })
    {
        return prepare_kitty(&image.rgba, [image.width, image.height]);
    }

    let mut resized = if let Some(native) = native {
        let crop = crop_image_source(image, native.source)?;
        if [crop.width(), crop.height()] == native.output {
            crop
        } else {
            crate::editor_media::resize_preview_pixels(&crop, crop.dimensions(), native.output)?
        }
    } else {
        let target_width = u32::from(key.size.width).checked_mul(u32::from(key.cell_size.0))?;
        let target_height = u32::from(key.size.height).checked_mul(u32::from(key.cell_size.1))?;
        if key.backend.is_none()
            && image.padding == [0; 4]
            && key.size == image.area.as_size()
            && image.source == [0, 0, image.width, image.height]
            && image.rgba.len() as u64 == u64::from(image.width) * u64::from(image.height) * 4
            && image.rgba.chunks_exact(4).all(|pixel| pixel[3] == 255)
        {
            // A complete opaque viewport can be sampled directly for the cell fallback.
            crate::editor_media::resize_preview_pixels(
                &image.rgba,
                (image.width, image.height),
                [target_width, target_height],
            )?
        } else {
            let canvas = canvas.get_or_insert_with(|| image_canvas(image)).as_ref()?;
            let [x, y, width, height] = key.crop;
            let cropped = DynamicImage::ImageRgba8(
                image::imageops::crop_imm(canvas, x, y, width, height).to_image(),
            );
            resize_rgba(cropped, target_width, target_height)
        }
    };
    let mut transparent_cells = Vec::new();
    if key.backend.is_none() {
        let mut transparent =
            vec![true; usize::from(key.size.width) * usize::from(key.size.height)];
        for (x, y, pixel) in resized.enumerate_pixels_mut() {
            let column = x / u32::from(key.cell_size.0);
            let row = y / u32::from(key.cell_size.1);
            let index = row as usize * usize::from(key.size.width) + column as usize;
            transparent[index] &= pixel[3] == 0;
            let half = usize::from(
                y % u32::from(key.cell_size.1) >= u32::from(key.cell_size.1).div_ceil(2),
            );
            let (red, green, blue) =
                crate::theme::color_rgb(key.backgrounds[index][half]).unwrap_or((0, 0, 0));
            let mut background = Rgba([red, green, blue, 255]);
            background.blend(pixel);
            *pixel = background;
        }
        transparent_cells = transparent
            .into_iter()
            .enumerate()
            .filter_map(|(index, transparent)| {
                transparent.then_some((
                    (index % usize::from(key.size.width)) as u16,
                    (index / usize::from(key.size.width)) as u16,
                ))
            })
            .collect();
    }
    let resized = DynamicImage::ImageRgba8(resized);
    if key.backend == Some(EditorGraphicsProtocol::Kitty) {
        return prepare_kitty(resized.as_bytes(), [resized.width(), resized.height()]);
    }
    let encode = |image, size| {
        Some(match key.backend {
            Some(EditorGraphicsProtocol::Sixel) => {
                Protocol::Sixel(Sixel::new(image, size, tmux).ok()?)
            }
            Some(EditorGraphicsProtocol::Iterm2) => {
                Protocol::ITerm2(crate::editor_media::prepare_iterm2(image, size, tmux).ok()?)
            }
            None => Protocol::Halfblocks(Halfblocks::new(image, size).ok()?),
            Some(EditorGraphicsProtocol::Kitty) => unreachable!(),
        })
    };
    let (protocol, bytes) = if key.scrolling {
        let mut rows = Vec::with_capacity(usize::from(key.size.height));
        let mut stored = ENTRY_OVERHEAD + rows.capacity() * size_of::<Protocol>();
        for row in 0..u32::from(key.size.height) {
            let (top, height) =
                scale_crop_axis(row, 1, u32::from(key.size.height), 0, resized.height())?;
            let strip = resized.crop_imm(0, top, resized.width(), height);
            let row = encode(strip, Size::new(key.size.width, 1))?;
            stored += match &row {
                Protocol::ITerm2(iterm) => iterm.data.capacity(),
                Protocol::Sixel(sixel) => sixel.data.capacity(),
                _ => unreachable!(),
            };
            rows.push(row);
        }
        (PreparedProtocol::Rows(rows), stored)
    } else {
        let opaque_update = replacing
            && resized
                .as_bytes()
                .chunks_exact(4)
                .all(|pixel| pixel[3] == 255);
        let mut protocol = encode(resized, key.size)?;
        if opaque_update {
            // ratatui-image erases every row before sending pixels. Leave the old picture
            // visible during transfer and preserve any cursor controls around the packet.
            let (data, header) = match &mut protocol {
                Protocol::Sixel(image) => (&mut image.data, "\x1bP"),
                Protocol::ITerm2(image) => (&mut image.data, "\x1b]1337;"),
                _ => unreachable!(),
            };
            if let Some(clear) = data.find(&format!("\x1b[{}X", key.size.width))
                && let Some(length) = data[clear..].find(header)
            {
                data.drain(clear..clear + length);
            }
        }
        let stored = match &protocol {
            Protocol::ITerm2(iterm) => ENTRY_OVERHEAD + iterm.data.capacity(),
            Protocol::Sixel(sixel) => ENTRY_OVERHEAD + sixel.data.capacity(),
            _ => bytes,
        };
        (PreparedProtocol::Fixed(protocol), stored)
    };
    Some(PreparedImage {
        protocol,
        _rgba: image.rgba.clone(),
        kitty: None,
        kitty_upload: None,
        transparent_cells,
        bytes,
        last_used: 0,
    })
}

fn resize_rgba(image: DynamicImage, width: u32, height: u32) -> RgbaImage {
    if image.width() == width && image.height() == height {
        image.into_rgba8()
    } else {
        image
            .resize_exact(width, height, FilterType::Triangle)
            .into_rgba8()
    }
}

fn source_for_area(image: &TerminalImageFragment, area: Rect) -> Option<[u32; 4]> {
    if area.is_empty() || image.area.is_empty() || image.cell_size.contains(&0) {
        return None;
    }
    Some([
        u32::from(area.x.saturating_sub(image.area.x)) * u32::from(image.cell_size[0]),
        u32::from(area.y.saturating_sub(image.area.y)) * u32::from(image.cell_size[1]),
        u32::from(area.width) * u32::from(image.cell_size[0]),
        u32::from(area.height) * u32::from(image.cell_size[1]),
    ])
}

fn visible_pieces(
    image: &TerminalImageFragment,
    visible: Rect,
    terminal: &CommandLineTerminalSnapshot,
) -> Vec<Rect> {
    if visible.is_empty() {
        return Vec::new();
    }
    if image.z_index >= 0 {
        return vec![visible];
    }
    let mut pieces = Vec::new();
    for y in visible.y..visible.bottom() {
        let mut start = None;
        for x in visible.x..visible.right() {
            let text = terminal.cell(x, y).is_some_and(|cell| {
                cell.cursor
                    || cell.command_status.is_some()
                    || !cell.symbol.trim().is_empty()
                    || image.z_index < -(1 << 30)
                        && if cell.style.inverse {
                            cell.style.foreground != CommandLineColor::Default
                        } else {
                            cell.style.background != CommandLineColor::Default
                        }
            }) || x > 0
                && terminal
                    .cell(x - 1, y)
                    .is_some_and(|cell| ratatui::text::Span::raw(&cell.symbol).width() > 1);
            if !text {
                start.get_or_insert(x);
            } else if let Some(left) = start.take() {
                pieces.push(Rect::new(left, y, x - left, 1));
            }
        }
        if let Some(left) = start {
            pieces.push(Rect::new(left, y, visible.right() - left, 1));
        }
    }
    pieces
}

pub(crate) fn append_cleanup(output: &mut Vec<u8>, kitty: Option<(u32, bool)>) {
    if let Some((id, tmux)) = kitty {
        let mut command = String::new();
        let _ = write!(command, "\x1b_Ga=d,d=I,i={id}\x1b\\");
        if tmux {
            output.extend_from_slice(b"\x1bPtmux;");
            output.extend_from_slice(command.replace('\x1b', "\x1b\x1b").as_bytes());
            output.extend_from_slice(b"\x1b\\");
        } else {
            output.extend_from_slice(command.as_bytes());
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/terminal_images.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/terminal_image_batch.rs"]
mod batch_tests;
