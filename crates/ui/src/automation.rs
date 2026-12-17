//! Optional, per-frame UI metadata collected by the same code that paints controls.

use std::cell::RefCell;

use ratatui::buffer::{Buffer, CellWidth};
use ratatui::layout::Rect;
pub use shell_control::{Node, Snapshot};

thread_local! {
    static CAPTURE: RefCell<Option<Collector>> = const { RefCell::new(None) };
}

struct Collector {
    bounds: Rect,
    page: String,
    nodes: Vec<Node>,
    parent: String,
    blocked: bool,
    transform: Projection,
    masks: Vec<Rect>,
}

#[derive(Clone, Copy)]
struct Projection {
    x: i32,
    y: i32,
    clip: Rect,
}

impl Projection {
    fn apply(self, rect: Rect) -> Rect {
        let x = i32::from(rect.x) + self.x;
        let y = i32::from(rect.y) + self.y;
        let left = x.max(i32::from(self.clip.x));
        let top = y.max(i32::from(self.clip.y));
        let right = (x + i32::from(rect.width)).min(i32::from(self.clip.right()));
        let bottom = (y + i32::from(rect.height)).min(i32::from(self.clip.bottom()));
        Rect::new(
            left.max(0) as u16,
            top.max(0) as u16,
            (right - left).max(0) as u16,
            (bottom - top).max(0) as u16,
        )
    }
}

/// Starts collection only for frames the host intends to export.
pub struct FrameCapture;

impl FrameCapture {
    pub fn begin(bounds: Rect, page: impl Into<String>) -> Self {
        let page = page.into();
        let mut root = node("screen", "screen", &page, bounds);
        root.actionable = false;
        CAPTURE.with_borrow_mut(|capture| {
            *capture = Some(Collector {
                bounds,
                page,
                nodes: vec![root],
                parent: "screen".into(),
                blocked: false,
                transform: Projection {
                    x: 0,
                    y: 0,
                    clip: bounds,
                },
                masks: Vec::new(),
            });
        });
        Self
    }

    /// Changes the compositor layer. Blocked layers retain their visible controls.
    pub fn set_group(&self, id: &str, role: &str, area: Rect, blocked: bool) {
        CAPTURE.with_borrow_mut(|capture| {
            let Some(capture) = capture else { return };
            let mut group = node(id, role, "", area.intersection(capture.bounds));
            group.parent = Some("screen".into());
            group.actionable = false;
            capture.nodes.push(group);
            capture.parent = id.into();
            capture.blocked = blocked;
            capture.transform = Projection {
                x: 0,
                y: 0,
                clip: capture.bounds,
            };
        });
    }

    /// Uses the final painted buffer. The host supplies session and frame numbers.
    pub fn finish(self, buffer: &Buffer) -> Snapshot {
        self.finish_capture(Some(buffer))
    }

    /// AppHost sends control geometry with its cells. Shell reads text from the composed frame.
    pub fn finish_controls(self) -> Snapshot {
        self.finish_capture(None)
    }

    pub fn has_sensitive_regions(&self) -> bool {
        CAPTURE.with_borrow(|capture| {
            capture
                .as_ref()
                .is_some_and(|capture| !capture.masks.is_empty())
        })
    }

    /// Transfers automation-only masks to the host when exporting worker controls without text.
    pub fn take_masks(&self) -> Vec<Rect> {
        CAPTURE.with_borrow_mut(|capture| {
            capture
                .as_mut()
                .map_or_else(Vec::new, |capture| std::mem::take(&mut capture.masks))
        })
    }

    fn finish_capture(self, buffer: Option<&Buffer>) -> Snapshot {
        let mut capture = CAPTURE
            .with_borrow_mut(Option::take)
            .expect("active frame capture");
        attach_containers(&mut capture.nodes);
        let lines = buffer.map_or_else(Vec::new, |buffer| {
            let sensitive = covered_cells(
                buffer,
                capture.masks.into_iter().chain(
                    capture
                        .nodes
                        .iter()
                        .filter(|node| node.sensitive)
                        .map(|node| area(node.rect)),
                ),
            );
            let lines = buffer_lines(buffer, capture.bounds, &sensitive);
            let full_text = lines.join("\n");
            for node in &mut capture.nodes {
                node.text = if node.sensitive {
                    "••••".into()
                } else if node.role == "heading"
                    && !is_terminal_control(&node.id, node.parent.as_deref())
                {
                    node.name.clone()
                } else if area(node.rect) == capture.bounds {
                    full_text.clone()
                } else {
                    buffer_lines(buffer, area(node.rect), &sensitive).join("\n")
                };
            }
            capture_visible_text(&mut capture.nodes, buffer, capture.bounds, &sensitive);
            lines
        });
        Snapshot {
            session: String::new(),
            number: 0,
            page: capture.page,
            width: capture.bounds.width,
            height: capture.bounds.height,
            animation_running: false,
            background_tasks_running: false,
            nodes: capture.nodes,
            lines,
        }
    }
}

/// Imports metadata using the same viewport and offset used to paint the worker's cells.
pub(crate) fn import_workspace_controls(
    source: &workspace_protocol::WindowFrame,
    destination: Rect,
    clip: Rect,
    actionable: bool,
    session_id: workspace_protocol::SessionId,
) {
    CAPTURE.with_borrow_mut(|active| {
        let Some(capture) = active.as_mut() else {
            return;
        };
        let clip = clip.intersection(capture.bounds);
        let project = |rect: workspace_protocol::Rect| {
            Rect::new(
                destination.x.saturating_add(rect.x),
                destination.y.saturating_add(rect.y),
                rect.width,
                rect.height,
            )
            .intersection(clip)
        };
        let scope = capture.parent.as_str();
        let legacy_ids = scope == "page";
        let qualify = |id: &str| {
            if id == "screen" {
                if legacy_ids {
                    "screen".into()
                } else {
                    scope.into()
                }
            } else if id == "page" {
                scope.into()
            } else if let Some(id) = id.strip_prefix("page/") {
                format!("{scope}/{id}")
            } else if legacy_ids {
                id.into()
            } else {
                format!("{scope}/{id}")
            }
        };
        capture.masks.extend(
            source
                .masks
                .iter()
                .copied()
                .map(project)
                .filter(|rect| !rect.is_empty()),
        );
        for control in &source.controls {
            if control.id == "page" {
                continue;
            }
            let rect = project(control.rect);
            if rect.is_empty() {
                continue;
            }
            let terminal_control = is_terminal_control(&control.id, control.parent.as_deref());
            let id = if terminal_control {
                let id = control.id.strip_prefix("page/").unwrap_or(&control.id);
                format!("session/{session_id}/{id}")
            } else {
                qualify(&control.id)
            };
            let mut entry = node(id, &control.role, &control.name, rect);
            entry.parent = Some(
                control
                    .parent
                    .as_deref()
                    .map_or_else(|| scope.into(), qualify),
            );
            entry.enabled = control.enabled;
            entry.selected = control.selected;
            entry.sensitive = control.sensitive;
            let available = actionable
                && !capture.blocked
                && rect.width == control.rect.width
                && rect.height == control.rect.height;
            entry.actionable = available && control.actionable;
            entry.focused = if terminal_control {
                available && legacy_ids && entry.enabled && control.focused
            } else {
                entry.actionable && control.focused
            };
            if entry.actionable {
                entry.actions.clone_from(&control.actions);
            }
            capture.nodes.push(entry);
        }
    });
}

impl Drop for FrameCapture {
    fn drop(&mut self) {
        CAPTURE.with_borrow_mut(|capture| *capture = None);
    }
}

pub fn enabled() -> bool {
    CAPTURE.with_borrow(Option::is_some)
}

pub(crate) fn mask(rect: Rect) {
    CAPTURE.with_borrow_mut(|capture| {
        let Some(capture) = capture else { return };
        let rect = capture.transform.apply(rect);
        if !rect.is_empty() {
            capture.masks.push(rect);
        }
    });
}

pub(crate) fn with_unblocked_controls(draw: impl FnOnce()) {
    with_control_blocking(false, draw);
}

pub(crate) fn with_blocked_controls(draw: impl FnOnce()) {
    with_control_blocking(true, draw);
}

fn with_control_blocking(blocked: bool, draw: impl FnOnce()) {
    let previous = CAPTURE.with_borrow_mut(|capture| {
        capture
            .as_mut()
            .map(|state| std::mem::replace(&mut state.blocked, blocked))
    });
    draw();
    if let Some(previous) = previous {
        CAPTURE.with_borrow_mut(|capture| {
            if let Some(state) = capture {
                state.blocked = previous;
            }
        });
    }
}

pub fn node(id: impl Into<String>, role: &str, name: impl Into<String>, rect: Rect) -> Node {
    Node::new(
        id,
        role,
        name,
        shell_control::Rect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        },
    )
}

pub(crate) fn is_terminal_control(id: &str, parent: Option<&str>) -> bool {
    parent.is_some_and(|parent| {
        let part = parent.rsplit('/').next().unwrap_or_default();
        part == "terminal" || part.starts_with("terminal.")
    }) && id
        .rsplit('/')
        .next()
        .is_some_and(|part| part.starts_with("control."))
}

fn area(rect: shell_control::Rect) -> Rect {
    Rect::new(rect.x, rect.y, rect.width, rect.height)
}

/// Records a control using its existing stable component ID and painted rectangle.
pub fn record(node: Node) {
    record_in(node, None);
}

pub(crate) fn record_terminal_control(node: Node, surface: &str) {
    record_in(node, Some(surface));
}

fn record_in(mut node: Node, terminal_surface: Option<&str>) {
    CAPTURE.with_borrow_mut(|capture| {
        let Some(capture) = capture else { return };
        let original = area(node.rect);
        let clipped = capture.transform.apply(original);
        let base = if let Some(surface) = terminal_surface
            && let Some((layer, _)) = capture.parent.rsplit_once('/')
        {
            format!("{layer}/{surface}/{}", node.id)
        } else if node.id.is_empty() {
            format!("{}/{}", capture.parent, node.role)
        } else {
            format!("{}/{}", capture.parent, node.id)
        };
        let mut id = base.clone();
        let mut suffix = 1;
        while capture.nodes.iter().any(|node| node.id == id) {
            suffix += 1;
            id = format!("{base}.{suffix}");
        }
        node.id = id;
        node.parent = Some(capture.parent.clone());
        node.rect = shell_control::Rect {
            x: clipped.x,
            y: clipped.y,
            width: clipped.width,
            height: clipped.height,
        };
        let fully_visible = clipped.width == original.width && clipped.height == original.height;
        node.focused &=
            node.enabled && !capture.blocked && (terminal_surface.is_none() || fully_visible);
        node.actionable &= node.enabled && !capture.blocked && fully_visible && !clipped.is_empty();
        if !node.actionable {
            node.actions.clear();
        }
        if node.sensitive {
            node.text = "••••".into();
        }
        if !clipped.is_empty() {
            capture.nodes.push(node);
        }
    });
}

pub(crate) fn control(
    id: &str,
    role: &str,
    name: &str,
    rect: Rect,
    state: crate::components::ComponentState,
    actions: &[&str],
) {
    if !enabled() {
        return;
    }
    let mut entry = node(id, role, name, rect);
    entry.focused = state.focused;
    entry.selected = state.selected;
    entry.enabled = !state.disabled;
    entry.actionable = !actions.is_empty();
    entry.actions = actions.iter().map(|action| (*action).into()).collect();
    record(entry);
}

/// Keeps children under a compound control without changing its render layout.
pub fn scope(id: &str, role: &str, name: &str, rect: Rect) -> CaptureScope {
    if !enabled() {
        return CaptureScope(None);
    }
    let mut group = node(id, role, name, rect);
    group.actionable = false;
    scope_node(group)
}

pub(crate) fn scope_node(group: Node) -> CaptureScope {
    if !enabled() {
        return CaptureScope(None);
    }
    let previous = CAPTURE.with_borrow(|capture| {
        let capture = capture.as_ref().unwrap();
        (capture.parent.clone(), capture.nodes.len())
    });
    record(group);
    CAPTURE.with_borrow_mut(|capture| {
        let capture = capture.as_mut().unwrap();
        if capture.nodes.len() > previous.1 {
            capture.parent = capture.nodes.last().unwrap().id.clone();
        }
    });
    CaptureScope(Some(previous.0))
}

pub struct CaptureScope(Option<String>);

impl Drop for CaptureScope {
    fn drop(&mut self) {
        if let Some(parent) = self.0.take() {
            CAPTURE.with_borrow_mut(|capture| {
                if let Some(capture) = capture {
                    capture.parent = parent;
                }
            });
        }
    }
}

/// Applies the same translation and clipping as an off-screen render canvas.
pub fn transform(x: i32, y: i32, clip: Rect) -> CaptureTransform {
    let previous = CAPTURE.with_borrow_mut(|capture| {
        let capture = capture.as_mut()?;
        let previous = capture.transform;
        capture.transform = Projection {
            x: previous.x + x,
            y: previous.y + y,
            clip: clip.intersection(previous.clip),
        };
        Some(previous)
    });
    CaptureTransform(previous)
}

pub struct CaptureTransform(Option<Projection>);

impl Drop for CaptureTransform {
    fn drop(&mut self) {
        if let Some(previous) = self.0.take() {
            CAPTURE.with_borrow_mut(|capture| {
                if let Some(capture) = capture {
                    capture.transform = previous;
                }
            });
        }
    }
}

fn is_container(node: &Node) -> bool {
    matches!(
        node.role.as_str(),
        "screen"
            | "page"
            | "group"
            | "surface"
            | "dialog"
            | "menu"
            | "list"
            | "table"
            | "row"
            | "tablist"
            | "navigation"
    ) && !is_terminal_control(&node.id, node.parent.as_deref())
}

fn contains(outer: shell_control::Rect, inner: shell_control::Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x.saturating_add(inner.width) <= outer.x.saturating_add(outer.width)
        && inner.y.saturating_add(inner.height) <= outer.y.saturating_add(outer.height)
}

fn attach_containers(nodes: &mut [Node]) {
    let parents: Vec<_> = nodes.iter().map(|node| node.parent.clone()).collect();
    for index in 1..nodes.len() {
        let parent = parents[index].as_deref();
        let container = nodes[..index]
            .iter()
            .enumerate()
            .filter(|(candidate_index, candidate)| {
                is_container(candidate)
                    && Some(candidate.id.as_str()) != parent
                    && parents[*candidate_index].as_deref() == parent
                    && contains(candidate.rect, nodes[index].rect)
            })
            .min_by_key(|(candidate_index, candidate)| {
                (
                    u32::from(candidate.rect.width) * u32::from(candidate.rect.height),
                    std::cmp::Reverse(*candidate_index),
                )
            });
        if let Some((_, container)) = container {
            nodes[index].parent = Some(container.id.clone());
        }
    }
}

fn covered_cells(buffer: &Buffer, regions: impl Iterator<Item = Rect>) -> Vec<bool> {
    let mut covered = vec![false; buffer.content.len()];
    for region in regions {
        let rect = region.intersection(buffer.area);
        if rect.is_empty() {
            continue;
        }
        for y in rect.y..rect.bottom() {
            let start = buffer.index_of(rect.x, y);
            covered[start..start + usize::from(rect.width)].fill(true);
        }
    }
    covered
}

fn buffer_lines(buffer: &Buffer, rect: Rect, sensitive: &[bool]) -> Vec<String> {
    let rect = rect.intersection(buffer.area);
    (rect.y..rect.bottom())
        .map(|y| {
            let mut line = String::with_capacity(usize::from(rect.width));
            let mut x = rect.x;
            while x < rect.right() {
                let index = buffer.index_of(x, y);
                let cell = &buffer.content[index];
                let symbol = cell.symbol();
                let width = cell.cell_width().max(1);
                let span = usize::from(width.min(buffer.area.right() - x));
                if sensitive[index..index + span].contains(&true) {
                    line.push_str(&"*".repeat(usize::from(width.min(rect.right() - x))));
                } else if symbol.contains('\u{1b}') {
                    line.push_str(&" ".repeat(usize::from(width.min(rect.right() - x))));
                } else if x.saturating_add(width) <= rect.right() {
                    line.push_str(symbol);
                }
                // Ratatui reserves trailing cells of a wide glyph; they are not spaces.
                x = x.saturating_add(width);
            }
            line.truncate(line.trim_end().len());
            line
        })
        .collect()
}

fn capture_visible_text(nodes: &mut Vec<Node>, buffer: &Buffer, bounds: Rect, sensitive: &[bool]) {
    let original_len = nodes.len();
    let covered = covered_cells(
        buffer,
        nodes
            .iter()
            .filter(|node| !is_container(node))
            .map(|node| area(node.rect)),
    );
    for y in bounds.y..bounds.bottom() {
        let mut x = bounds.x;
        while x < bounds.right() {
            let cell = &buffer[(x, y)];
            let symbol = cell.symbol();
            let width = cell.cell_width().max(1);
            if covered[buffer.index_of(x, y)]
                || symbol.trim().is_empty()
                || symbol.contains('\u{1b}')
            {
                x = x.saturating_add(width);
                continue;
            }
            let start = x;
            let parent_index = nodes[..original_len]
                .iter()
                .enumerate()
                .filter(|(_, node)| is_container(node) && node.rect.contains(x, y))
                .min_by_key(|(index, node)| {
                    (
                        u32::from(node.rect.width) * u32::from(node.rect.height),
                        std::cmp::Reverse(*index),
                    )
                })
                .map(|(index, _)| index)
                .unwrap_or(0);
            let parent = &nodes[parent_index];
            let end = parent
                .rect
                .x
                .saturating_add(parent.rect.width)
                .min(bounds.right());
            x = x.saturating_add(width);
            while x < end && !covered[buffer.index_of(x, y)] {
                x = x.saturating_add(buffer[(x, y)].cell_width().max(1));
            }
            let rect = Rect::new(start, y, x.saturating_sub(start), 1);
            let text = buffer_lines(buffer, rect, sensitive).join("");
            if text
                .chars()
                .all(|c| c.is_whitespace() || "─│┌┐└┘╭╮╰╯├┤┬┴┼═║╔╗╚╝".contains(c))
            {
                continue;
            }
            let prefix = format!("{}/text.{}.", parent.id, y - parent.rect.y);
            let index = nodes[original_len..]
                .iter()
                .filter(|node| node.id.starts_with(&prefix))
                .count();
            let mut label = node(format!("{prefix}{index}"), "text", &text, rect);
            label.parent = Some(parent.id.clone());
            label.text = text;
            label.enabled = parent.enabled;
            label.actionable = false;
            nodes.push(label);
        }
    }
}
