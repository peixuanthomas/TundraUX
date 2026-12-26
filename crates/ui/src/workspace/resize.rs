use ratatui::layout::Rect;
use workspace_protocol::SessionId;

use super::layout::PANE_GAP;
use super::{WorkspaceLayout, WorkspaceSplitMode as Axis, WorkspaceTree};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspaceDivider {
    pub area: Rect,
    axis: Axis,
    bounds: Rect,
    minimum: u16,
    snap: Option<u16>,
}

impl WorkspaceLayout {
    pub fn dividers(&self) -> Vec<WorkspaceDivider> {
        let mut dividers = Vec::new();
        if self.panes.len() < 2 {
            return dividers;
        }
        for axis in [Axis::LeftRight, Axis::TopBottom] {
            let cross = match axis {
                Axis::LeftRight => Axis::TopBottom,
                Axis::TopBottom => Axis::LeftRight,
            };
            for a in &self.panes {
                for b in &self.panes {
                    let (start, gap) = axis.span(a.area);
                    let (next, end) = axis.span(b.area);
                    if gap.checked_add(PANE_GAP) != Some(next) {
                        continue;
                    }
                    let (a0, a1) = cross.span(a.area);
                    let (b0, b1) = cross.span(b.area);
                    // Use the long edge of a T once. In a grid only equal edges may move together.
                    if a0 != b0 || (self.panes.len() == 4 && a1 != b1) {
                        continue;
                    }
                    let minimum = axis.minimum(self.minimum);
                    if end - start - PANE_GAP == 2 * minimum {
                        continue;
                    }
                    let bounds = a.area.union(b.area);
                    let area = match axis {
                        Axis::LeftRight => Rect::new(gap, bounds.y, PANE_GAP, bounds.height),
                        Axis::TopBottom => Rect::new(bounds.x, gap, bounds.width, PANE_GAP),
                    };
                    let snap = if self.panes.len() == 4 {
                        self.panes
                            .iter()
                            .find(|p| !p.area.intersects(bounds) && axis.span(p.area).0 == start)
                            .map(|p| axis.span(p.area).1)
                    } else {
                        None
                    };
                    dividers.push(WorkspaceDivider {
                        area,
                        axis,
                        bounds,
                        minimum,
                        snap,
                    });
                }
            }
        }
        dividers
    }
}

impl WorkspaceDivider {
    pub fn preview(self, layout: &WorkspaceLayout, point: (u16, u16)) -> Vec<(SessionId, Rect)> {
        let (start, end) = self.axis.span(self.bounds);
        let at = match self.axis {
            Axis::LeftRight => point.0,
            Axis::TopBottom => point.1,
        };
        let min = start + self.minimum;
        let max = end - PANE_GAP - self.minimum;
        // Keep an aligned divider movable even with only one free cell on each side.
        let origin = self.axis.span(self.area).0;
        let at = self
            .snap
            .filter(|&snap| {
                at.abs_diff(snap) <= 1 && at != origin && (snap != origin || max - min > 2)
            })
            .unwrap_or(at.clamp(min, max));
        let (first, second) = self.axis.cut(self.bounds, at);
        layout
            .panes
            .iter()
            .map(|pane| {
                let area = if pane.area.intersects(self.bounds) {
                    let leading = self.axis.span(pane.area).0 == start;
                    self.axis
                        .with_span(pane.area, if leading { first } else { second })
                } else {
                    pane.area
                };
                (pane.id, area)
            })
            .collect()
    }

    pub fn apply(self, layout: &WorkspaceLayout, point: (u16, u16), tree: &mut WorkspaceTree) {
        let preview = self.preview(layout, point);
        if preview
            .iter()
            .zip(&layout.panes)
            .any(|((_, area), pane)| *area != pane.area)
        {
            tree.save_sizes(&preview);
        }
    }
}

impl WorkspaceTree {
    fn save_sizes(&mut self, panes: &[(SessionId, Rect)]) {
        if panes.len() < 2 {
            return;
        }
        let Self::Split {
            axis,
            first,
            second,
            sizes,
        } = self
        else {
            return;
        };
        if let [(_, a), (_, b), (_, c)] = panes
            && a.y == b.y
            && b.y == c.y
        {
            sizes.columns = Some([a.width, b.width, c.width]);
            return;
        }
        // A small terminal can temporarily hide leaves on either side of this split.
        let first_ids = first.ids();
        let split = panes.partition_point(|(id, _)| first_ids.contains(id));
        let (left, right) = panes.split_at(split);
        // Drop any old grid offset when resizing a temporarily reduced layout.
        sizes.trailing = None;
        if let (Some((_, a)), Some((_, b))) = (left.first(), right.first()) {
            let (start, gap) = axis.span(*a);
            let total = axis.span(*b).1 - start - PANE_GAP;
            sizes.pair = Some((gap - start, total));
            if let [_, (_, trailing)] = left
                && right.len() == 2
            {
                let other = axis.span(*trailing).1;
                sizes.trailing = (other != gap).then_some((other - start, total));
            }
        }
        first.save_sizes(left);
        second.save_sizes(right);
    }
}

impl WorkspaceLayout {
    pub fn render_dividers(
        &self,
        frame: &mut ratatui::Frame<'_>,
        hovered: Option<(u16, u16)>,
        context: &crate::RenderContext,
    ) {
        if hovered.is_none() && !crate::automation::enabled() {
            return;
        }
        for (index, divider) in self.dividers().into_iter().enumerate() {
            if hovered.is_some_and(|point| divider.area.contains(point.into())) {
                frame.buffer_mut().set_style(
                    divider.area,
                    context.theme.filled_style(context.theme.accent),
                );
            }
            if crate::automation::enabled() {
                let label = match divider.axis {
                    Axis::LeftRight => i18n::tr!("ui-workspace-resize-width"),
                    Axis::TopBottom => i18n::tr!("ui-workspace-resize-height"),
                };
                crate::automation::control(
                    &format!("workspace.divider.{index}"),
                    "separator",
                    &label,
                    divider.area,
                    Default::default(),
                    &["drag"],
                );
            }
        }
    }
}

impl WorkspaceDivider {
    pub fn render_preview(
        self,
        frame: &mut ratatui::Frame<'_>,
        layout: &WorkspaceLayout,
        point: (u16, u16),
        context: &crate::RenderContext,
    ) {
        let theme = context.compatibility_theme();
        for (_, area) in self.preview(layout, point) {
            let mut block = theme.block().borders(ratatui::widgets::Borders::ALL);
            if area.intersects(self.bounds) {
                block = block.border_style(theme.border_style().fg(context.theme.accent));
            }
            frame.render_widget(block, area);
        }
    }
}
