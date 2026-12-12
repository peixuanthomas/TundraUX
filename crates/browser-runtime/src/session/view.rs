use super::{Reply, Session};
use crate::page::{self, TextPage};
use crate::{Event, Frame, Item, Kind, Page, Pointer};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(super) struct View {
    pub page: Page,
    width: u32,
    height: u32,
    zoom: u16,
    visible: bool,
    pub(super) graphics: bool,
    next_check: Instant,
    refresh: bool,
    text: Option<TextPage>,
    caret: Option<usize>,
    last_frame: Option<Frame>,
    held: Option<u64>,
    acknowledgements: Vec<u64>,
    capture_due: Instant,
    first_frame_due: Option<Instant>,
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
            graphics: false,
            next_check: Instant::now(),
            refresh: true,
            text: None,
            caret: None,
            last_frame: None,
            held: None,
            acknowledgements: Vec::new(),
            capture_due: Instant::now(),
            first_frame_due: None,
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
        self.pending_image = None;
        self.capture_due = Instant::now();
        self.first_frame_due = Some(self.capture_due + Duration::from_millis(250));
        self.held = None;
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
        graphics: bool,
        visible: bool,
    ) -> io::Result<()> {
        let visible = visible && width > 0 && height > 0;
        let scale = (1920.0 / f64::from(width))
            .min(1200.0 / f64::from(height))
            .min(1.0);
        let width = (f64::from(width) * scale).round().max(1.) as u32;
        let height = (f64::from(height) * scale).round().max(1.) as u32;
        let v = &self.view;
        if (v.width, v.height, v.graphics, v.visible) == (width, height, graphics, visible) {
            return Ok(());
        }
        self.stop_capture()?;
        self.view.width = width;
        self.view.height = height;
        self.view.visible = visible;
        self.view.graphics = graphics;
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

    pub(super) fn stop_capture(&mut self) -> io::Result<()> {
        if self.view.graphics && self.view.visible && self.tab(self.active).is_some() {
            if self.view.held.is_some() {
                self.send(self.active, "Input.dispatchMouseEvent",
                    json!({"type":"mouseReleased","x":-1,"y":-1,"button":"left","buttons":0,"clickCount":1}))?;
            }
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
        if self.view.graphics {
            self.send(self.active,"Page.startScreencast",json!({
                "format":"jpeg","quality":86,"maxWidth":self.view.width,"maxHeight":self.view.height
            }))?;
        }
        Ok(())
    }

    pub(super) fn sample(&mut self) -> io::Result<()> {
        if !self.view.visible || self.active == 0 {
            return Ok(());
        }
        if self.view.graphics && self.view.capture_due <= Instant::now() {
            while let Some(session) = self.view.acknowledgements.pop() {
                self.send(
                    self.active,
                    "Page.screencastFrameAck",
                    json!({"sessionId":session}),
                )?;
            }
            if let Some(bytes) = self.view.pending_image.take() {
                self.view.capture_due = Instant::now() + Duration::from_millis(85);
                self.decode_frame(&bytes)?;
            }
            // An unchanged compositor surface may never emit an initial screencast frame.
            if self.view.last_frame.is_none()
                && self
                    .view
                    .first_frame_due
                    .is_some_and(|date| date <= Instant::now())
            {
                self.view.first_frame_due = None;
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
            let script = if self.view.graphics {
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
            Reply::Screenshot => {
                if self.view.last_frame.is_none() && self.view.pending_image.is_none() {
                    self.decode_frame(page::text(&data["data"]))?;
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
                if self.view.graphics {
                    return Ok(());
                }
                self.view.caret = value["caret"].as_u64().map(|v| v as usize);
                if self.view.refresh || value["changes"] == true {
                    self.view.refresh = false;
                    self.request(
                        self.active,
                        "Accessibility.getFullAXTree",
                        json!({"depth":48}),
                        Reply::Tree,
                    )?;
                }
                return Ok(());
            }
            Reply::Tree => {
                let Some(tab) = self.tab(self.active) else {
                    return Ok(());
                };
                let text = TextPage::from_tree(data, tab.generation);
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
        self.events.push(Event::Error("PAGE_TRUNCATED".into()));
        if self.pending.values().any(|v| v.reply.is_visual()) {
            self.pending.retain(|_, v| !v.reply.is_visual());
            self.view.text = None;
            self.evaluate(
                "(document.body?.innerText || '').slice(0, 262144)",
                Reply::Excerpt,
            )?;
        }
        Ok(())
    }

    pub(super) fn screencast(&mut self, tab: u64, data: &Value) -> io::Result<()> {
        let Some(session) = data["sessionId"].as_u64() else {
            return Ok(());
        };
        if tab != self.active || !self.view.graphics || !self.view.visible {
            self.send(tab, "Page.screencastFrameAck", json!({"sessionId":session}))?;
            return Ok(());
        }
        // Acknowledge only at the display cadence. Chromium may already have several frames in flight.
        if self.view.acknowledgements.len() < 4 {
            self.view.acknowledgements.push(session);
        } else {
            self.send(tab, "Page.screencastFrameAck", json!({"sessionId":session}))?;
        }
        self.view.pending_image = Some(page::text(&data["data"]).into());
        Ok(())
    }

    fn decode_frame(&mut self, encoded: &str) -> io::Result<()> {
        let tab = self.active;
        let Ok(bytes) = STANDARD.decode(encoded) else {
            return Ok(());
        };
        let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes));
        decoder.set_format(image::ImageFormat::Jpeg);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(1920);
        limits.max_image_height = Some(1200);
        limits.max_alloc = Some(64 * 1024 * 1024);
        decoder.limits(limits);
        let Ok(decoded) = decoder.decode() else {
            self.events.push(Event::Error("FRAME_DECODE".into()));
            return Ok(());
        };
        let pixels = decoded.into_rgba8();
        let (width, height) = pixels.dimensions();
        // A screencast can be delivered at CSS resolution. Ignore stale frames on resize.
        let (css_width, css_height) = self.view.css_size();
        let fits = |w, h| width.abs_diff(w) <= 3 && height.abs_diff(h) <= 3;
        if !fits(self.view.width, self.view.height) && !fits(css_width, css_height) {
            return Ok(());
        }
        if self.view.last_frame.as_ref().is_some_and(|old| {
            old.width == width
                && old.height == height
                && old.rgba.as_ref() == pixels.as_raw().as_slice()
        }) {
            return Ok(());
        }
        let frame = Frame {
            id: self.next(),
            tab,
            width,
            height,
            rgba: Arc::from(pixels.into_raw()),
        };
        self.view.last_frame = Some(frame.clone());
        self.events
            .publish(self.tab(tab).unwrap().generation, Event::Frame(frame));
        Ok(())
    }

    pub(super) fn pointer(&mut self, id: u64, x: u32, y: u32, action: Pointer) -> io::Result<()> {
        let Some(frame) = &self.view.last_frame else {
            return Ok(());
        };
        let held = self.view.held;
        if (frame.id != id && held != Some(id)) || x >= frame.width || y >= frame.height {
            return Ok(());
        }
        let (width, height) = self.view.css_size();
        let x = f64::from(x) * f64::from(width) / f64::from(frame.width);
        let y = f64::from(y) * f64::from(height) / f64::from(frame.height);
        let data = match action {
            Pointer::Press => {
                self.view.held = Some(id);
                json!({"type":"mousePressed","x":x,"y":y,"button":"left","buttons":1,"clickCount":1})
            }
            Pointer::Drag if held.is_some() => {
                json!({"type":"mouseMoved","x":x,"y":y,"button":"left","buttons":1})
            }
            Pointer::Release if held.is_some() => {
                self.view.held = None;
                json!({"type":"mouseReleased","x":x,"y":y,"button":"left","buttons":0,"clickCount":1})
            }
            Pointer::Move => json!({"type":"mouseMoved","x":x,"y":y}),
            Pointer::Wheel { dx, dy } => {
                json!({"type":"mouseWheel","x":x,"y":y,"deltaX":dx,"deltaY":dy})
            }
            _ => return Ok(()),
        };
        self.send(self.active, "Input.dispatchMouseEvent", data)?;
        Ok(())
    }
}
