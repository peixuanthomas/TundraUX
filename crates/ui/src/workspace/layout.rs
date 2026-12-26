use ratatui::layout::{Margin, Rect};
use workspace_protocol::{MIN_CONTENT_SIZE, SessionId, Size};

use crate::{MIN_SHELL_TERMINAL_HEIGHT, MIN_SHELL_TERMINAL_WIDTH};

use super::{WorkspaceTree, chrome::WorkspaceWindowControls};

const PANE_FRAME: u16 = 2;
pub(super) const PANE_GAP: u16 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WorkspaceSplitMode {
    #[default]
    LeftRight,
    TopBottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspacePaneLayout {
    pub id: SessionId,
    pub area: Rect,
    pub title: Option<Rect>,
    pub content: Rect,
    pub controls: WorkspaceWindowControls,
}

impl WorkspacePaneLayout {
    /// Special layers occupy the supplied region without a window frame.
    pub fn layer(id: SessionId, area: Rect) -> Self {
        Self {
            id,
            area,
            title: None,
            content: area,
            controls: WorkspaceWindowControls {
                minimize: Rect::default(),
                split: Rect::default(),
                close: Rect::default(),
            },
        }
    }

    /// Provides window controls and space for a resize notice while app rendering is blocked.
    pub fn for_blocked_window(id: SessionId, area: Rect) -> Option<Self> {
        (area.width >= WorkspaceWindowControls::MIN_WIDTH + PANE_FRAME && area.height > PANE_FRAME)
            .then(|| Self::new(id, area))
    }

    pub fn new(id: SessionId, area: Rect) -> Self {
        let content = area.inner(Margin::new(1, 1));
        let top = Rect::new(content.x, area.y, content.width, 1);
        let controls = WorkspaceWindowControls::new(top);
        let title = Rect::new(top.x, top.y, controls.minimize.x - top.x, 1);
        Self {
            id,
            area,
            title: Some(title),
            content,
            controls,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceLayout {
    pub available: Rect,
    pub capacity: usize,
    pub columns: usize,
    pub rows: usize,
    pub blocked: bool,
    pub size_needed: Size,
    pub(super) minimum: Size,
    pub panes: Vec<WorkspacePaneLayout>,
}

impl WorkspaceLayout {
    pub fn new(
        terminal: Rect,
        available: Rect,
        windows: &[(SessionId, Size)],
        visible: &[SessionId],
        focused: Option<SessionId>,
        tree: Option<&WorkspaceTree>,
    ) -> Self {
        let limits = Limits::new(terminal, available, windows);
        let mut result = Self {
            available,
            capacity: limits.capacity(),
            columns: limits.columns,
            rows: limits.rows,
            blocked: !limits.single_fits,
            size_needed: limits.size_needed,
            minimum: limits.minimum,
            panes: Vec::new(),
        };
        if result.blocked {
            return result;
        }
        if let Some(tree) = tree {
            // At most four leaves: examine stable subsets while retaining the focused app.
            for count in (1..=visible.len()).rev() {
                let mut found = None;
                for mask in 1u32..(1u32 << visible.len()) {
                    if mask.count_ones() as usize != count {
                        continue;
                    }
                    let ids = visible
                        .iter()
                        .enumerate()
                        .filter_map(|(i, id)| (mask & (1 << i) != 0).then_some(*id))
                        .collect::<Vec<_>>();
                    if focused.is_some_and(|id| visible.contains(&id) && !ids.contains(&id)) {
                        continue;
                    }
                    if let Some(candidate) = tree.retain(&ids)
                        && result.fits(&candidate)
                    {
                        found = Some(candidate);
                        break;
                    }
                }
                if let Some(tree) = found {
                    place(&tree, available, result.minimum, &mut result.panes);
                    break;
                }
            }
        }
        result
    }

    pub fn capacity(terminal: Rect, available: Rect, windows: &[(SessionId, Size)]) -> usize {
        Limits::new(terminal, available, windows).capacity()
    }

    pub fn fits(&self, tree: &WorkspaceTree) -> bool {
        let (columns, rows) = tree.dimensions();
        !self.blocked && columns <= self.columns && rows <= self.rows && columns * rows <= 4
    }

    pub fn can_split(&self, tree: &WorkspaceTree, id: SessionId, axis: WorkspaceSplitMode) -> bool {
        self.panes.iter().any(|pane| pane.id == id)
            && tree
                .with_split(id, SessionId(0), axis)
                .is_some_and(|next| self.fits(&next))
    }
}

/// Retain the proportion the user chose, even if the terminal temporarily shrinks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SplitSizes {
    pub(super) pair: Option<(u16, u16)>,
    pub(super) columns: Option<[u16; 3]>,
    pub(super) trailing: Option<(u16, u16)>,
}

impl SplitSizes {
    pub(super) fn retained(mut self, first: &WorkspaceTree, second: &WorkspaceTree) -> Self {
        if matches!(first, WorkspaceTree::Window(_)) || matches!(second, WorkspaceTree::Window(_)) {
            self.trailing = None;
        }
        if matches!(
            (first, second),
            (WorkspaceTree::Window(_), WorkspaceTree::Window(_))
        ) {
            self.columns = None;
        }
        self
    }
}

fn scale(part: u16, total: u16, available: u16) -> u16 {
    ((u32::from(part) * u32::from(available) + u32::from(total / 2)) / u32::from(total)) as u16
}

fn place(tree: &WorkspaceTree, area: Rect, minimum: Size, panes: &mut Vec<WorkspacePaneLayout>) {
    let (axis, first, second, sizes) = match tree {
        WorkspaceTree::Window(id) => {
            panes.push(WorkspacePaneLayout::new(*id, area));
            return;
        }
        WorkspaceTree::Split {
            axis,
            first,
            second,
            sizes,
        } => (*axis, first, second, sizes),
    };
    if tree.dimensions() == (3, 1) {
        let span = area.width - 2 * PANE_GAP;
        let min = minimum.width;
        let (left, right) = if let Some([a, b, c]) = sizes.columns {
            let total = a + b + c;
            let left = scale(a, total, span).clamp(min, span - 2 * min);
            (left, scale(c, total, span).clamp(min, span - left - min))
        } else {
            (span.div_ceil(3), span / 3)
        };
        let mut x = area.x;
        for (id, width) in tree
            .ids()
            .into_iter()
            .zip([left, span - left - right, right])
        {
            panes.push(WorkspacePaneLayout::new(id, Rect { x, width, ..area }));
            x = x.saturating_add(width + PANE_GAP);
        }
        return;
    }
    let (a, b) = axis.split(area, minimum, sizes.pair);
    place(first, a, minimum, panes);
    place(second, b, minimum, panes);
    // A grid can have two independent cuts across the outer split. Keep the slot order.
    if let Some(trailing) = sizes.trailing {
        let (a, b) = axis.split(area, minimum, Some(trailing));
        for (index, region) in [(1, a), (3, b)] {
            let pane = &mut panes[index];
            *pane = WorkspacePaneLayout::new(pane.id, axis.with_span(pane.area, region));
        }
    }
}

impl WorkspaceSplitMode {
    pub(super) fn span(self, rect: Rect) -> (u16, u16) {
        match self {
            Self::LeftRight => (rect.x, rect.right()),
            Self::TopBottom => (rect.y, rect.bottom()),
        }
    }

    pub(super) fn minimum(self, size: Size) -> u16 {
        match self {
            Self::LeftRight => size.width,
            Self::TopBottom => size.height,
        }
    }

    pub(super) fn with_span(self, area: Rect, source: Rect) -> Rect {
        match self {
            Self::LeftRight => Rect::new(source.x, area.y, source.width, area.height),
            Self::TopBottom => Rect::new(area.x, source.y, area.width, source.height),
        }
    }

    fn split(self, area: Rect, minimum: Size, share: Option<(u16, u16)>) -> (Rect, Rect) {
        let (start, end) = self.span(area);
        let span = end - start - PANE_GAP;
        let min = self.minimum(minimum);
        let first = share
            .map_or(span.div_ceil(2), |(part, total)| scale(part, total, span))
            .clamp(min, span - min);
        self.cut(area, start + first)
    }

    pub(super) fn cut(self, area: Rect, at: u16) -> (Rect, Rect) {
        let next = at + PANE_GAP;
        match self {
            Self::LeftRight => (
                Rect::new(area.x, area.y, at - area.x, area.height),
                Rect::new(next, area.y, area.right() - next, area.height),
            ),
            Self::TopBottom => (
                Rect::new(area.x, area.y, area.width, at - area.y),
                Rect::new(area.x, next, area.width, area.bottom() - next),
            ),
        }
    }
}

struct Limits {
    minimum: Size,
    size_needed: Size,
    single_fits: bool,
    rows: usize,
    columns: usize,
}

impl Limits {
    fn new(terminal: Rect, available: Rect, windows: &[(SessionId, Size)]) -> Self {
        let minimum = windows
            .iter()
            .fold(MIN_CONTENT_SIZE, |minimum, (_, size)| Size {
                width: minimum.width.max(size.width),
                height: minimum.height.max(size.height),
            });
        let framed = Size::new(
            minimum.width.saturating_add(PANE_FRAME),
            minimum.height.saturating_add(PANE_FRAME),
        );
        let size_needed = Size {
            width: framed
                .width
                .saturating_add(terminal.width.saturating_sub(available.width))
                .max(MIN_SHELL_TERMINAL_WIDTH),
            height: framed
                .height
                .saturating_add(terminal.height.saturating_sub(available.height))
                .max(MIN_SHELL_TERMINAL_HEIGHT),
        };
        let frame_width = usize::from(minimum.width) + usize::from(PANE_FRAME);
        let frame_height = usize::from(minimum.height) + usize::from(PANE_FRAME);
        let gap = usize::from(PANE_GAP);
        let rows = (usize::from(available.height) + gap) / (frame_height + gap);
        let columns = (usize::from(available.width) + gap) / (frame_width + gap);
        let (rows, columns) = (rows.min(2), columns.min(3));
        Self {
            size_needed,
            minimum: framed,
            single_fits: terminal.width >= MIN_SHELL_TERMINAL_WIDTH
                && terminal.height >= MIN_SHELL_TERMINAL_HEIGHT
                && usize::from(available.width) >= frame_width
                && usize::from(available.height) >= frame_height,
            rows,
            columns,
        }
    }

    fn capacity(&self) -> usize {
        if self.single_fits {
            (self.rows * self.columns).min(4)
        } else {
            0
        }
    }
}
