use super::{Reply, Session};
use crate::page::{self, TextPage};
use crate::{Event, Frame, Item, Kind, Page, Pointer, ViewMode};
use base64_simd::STANDARD;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zune_core::{colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::JpegDecoder;

const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 30);
const MAX_CAPTURE_STARTS: u8 = 4;
// Terminal encoding and transport can still be showing a preceding frame.
const POINTER_GRACE: Duration = Duration::from_millis(500);

struct PreviousFrame {
    id: u64,
    size: (u32, u32),
    replaced: Instant,
}

pub(super) struct View {
    pub page: Page,
    width: u32,
    height: u32,
    zoom: u16,
    visible: bool,
    pub(super) mode: ViewMode,
    jpeg_height: Option<u16>,
    next_check: Instant,
    refresh: bool,
    text: Option<TextPage>,
    caret: Option<usize>,
    last_frame: Option<Frame>,
    previous_frames: VecDeque<PreviousFrame>,
    held: Option<(u64, u8)>,
    pending_move: Option<(f64, f64)>,
    acknowledgements: Vec<u64>,
    start_attempts: u8,
    capture_due: Instant,
    snapshot_due: Option<Instant>,
    pending_image: Option<String>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            page: Page::default(),
            width: 1024,
            height: 720,
            zoom: 100,
            visible: true,
            mode: ViewMode::Text,
            jpeg_height: None,
            next_check: Instant::now(),
            refresh: true,
            text: None,
            caret: None,
            last_frame: None,
            previous_frames: VecDeque::new(),
            held: None,
            pending_move: None,
            acknowledgements: Vec::new(),
            start_attempts: 0,
            capture_due: Instant::now(),
            snapshot_due: None,
            pending_image: None,
        }
    }
}

impl View {
    pub(super) fn invalidate(&mut self) {
        self.refresh = true;
        self.next_check = Instant::now();
    }

    pub(super) fn reset_text(&mut self) {
        self.invalidate();
        self.text = None;
        self.caret = None;
    }

    pub(super) fn reset_frame(&mut self) {
        self.last_frame = None;
        self.previous_frames.clear();
        self.pending_image = None;
        self.start_attempts = self.start_attempts.min(1);
        self.capture_due = Instant::now();
        self.held = None;
        self.pending_move = None;
        self.await_paint();
    }

    pub(super) fn await_paint(&mut self) {
        // A load, fullscreen transition or hover can change the page without a new stream image.
        self.snapshot_due = Some(Instant::now() + Duration::from_millis(250));
    }

    fn replace_frame(&mut self, frame: Frame) {
        if let Some(old) = self.last_frame.replace(frame) {
            // A screenshot and a screencast can use different resolutions for the same viewport.
            self.previous_frames.retain(|f| {
                self.held.is_some_and(|(id, _)| id == f.id) || f.replaced.elapsed() <= POINTER_GRACE
            });
            self.previous_frames.push_back(PreviousFrame {
                id: old.id,
                size: (old.width, old.height),
                replaced: Instant::now(),
            });
        }
    }

    fn pointer_position(&self, id: u64, x: u32, y: u32) -> Option<(f64, f64)> {
        let frame = self.last_frame.as_ref()?;
        let (w, h) = if frame.id == id {
            (frame.width, frame.height)
        } else {
            self.previous_frames
                .iter()
                .find(|f| {
                    f.id == id
                        && (self.held.is_some_and(|(held, _)| held == id)
                            || f.replaced.elapsed() <= POINTER_GRACE)
                })?
                .size
        };
        let (width, height) = self.css_size();
        (x < w && y < h).then(|| {
            (
                f64::from(x) * f64::from(width) / f64::from(w),
                f64::from(y) * f64::from(height) / f64::from(h),
            )
        })
    }

    pub(super) fn streaming(&self) -> bool {
        self.visible
            && self.mode == ViewMode::Graphics
            && (self.pending_image.is_some() || self.capture_due.elapsed() < FRAME_INTERVAL)
    }

    fn capture_size(&self) -> (u32, u32) {
        let height = self.jpeg_height.map_or(self.height, u32::from).max(1);
        if height >= self.height {
            return (self.width, self.height);
        }
        let width = (self.width * height + self.height / 2) / self.height;
        (width.max(1), height)
    }

    fn css_size(&self) -> (u32, u32) {
        (
            (self.width * 100 / u32::from(self.zoom)).max(1),
            (self.height * 100 / u32::from(self.zoom)).max(1),
        )
    }
}

impl Session<'_> {
    pub(super) fn set_view(
        &mut self,
        width: u32,
        height: u32,
        mode: ViewMode,
        visible: bool,
        jpeg_height: Option<u16>,
    ) -> io::Result<()> {
        let visible = visible && width > 0 && height > 0;
        let (width, height) = crate::viewport_size(width, height);
        let v = &self.view;
        if (v.width, v.height, v.mode, v.visible, v.jpeg_height)
            == (width, height, mode, visible, jpeg_height)
        {
            return Ok(());
        }
        if (v.width, v.height, v.mode, v.visible) == (width, height, ViewMode::Graphics, true)
            && mode == ViewMode::Graphics
            && visible
            && v.jpeg_height.is_some()
            && jpeg_height.is_some()
        {
            // Keep the page layout, current pointer and last frame while changing stream size.
            let old = self.view.capture_size();
            self.view.jpeg_height = jpeg_height;
            if old != self.view.capture_size() {
                self.send(self.active, "Page.stopScreencast", json!({}))?;
                self.view.pending_image = None;
                self.view.acknowledgements.clear();
                self.view.await_paint();
                self.start_screencast()?;
            }
            return Ok(());
        }
        self.stop_capture()?;
        self.view.width = width;
        self.view.height = height;
        self.view.visible = visible;
        if self.view.mode != mode {
            self.view.page.images.clear();
        }
        self.view.mode = mode;
        self.view.jpeg_height = jpeg_height;
        self.setup_view()
    }

    pub(super) fn zoom(&mut self, percent: u16) -> io::Result<()> {
        let zoom = percent.clamp(25, 300);
        if self.view.zoom != zoom {
            self.stop_capture()?;
            self.view.zoom = zoom;
            self.setup_view()?;
        }
        Ok(())
    }

    pub(super) fn cancel_pointer(&mut self) -> io::Result<()> {
        self.view.pending_move = None;
        if let Some((_, count)) = self.view.held.take()
            && self.tab(self.active).is_some()
        {
            self.send(self.active, "Input.dispatchMouseEvent",
                json!({"type":"mouseReleased","x":-1,"y":-1,"button":"left","buttons":0,"clickCount":count}))?;
        }
        Ok(())
    }

    pub(super) fn stop_capture(&mut self) -> io::Result<()> {
        if self.view.mode == ViewMode::Graphics
            && self.view.visible
            && self.tab(self.active).is_some()
        {
            self.cancel_pointer()?;
            self.send(self.active, "Page.stopScreencast", json!({}))?;
        }
        self.view.acknowledgements.clear();
        self.view.reset_frame();
        Ok(())
    }

    pub(super) fn setup_view(&mut self) -> io::Result<()> {
        self.pending.retain(|_, v| !v.reply.is_visual());
        self.view.reset_text();
        if !self.view.visible {
            return Ok(());
        }
        let (width, height) = self.view.css_size();
        self.send(
            self.active,
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width":width,"height":height,"deviceScaleFactor":f64::from(self.view.zoom)/100.0,
                "mobile":false
            }),
        )?;
        if self.view.mode == ViewMode::Graphics {
            self.view.start_attempts = 0;
            self.start_screencast()?;
        }
        Ok(())
    }

    fn start_screencast(&mut self) -> io::Result<()> {
        self.view.start_attempts += 1;
        let (width, height) = self.view.capture_size();
        self.request(
            self.active,
            "Page.startScreencast",
            json!({
                "format":"jpeg","quality":86,"maxWidth":width,"maxHeight":height
            }),
            Reply::StartScreencast,
        )
    }

    pub(super) fn sample(&mut self) -> io::Result<()> {
        if !self.view.visible || self.active == 0 {
            return Ok(());
        }
        if self.view.mode == ViewMode::Graphics
            && self.view.capture_due <= Instant::now()
            && !self
                .pending
                .values()
                .any(|v| matches!(v.reply, Reply::Screenshot))
        {
            while let Some(session) = self.view.acknowledgements.pop() {
                self.send(
                    self.active,
                    "Page.screencastFrameAck",
                    json!({"sessionId":session}),
                )?;
            }
            // Some headless windows stream a cropped surface even after the CSS viewport changes.
            let cropped = self.view.pending_image.take().is_some_and(|bytes| {
                let now = Instant::now();
                let next = self.view.capture_due + FRAME_INTERVAL;
                self.view.capture_due = if next > now {
                    next
                } else {
                    now + FRAME_INTERVAL
                };
                let valid = self.decode_frame(&bytes);
                if valid && self.view.capture_size().1 < self.view.height {
                    // When motion stops, replace the scaled stream with a single sharp still.
                    self.view.snapshot_due = Some(now + Duration::from_millis(400));
                }
                !valid
            });
            let missing = self
                .view
                .snapshot_due
                .is_some_and(|date| date <= Instant::now());
            if cropped || missing {
                self.view.snapshot_due = None;
                self.request(
                    self.active,
                    "Page.captureScreenshot",
                    json!({
                        "format":"jpeg", "quality":86, "captureBeyondViewport":false
                    }),
                    Reply::Screenshot,
                )?;
            }
        }
        if self.view.next_check <= Instant::now()
            && self
                .tab(self.active)
                .is_some_and(|v| v.world.is_some() && v.dialog.is_none())
            && !self.pending.values().any(|v| v.reply.is_visual())
        {
            self.view.next_check = Instant::now() + Duration::from_millis(350);
            let script = if self.view.mode == ViewMode::Graphics {
                "({title:document.title.slice(0,1024)})"
            } else {
                page::OBSERVE
            };
            self.evaluate(script, Reply::Changes)?;
        }
        Ok(())
    }

    pub(super) fn view_reply(&mut self, reply: Reply, data: &Value) -> io::Result<()> {
        match reply {
            Reply::PointerMoved => {
                if let Some((x, y)) = self.view.pending_move.take() {
                    self.move_pointer(x, y)?;
                } else {
                    self.view.await_paint();
                }
                return Ok(());
            }
            Reply::StartScreencast => {
                if data.is_object() {
                    self.view.start_attempts = 0;
                } else if self.view.start_attempts < MAX_CAPTURE_STARTS {
                    self.view.await_paint();
                }
                return Ok(());
            }
            Reply::Screenshot => {
                if !self.decode_frame(page::text(&data["data"])) {
                    self.events.push(Event::Error("FRAME_DECODE".into()));
                }
                // Chromium can reject the start while attaching a new renderer.
                // The fallback screenshot gives it time to become active before retrying.
                if (1..MAX_CAPTURE_STARTS).contains(&self.view.start_attempts) {
                    self.start_screencast()?;
                }
                return Ok(());
            }
            Reply::Excerpt => {
                let Some(tab) = self.tab(self.active) else {
                    return Ok(());
                };
                let generation = tab.generation;
                let content = page::text(&data["result"]["value"]);
                self.view.page.items = content
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .take(2048)
                    .enumerate()
                    .map(|(n, s)| Item {
                        id: generation << 32 | n as u64,
                        text: page::clean(s, 8192),
                        kind: Kind::Text,
                        value: String::new(),
                        url: String::new(),
                        disabled: true,
                    })
                    .collect();
                self.view.page.images.clear();
                self.view.page.focused = None;
                self.view.page.caret = None;
                self.publish_page();
                return Ok(());
            }
            Reply::Changes => {
                let value = &data["result"]["value"];
                let title = page::clean(page::text(&value["title"]), 1024);
                if !title.is_empty()
                    && let Some(tab) = self.tab_mut(self.active)
                    && title != tab.info.title
                {
                    tab.info.title = title;
                    self.publish_tabs();
                }
                if self.view.mode == ViewMode::Graphics {
                    return Ok(());
                }
                self.view.caret = value["caret"]
                    .as_u64()
                    .filter(|_| self.view.mode == ViewMode::Text)
                    .map(|v| v as usize);
                if self.view.refresh || value["changes"] == true {
                    self.view.refresh = false;
                    // Client-rendered pages can nest the whole timeline below dozens of containers.
                    self.request(
                        self.active,
                        "Accessibility.getFullAXTree",
                        json!({}),
                        Reply::Tree,
                    )?;
                }
                return Ok(());
            }
            Reply::Tree => {
                let Some(tab) = self.tab(self.active) else {
                    return Ok(());
                };
                let text = TextPage::from_tree(data, tab.generation, self.view.mode);
                if text.items.is_empty() && self.view.mode == ViewMode::Text {
                    return self.text_excerpt();
                }
                if self.view.mode == (ViewMode::Reading { images: true }) {
                    self.reading_images(&text.items)?;
                }
                for &index in &text.describe {
                    let item = &text.items[index];
                    let depth = if matches!(item.kind, crate::Kind::Select(_)) {
                        3
                    } else {
                        0
                    };
                    self.request(
                        self.active,
                        "DOM.describeNode",
                        json!({
                            "backendNodeId":item.id as u32,"depth":depth
                        }),
                        Reply::Element(index),
                    )?;
                }
                self.view.text = Some(text);
            }
            Reply::Image(url) => {
                if data["base64Encoded"] == true
                    && self.read_image(url, page::text(&data["content"])).is_some()
                {
                    self.publish_page();
                }
                return Ok(());
            }
            Reply::Element(index) => {
                if let Some(text) = self.view.text.as_mut() {
                    text.describe(index, &data["node"]);
                }
            }
            _ => return Ok(()),
        }
        if self
            .pending
            .values()
            .any(|v| matches!(v.reply, Reply::Element(_)))
        {
            return Ok(());
        }
        let Some(text) = self.view.text.take() else {
            return Ok(());
        };
        let page = &mut self.view.page;
        if page.items != text.items || page.focused != text.focused || page.caret != self.view.caret
        {
            page.items = text.items;
            page.focused = text.focused;
            page.caret = self.view.caret;
            self.publish_page();
            if text.truncated {
                self.events.push(Event::Error("PAGE_TRUNCATED".into()));
            }
        }
        Ok(())
    }

    pub(super) fn excerpt(&mut self) -> io::Result<()> {
        if self
            .pending
            .values()
            .any(|v| matches!(v.reply, Reply::Image(_)))
        {
            self.pending
                .retain(|_, v| !matches!(v.reply, Reply::Image(_)));
            return Ok(());
        }
        self.events.push(Event::Error("PAGE_TRUNCATED".into()));
        if self.pending.values().any(|v| v.reply.is_visual()) {
            self.pending.retain(|_, v| !v.reply.is_visual());
            self.text_excerpt()?;
        }
        Ok(())
    }

    fn text_excerpt(&mut self) -> io::Result<()> {
        self.view.text = None;
        let script = if matches!(self.view.mode, ViewMode::Reading { .. }) {
            page::READING_EXCERPT
        } else {
            "(document.body?.innerText || '').slice(0, 262144)"
        };
        self.evaluate(script, Reply::Excerpt)
    }

    pub(super) fn screencast(&mut self, tab: u64, data: &Value) -> io::Result<()> {
        let Some(session) = data["sessionId"].as_u64() else {
            return Ok(());
        };
        if tab != self.active || self.view.mode != ViewMode::Graphics || !self.view.visible {
            self.send(tab, "Page.screencastFrameAck", json!({"sessionId":session}))?;
            return Ok(());
        }
        // Acknowledge only at the display cadence. Chromium may already have several frames in flight.
        self.view.start_attempts = 0;
        if self.view.acknowledgements.len() < 4 {
            self.view.acknowledgements.push(session);
        } else {
            self.send(tab, "Page.screencastFrameAck", json!({"sessionId":session}))?;
        }
        self.view.pending_image = Some(page::text(&data["data"]).into());
        Ok(())
    }

    fn decode_frame(&mut self, encoded: &str) -> bool {
        let tab = self.active;
        let Ok(bytes) = STANDARD.decode_to_vec(encoded.as_bytes()) else {
            return false;
        };
        let options = DecoderOptions::default()
            .set_max_width(1920)
            .set_max_height(1200)
            .jpeg_set_out_colorspace(ColorSpace::RGBA);
        let mut decoder = JpegDecoder::new_with_options(std::io::Cursor::new(&bytes), options);
        if decoder.decode_headers().is_err() {
            return false;
        }
        let Some((width, height)) = decoder.dimensions() else {
            return false;
        };
        let (width, height) = (width as u32, height as u32);
        // A screencast can be delivered at CSS resolution. Ignore stale frames on resize.
        let (css_width, css_height) = self.view.css_size();
        let fits = |w, h| width.abs_diff(w) <= 3 && height.abs_diff(h) <= 3;
        let (stream_width, stream_height) = self.view.capture_size();
        if !fits(self.view.width, self.view.height)
            && !fits(css_width, css_height)
            && !fits(stream_width, stream_height)
        {
            return false;
        }
        let (pixels, jpeg) = if self.view.jpeg_height.is_some() {
            if !bytes.ends_with(&[0xff, 0xd9]) {
                return false;
            }
            (Vec::new(), Some(Arc::<[u8]>::from(bytes)))
        } else {
            let Ok(pixels) = decoder.decode() else {
                return false;
            };
            if pixels.len() != (width * height * 4) as usize {
                return false;
            }
            (pixels, None)
        };
        self.view.snapshot_due = None;
        if self.view.last_frame.as_ref().is_some_and(|old| {
            old.width == width
                && old.height == height
                && old.jpeg == jpeg
                && old.rgba.as_ref() == pixels.as_slice()
        }) {
            return true;
        }
        let frame = Frame {
            id: self.next(),
            tab,
            width,
            height,
            rgba: Arc::from(pixels),
            jpeg,
        };
        self.view.replace_frame(frame.clone());
        self.events
            .publish(self.tab(tab).unwrap().generation, Event::Frame(frame));
        true
    }

    fn move_pointer(&mut self, x: f64, y: f64) -> io::Result<()> {
        self.request(
            self.active,
            "Input.dispatchMouseEvent",
            json!({"type":"mouseMoved","x":x,"y":y}),
            Reply::PointerMoved,
        )
    }

    pub(super) fn pointer(&mut self, id: u64, x: u32, y: u32, action: Pointer) -> io::Result<()> {
        let Some((x, y)) = self.view.pointer_position(id, x, y) else {
            return Ok(());
        };
        self.view.pending_move = None;
        let data = match action {
            Pointer::Press | Pointer::DoublePress => {
                let count = if action == Pointer::DoublePress { 2 } else { 1 };
                self.view.held = Some((id, count));
                json!({"type":"mousePressed","x":x,"y":y,"button":"left","buttons":1,"clickCount":count})
            }
            Pointer::Drag if self.view.held.is_some() => {
                json!({"type":"mouseMoved","x":x,"y":y,"button":"left","buttons":1})
            }
            Pointer::Release => {
                let Some((_, count)) = self.view.held.take() else {
                    return Ok(());
                };
                json!({"type":"mouseReleased","x":x,"y":y,"button":"left","buttons":0,"clickCount":count})
            }
            Pointer::Move => {
                // Chromium can merge an entire burst into one event with zero movement.
                if self
                    .pending
                    .values()
                    .any(|p| p.tab == self.active && matches!(p.reply, Reply::PointerMoved))
                {
                    self.view.pending_move = Some((x, y));
                    return Ok(());
                }
                return self.move_pointer(x, y);
            }
            Pointer::Wheel { dx, dy } => {
                json!({"type":"mouseWheel","x":x,"y":y,"deltaX":dx,"deltaY":dy})
            }
            _ => return Ok(()),
        };
        if matches!(action, Pointer::Release) {
            return self.request(
                self.active,
                "Input.dispatchMouseEvent",
                data,
                Reply::InputDispatched,
            );
        }
        self.send(self.active, "Input.dispatchMouseEvent", data)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_capture_keeps_the_css_viewport_and_scales_pointer_coordinates() {
        let mut view = View {
            width: 1600,
            height: 960,
            jpeg_height: Some(720),
            ..View::default()
        };
        assert_eq!(view.capture_size(), (1200, 720));
        assert_eq!(view.css_size(), (1600, 960));
        view.replace_frame(Frame {
            id: 1,
            tab: 1,
            width: 1200,
            height: 720,
            rgba: Arc::from([]),
            jpeg: Some(Arc::from([1])),
        });
        assert_eq!(view.pointer_position(1, 600, 360), Some((800., 480.)));
        view.jpeg_height = None;
        assert_eq!(view.capture_size(), (1600, 960));
    }

    #[test]
    fn zoomed_input_uses_the_displayed_frame_size_until_the_view_changes() {
        let mut view = View {
            width: 800,
            height: 480,
            zoom: 125,
            ..View::default()
        };
        let frame = |id, width, height| Frame {
            id,
            tab: 1,
            width,
            height,
            rgba: Arc::from([]),
            jpeg: None,
        };
        view.replace_frame(frame(1, 800, 480));
        view.replace_frame(frame(2, 640, 384));
        assert_eq!(view.pointer_position(1, 750, 150), Some((600.0, 120.0)));
        assert_eq!(view.pointer_position(2, 600, 120), Some((600.0, 120.0)));
        assert_eq!(view.pointer_position(2, 750, 150), None);
        view.previous_frames[0].replaced -= POINTER_GRACE + Duration::from_millis(1);
        assert_eq!(view.pointer_position(1, 750, 150), None);
        view.held = Some((1, 1));
        view.replace_frame(frame(3, 640, 384));
        assert_eq!(view.pointer_position(1, 750, 150), Some((600.0, 120.0)));
        view.reset_frame();
        assert_eq!(view.pointer_position(1, 750, 150), None);
        assert_eq!(view.pointer_position(3, 600, 120), None);
    }
}
