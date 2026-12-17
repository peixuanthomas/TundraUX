use crate::snapshot::TerminalControl;
use ratatui::layout::Rect;
use serde::Deserialize;
use std::{
    collections::HashSet,
    io,
    sync::{Arc, LazyLock},
};
use wezterm_term::{CellAttributes, Hyperlink, Terminal};

const MAX_REPORT_BYTES: usize = 16 * 1024;
const MAX_CONTROLS: usize = 64;
const SENSITIVE_CELL: &str = "tundra-sensitive";
static SENSITIVE_CELL_MARKER: LazyLock<Arc<Hyperlink>> =
    LazyLock::new(|| Arc::new(Hyperlink::new(SENSITIVE_CELL)));

#[derive(Default, PartialEq, Eq)]
pub(super) struct ControlReport {
    pub(super) controls: Arc<[TerminalControl]>,
    sensitive: Vec<Rect>,
}

impl ControlReport {
    pub(super) fn parse(json: &[u8], columns: u16, rows: u16) -> io::Result<Self> {
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid terminal control report",
            )
        };
        if json.is_empty() {
            return Ok(Self::default());
        }
        if json.len() > MAX_REPORT_BYTES {
            return Err(invalid());
        }
        let report: Report = serde_json::from_slice(json).map_err(|_| invalid())?;
        if report.version != 1 || report.controls.len() > MAX_CONTROLS {
            return Err(invalid());
        }
        let mut ids = HashSet::with_capacity(report.controls.len());
        let mut controls = Vec::new();
        let mut sensitive = Vec::new();
        for control in report.controls {
            let ReportRect {
                x,
                y,
                width,
                height,
            } = control.rect;
            if !valid_id(&control.id)
                || !valid_role(&control.role)
                || control.name.len() > 256
                || control.name.chars().any(char::is_control)
                || width == 0
                || height == 0
                || x.checked_add(width).is_none()
                || y.checked_add(height).is_none()
                || !ids.insert(control.id.clone())
            {
                return Err(invalid());
            }
            if x >= columns || y >= rows {
                continue;
            }
            let rect = Rect::new(x, y, width, height);
            if control.sensitive {
                sensitive.push(rect);
            }
            controls.push(TerminalControl {
                id: control.id,
                role: control.role,
                name: if control.sensitive {
                    String::new()
                } else {
                    control.name
                },
                rect,
                enabled: control.enabled,
                actionable: control.actionable,
                sensitive: control.sensitive,
                focused: control.focused,
            });
        }
        Ok(Self {
            controls: controls.into(),
            sensitive,
        })
    }

    pub(super) fn stop(&mut self) -> bool {
        let changed = !self.controls.is_empty();
        // Retained output may still show the cells the running child marked sensitive.
        self.controls = Arc::default();
        changed
    }

    pub(super) fn has_sensitive_regions(&self) -> bool {
        !self.sensitive.is_empty()
    }

    pub(super) fn mark_if_sensitive(
        &self,
        x: usize,
        y: i64,
        width: usize,
        attrs: &mut CellAttributes,
    ) {
        if self.sensitive.iter().any(|rect| {
            i64::from(rect.top()) <= y
                && y < i64::from(rect.bottom())
                && x < usize::from(rect.right())
                && usize::from(rect.left()) < x.saturating_add(width)
        }) {
            mark_sensitive(attrs);
        }
    }

    pub(super) fn mark_sensitive_cells(&self, terminal: &mut Terminal) {
        if !self.has_sensitive_regions() {
            return;
        }
        let size = terminal.get_size();
        let screen = terminal.screen_mut();
        let start = screen.scrollback_rows().saturating_sub(size.rows);
        for rect in self.live_sensitive_regions(size.rows as u16, size.cols as u16) {
            let rows = start + usize::from(rect.top())..start + usize::from(rect.bottom());
            for y in rows {
                let cells = screen.line_mut(y).cells_mut_for_attr_changes_only();
                let mut grapheme_end = 0;
                for (x, cell) in cells.iter_mut().take(usize::from(rect.right())).enumerate() {
                    if x < grapheme_end {
                        continue;
                    }
                    grapheme_end = x + cell.width();
                    if grapheme_end <= usize::from(rect.left()) || cell.str().trim().is_empty() {
                        continue;
                    }
                    mark_sensitive(cell.attrs_mut());
                }
            }
        }
    }

    pub(super) fn live_sensitive_regions(
        &self,
        rows: u16,
        columns: u16,
    ) -> impl Iterator<Item = Rect> + '_ {
        let viewport = Rect::new(0, 0, columns, rows);
        self.sensitive
            .iter()
            .map(move |rect| rect.intersection(viewport))
    }
}

fn mark_sensitive(attrs: &mut CellAttributes) {
    if !sensitive_cell(attrs) {
        // This private cell annotation follows scrollback and reflow without changing the text.
        let link = attrs.hyperlink().map_or_else(
            || SENSITIVE_CELL_MARKER.clone(),
            |link| Arc::new(with_sensitive_cell(link)),
        );
        attrs.set_hyperlink(Some(link));
    }
}

pub(super) fn sensitive_cell(attrs: &CellAttributes) -> bool {
    attrs.hyperlink().is_some_and(|link| {
        link.uri() == SENSITIVE_CELL || link.params().contains_key(SENSITIVE_CELL)
    })
}

pub(super) fn with_sensitive_cell(link: &Hyperlink) -> Hyperlink {
    let mut params = link.params().clone();
    params.insert(SENSITIVE_CELL.to_owned(), String::new());
    Hyperlink::new_with_params(link.uri(), params)
}

pub(super) fn push_cell_mask(
    masks: &mut Vec<Rect>,
    attrs: &CellAttributes,
    x: u16,
    y: u16,
    width: u16,
) {
    if sensitive_cell(attrs) {
        if let Some(previous) = masks
            .last_mut()
            .filter(|rect| rect.y == y && rect.height == 1 && rect.right() == x)
        {
            previous.width += width;
        } else {
            masks.push(Rect::new(x, y, width, 1));
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    version: u8,
    controls: Vec<ReportControl>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportControl {
    id: String,
    role: String,
    name: String,
    rect: ReportRect,
    #[serde(default = "yes")]
    enabled: bool,
    #[serde(default = "yes")]
    actionable: bool,
    #[serde(default)]
    sensitive: bool,
    #[serde(default)]
    focused: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportRect {
    x: u16,
    y: u16,
    width: u16,
    height: u16,
}

fn yes() -> bool {
    true
}

fn valid_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    id.len() <= 64
        && bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn valid_role(role: &str) -> bool {
    let mut bytes = role.bytes();
    role.len() <= 32
        && bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
