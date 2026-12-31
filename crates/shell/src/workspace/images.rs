use super::*;
use platform::task_events::Latest;
use std::sync::atomic::Ordering;
use ui::{EncodedWorkspaceImage, TerminalImageCache, WorkspaceImageRequest};

const MAX_BATCH_IMAGES: usize = 32;

#[derive(Default)]
pub(super) struct MediaSize {
    level: usize,
    slow: u8,
    fast: u8,
}

impl MediaSize {
    pub(super) fn observe(&mut self, height: u16, output_us: u64) -> Option<u16> {
        // Reserve part of the 33 ms frame interval for capture and drawing.
        self.slow = if output_us > 25_000 {
            self.slow.saturating_add(1)
        } else {
            self.slow.saturating_sub(1)
        };
        self.fast = if output_us < 10_000 {
            self.fast.saturating_add(1)
        } else {
            0
        };
        if self.slow >= 8 {
            self.slow = 0;
            let ceiling = height.min(MEDIA_HEIGHTS[self.level]);
            self.level = MEDIA_HEIGHTS.iter().position(|&h| h < ceiling)?;
        } else if self.fast >= 120 && self.level > 0 {
            self.fast = 0;
            self.level -= 1;
        } else {
            return None;
        }
        Some(MEDIA_HEIGHTS[self.level])
    }
}

#[test]
fn media_size_ignores_spikes_and_recovers_gradually() {
    let mut size = MediaSize::default();
    assert_eq!(size.observe(830, 60_000), None);
    assert_eq!(size.observe(830, 8_000), None);
    for _ in 0..7 {
        assert_eq!(size.observe(830, 30_000), None);
    }
    assert_eq!(
        size.observe(830, 30_000),
        Some(if cfg!(windows) { 404 } else { 720 })
    );
    for _ in 0..119 {
        assert_eq!(size.observe(830, 8_000), None);
    }
    assert_eq!(
        size.observe(830, 8_000),
        Some(if cfg!(windows) { 540 } else { 900 })
    );
}

impl Workspace {
    pub(in crate::session) fn image_scroll(
        &self,
    ) -> Option<(SessionId, workspace_protocol::ImageScroll)> {
        let pane = self
            .layout
            .panes
            .iter()
            .find(|pane| Some(pane.id) == self.foreground())?;
        // Terminal scrolling moves whole rows, including any pane alongside this one.
        if pane.content.width.checked_add(2)? != self.width
            || self.has_overlay()
            || self.window_motion.is_some()
            || self.dragged_divider().is_some()
        {
            return None;
        }
        let frame = self.windows.get(&pane.id)?.frame.as_ref()?;
        let mut scroll = frame.image_scroll?;
        let bottom = scroll.top.checked_add(scroll.height)?;
        if frame.layout != self.generation
            || frame.modal
            || frame.size != Size::new(pane.content.width, pane.content.height)
            || bottom > pane.content.height
            || frame.images.iter().any(|image| {
                image.rows.is_none()
                    && image.area.y < bottom
                    && image.area.y.saturating_add(image.area.height) > scroll.top
            })
            || frame.headings.iter().any(|heading| {
                let end = heading.area.y.saturating_add(heading.area.height);
                [scroll.top, bottom]
                    .into_iter()
                    .any(|edge| heading.area.y < edge && edge < end)
            })
        {
            return None;
        }
        scroll.top = scroll.top.checked_add(pane.content.y)?;
        Some((pane.id, scroll))
    }
}

#[derive(Default)]
pub(in crate::session) struct PaneImages {
    pub(in crate::session) cache: TerminalImageCache,
    pub(in crate::session) kitty_uploads: Vec<String>,
    requests: Vec<WorkspaceImageRequest>,
    encoding: Latest<Vec<EncodedWorkspaceImage>>,
    redraw_when_idle: bool,
}

impl PaneImages {
    pub(in crate::session) fn ready(&self) -> bool {
        if self.requests.is_empty() {
            self.redraw_when_idle && !self.encoding.busy()
        } else {
            self.encoding.ready() || !self.encoding.busy()
        }
    }

    pub(super) fn render(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        images: &[workspace_protocol::Image],
        picker: &ui::EditorImagePicker,
        background: ratatui::style::Color,
        group: Option<&ManagedTaskGroup>,
    ) {
        let Some(group) = group else {
            self.cache.render_workspace(frame, area, images, picker);
            return;
        };
        let encoded = self.encoding.take();
        let took_result = encoded.is_some();
        if took_result || (!self.requests.is_empty() && !self.encoding.busy()) {
            let mut encoded = encoded.unwrap_or_default().into_iter();
            for request in self.requests.drain(..) {
                self.kitty_uploads.extend(
                    self.cache
                        .finish_workspace_image(request, encoded.next().unwrap_or_default()),
                );
            }
        }
        let mut current_visible = false;
        let mut candidates = Vec::new();
        let check_after_retiring = self.cache.render_workspace_with(
            frame,
            area,
            images,
            picker,
            background,
            Some(&mut |request| {
                if self.requests.iter().any(|job| job.serves(request)) {
                    current_visible = true;
                } else if !current_visible {
                    candidates.push(request.clone());
                }
                None
            }),
        );
        if current_visible {
            return;
        }
        if !self.requests.is_empty() {
            self.requests.clear();
            self.encoding.cancel();
        }
        let next = self
            .cache
            .workspace_image_batch(candidates, MAX_BATCH_IMAGES);
        let check_budget = next.is_empty() && check_after_retiring;
        if check_budget {
            platform::task_events::notify();
        }
        // Cancelled work can still be inside an encoder with its scratch space allocated.
        self.redraw_when_idle =
            check_budget || (!next.is_empty() && !took_result && self.encoding.busy());
        if self.redraw_when_idle || next.is_empty() {
            return;
        }
        let work = next.clone();
        self.requests = next;
        if self
            .encoding
            .submit_in(group, move |cancelled| {
                work.iter()
                    .take_while(|_| !cancelled.load(Ordering::Acquire))
                    .map(WorkspaceImageRequest::encode)
                    .collect()
            })
            .is_err()
        {
            platform::task_events::notify();
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/session/workspace_image_latency.rs"]
mod latency_tests;
