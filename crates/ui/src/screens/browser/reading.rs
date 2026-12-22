use super::*;
use crate::TerminalImageFragment;

pub(super) const COLUMNS: u16 = 80;

pub(super) fn picture_size(image: &Frame, width: u16, cell: [u16; 2]) -> Size {
    let w = f64::from(image.width) / f64::from(cell[0].max(1));
    let h = f64::from(image.height) / f64::from(cell[1].max(1));
    let scale = (f64::from(width.min(COLUMNS)) / w).min(32.0 / h).min(1.0);
    Size::new((w * scale).ceil() as u16, (h * scale).ceil() as u16)
}

pub(super) fn space_lines(lines: Vec<BrowserLine>) -> Vec<BrowserLine> {
    let mut spaced = Vec::<BrowserLine>::with_capacity(lines.len() * 2);
    for line in lines {
        if line.picture.is_none() && line.text.trim().is_empty() {
            continue;
        }
        if let Some(previous) = spaced.last()
            && !matches!(line.picture, Some((_, 1..)))
        {
            // Keep visual spacing out of copied text and searches across soft wraps.
            spaced.push(BrowserLine {
                index: previous.index,
                wrapped: true,
                ..Default::default()
            });
        }
        spaced.push(line);
    }
    spaced
}

impl BrowserView {
    pub fn set_reading(&mut self, reading: bool, area: Rect) {
        self.reading = reading;
        self.frame = None;
        self.editing = None;
        self.selection = None;
        self.hover = None;
        self.pressed = None;
        self.focus = Control::Canvas;
        self.wrap_width = 0;
        let body = layout(area, self).body;
        self.reflow(body.width.saturating_sub(1));
        self.set_offset(self.scroll, body.height);
    }

    pub fn text_offset(&self, row: usize, width: u16) -> u16 {
        if self.reading
            && let Some(line) = self.lines.get(row)
        {
            let text = line.text.trim_start();
            let indent = width.saturating_sub(text.trim_end().width() as u16) / 2;
            return indent.saturating_sub(line.text[..line.text.len() - text.len()].width() as u16);
        }
        0
    }

    pub(super) fn reading_pictures(&self, body: Rect) -> Vec<TerminalImageFragment> {
        let mut pictures = Vec::new();
        for (y, line) in self
            .lines
            .iter()
            .skip(self.scroll)
            .take(body.height.into())
            .enumerate()
        {
            let Some((size, row)) = line.picture else {
                continue;
            };
            if y != 0 && row != 0 {
                continue;
            }
            let Some(image) = self.page.images.get(&self.page.items[line.index].url) else {
                continue;
            };
            if image.tab != self.page.tab {
                continue;
            }
            let height = (size.height - row).min(body.height - y as u16);
            let top = u32::from(row) * image.height / u32::from(size.height);
            let bottom = (u32::from(row + height) * image.height).div_ceil(u32::from(size.height));
            pictures.push(TerminalImageFragment {
                image_id: image.id,
                width: image.width,
                height: image.height,
                rgba: image.rgba.clone(),
                source: [0, top, image.width, bottom - top],
                padding: [0; 4],
                cell_size: self.cell,
                area: Rect::new(
                    body.width.saturating_sub(size.width) / 2,
                    y as u16,
                    size.width,
                    height,
                ),
                z_index: 0,
            });
        }
        pictures
    }
}
