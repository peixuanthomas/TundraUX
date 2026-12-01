use super::*;
use app::background::Latest;
use std::sync::atomic::Ordering;
use ui::{EncodedWorkspaceImage, TerminalImageCache, WorkspaceImageRequest};

const MAX_BATCH_IMAGES: usize = 32;

impl Workspace {
    pub(in crate::session) fn image_scroll(
        &self,
    ) -> Option<(SessionId, workspace_protocol::ImageScroll)> {
        let pane = self
            .layout
            .panes
            .iter()
            .find(|pane| Some(pane.id) == self.selection.focused())?;
        // Terminal scrolling moves whole rows, including any pane alongside this one.
        if pane.content.width.checked_add(2)? != self.width || self.has_overlay() {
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
        let mut completed = if took_result || (!self.requests.is_empty() && !self.encoding.busy()) {
            let mut encoded = encoded.unwrap_or_default().into_iter();
            std::mem::take(&mut self.requests)
                .into_iter()
                .map(|request| (request, encoded.next().unwrap_or_default()))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mut current_visible = false;
        let mut candidates = Vec::new();
        let check_after_retiring = self.cache.render_workspace_with(
            frame,
            area,
            images,
            picker,
            background,
            Some(&mut |request| {
                if let Some((_, image)) = completed.iter_mut().find(|(job, _)| job == request) {
                    return Some(std::mem::take(image));
                }
                if self.requests.contains(request) {
                    current_visible = true;
                } else if !current_visible {
                    candidates.push(request.clone());
                }
                None
            }),
        );
        drop(completed);
        if current_visible {
            return;
        }
        if !self.requests.is_empty() {
            self.requests.clear();
            self.encoding.cancel();
        }
        let had_candidates = !candidates.is_empty();
        let next = self
            .cache
            .workspace_image_batch(candidates, MAX_BATCH_IMAGES);
        let check_budget =
            next.is_empty() && (check_after_retiring || took_result && had_candidates);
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
#[path = "../../../tests/unit/session/workspace_image_latency.rs"]
mod latency_tests;
