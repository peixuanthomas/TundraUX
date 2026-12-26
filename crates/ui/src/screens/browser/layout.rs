use super::Control::*;
use super::*;

const MIN_BAR_TEXT_WIDTH: u16 = 12;

fn fixed_width(actions: &[(Control, String)]) -> u16 {
    actions
        .iter()
        .filter(|(c, _)| !matches!(c, Address | Field | Url))
        .map(|(_, l)| l.width() as u16 + 3)
        .sum()
}

pub struct BrowserLayout {
    pub body: Rect,
    pub status: Rect,
    pub controls: Vec<(Control, Rect, String)>,
    pub(super) indices: Vec<usize>,
    pub(super) content_len: usize,
}

impl BrowserLayout {
    fn tabs(&mut self, row: Rect, v: &BrowserView) {
        let count = tab_capacity(row.width).min(v.tabs.len());
        let first = v.first_tab.min(v.tabs.len() - count);
        let width = (row.width.saturating_sub(3) / count.max(1) as u16).min(27);
        let mut x = row.x;
        for tab in v.tabs.iter().skip(first).take(count) {
            let title = if tab.url == "about:blank" {
                i18n::tr!("web-new")
            } else if tab.title.trim().is_empty() {
                tab.url.clone()
            } else {
                tab.title.clone()
            };
            let mut label = crate::components::truncate_to_terminal_width(
                &title,
                width.saturating_sub(6) as usize,
            );
            label.truncate(label.trim_end().len());
            let title_width = width.saturating_sub(4);
            self.controls
                .push((Tab(tab.id), Rect::new(x, row.y, title_width, 1), label));
            self.controls.push((
                CloseTab(tab.id),
                Rect::new(x + title_width, row.y, 3, 1),
                "×".into(),
            ));
            x += width;
        }
        self.controls
            .push((New, Rect::new(x, row.y, 3, 1).intersection(row), "+".into()));
    }

    fn shortcuts(&mut self, v: &BrowserView) {
        let body = self.body;
        let rows = self.content_len;
        let visible = v.visible_rows(body.height).min(rows);
        if visible == 0 {
            return;
        }
        let offset = v.scroll.min(rows - visible);
        if rows > visible {
            self.controls.push((
                Scroll,
                Rect::new(body.right() - 1, body.y, 1, body.height),
                String::new(),
            ));
        }
        let columns = BrowserView::SHORTCUT_COLUMNS;
        let width = (body.width.saturating_sub(2) / columns as u16).min(32);
        let top = body.y + (body.height + 1 - visible as u16 * 4) / 2;
        for row in 0..visible {
            let start = (offset + row) * columns;
            let count = columns.min(v.data.bookmarks.len() - start);
            let left = body.x + (body.width + 1 - count as u16 * width) / 2;
            for col in 0..count {
                let i = start + col;
                let bookmark = &v.data.bookmarks[i];
                let title = if bookmark.title.trim().is_empty() {
                    &bookmark.url
                } else {
                    &bookmark.title
                };
                let mut label = crate::components::truncate_to_terminal_width(
                    title,
                    width.saturating_sub(3) as usize,
                );
                label.truncate(label.trim_end().len());
                let rect = Rect::new(
                    left + col as u16 * width,
                    top + row as u16 * 4,
                    width.saturating_sub(1),
                    3,
                );
                self.controls.push((Shortcut(i), rect, label));
            }
        }
    }

    pub fn rect(&self, c: Control) -> Option<Rect> {
        self.controls
            .iter()
            .find(|(id, _, _)| *id == c)
            .map(|(_, r, _)| *r)
    }
    pub fn hit(&self, point: (u16, u16)) -> Option<Control> {
        self.controls
            .iter()
            .rev()
            .find(|(_, r, _)| r.contains(point.into()))
            .map(|(id, _, _)| *id)
    }
    fn bar(&mut self, row: Rect, actions: Vec<(Control, String)>) {
        let fixed = fixed_width(&actions);
        let mut x = row.x;
        for (id, label) in actions {
            let w = if matches!(id, Address | Field | Url) {
                row.width.saturating_sub(fixed)
            } else {
                label.width() as u16 + 2
            };
            let area = Rect::new(x, row.y, w.min(row.right().saturating_sub(x)), row.height);
            if !area.is_empty() {
                self.controls.push((id, area, label));
            }
            x = x.saturating_add(w + 1);
        }
    }

    fn footer(&mut self, area: Rect, actions: Vec<(Control, String)>) -> u16 {
        use crate::components::{PageAction, PageActionBar};
        let footer = PageActionBar::new("web.footer")
            .with_actions(
                actions
                    .iter()
                    .rev()
                    .map(|(control, label)| PageAction::new(format!("{control:?}"), label.clone()))
                    .collect(),
            )
            .layout(Rect::new(
                area.x,
                area.y,
                area.width,
                area.height.saturating_sub(1),
            ));
        for placement in footer.actions.into_iter().rev() {
            let (id, label) = &actions[actions.len() - 1 - placement.index];
            self.controls.push((*id, placement.area, label.clone()));
        }
        footer.area.y
    }
}

pub fn layout(area: Rect, v: &BrowserView) -> BrowserLayout {
    let row =
        |n: u16| Rect::new(area.x, area.y.saturating_add(n), area.width, 1).intersection(area);
    let bottom = row(area.height.saturating_sub(1));
    let indices = v.indices();
    let content_len = if v.web() {
        v.content_len()
    } else {
        indices.len()
    };
    let mut l = BrowserLayout {
        indices,
        content_len,
        body: area,
        status: bottom,
        controls: vec![],
    };
    let mut top = 0;
    let mut end = bottom.y;
    if v.page_only && v.web() {
        end = area.bottom();
        l.status = Rect::default();
    } else if v.web() {
        l.tabs(row(0), v);
        let mut navigation = vec![
            (Back, "<".into()),
            (Forward, ">".into()),
            (Address, String::new()),
            if v.page.loading {
                (Refresh, i18n::tr!("web-stop"))
            } else {
                (Go, i18n::tr!("web-go"))
            },
        ];
        let tools = [
            (
                Star,
                if v.current_bookmark().is_some() {
                    v.label(Label::Starred)
                } else {
                    v.label(Label::Star)
                },
            ),
            (Downloads, v.label(Label::Downloads)),
            (More, i18n::tr!("web-more")),
        ];
        if fixed_width(&navigation) + fixed_width(&tools) + MIN_BAR_TEXT_WIDTH > area.width {
            l.bar(row(1), navigation);
            l.bar(row(2), tools.into());
            top = 3;
        } else {
            navigation.extend(tools);
            l.bar(row(1), navigation);
            top = 2;
        }
        if v.panel == Panel::Find {
            l.bar(
                row(top),
                vec![
                    (Field, String::new()),
                    (Apply, i18n::tr!("web-find")),
                    (Close, i18n::tr!("web-close")),
                ],
            );
            top += 1;
        }
        let bottom_actions = vec![
            (
                Reading,
                v.label(if v.reading {
                    Label::ExitReading
                } else {
                    Label::Reading
                }),
            ),
            (Find, i18n::tr!("web-find")),
            (ZoomOut, "−".into()),
            (ZoomIn, format!("{}% +", v.zoom)),
            (
                Mode,
                if v.prefers_graphics() {
                    v.label(Label::ModeText)
                } else {
                    v.label(Label::ModeImage)
                },
            ),
        ];
        let w = fixed_width(&bottom_actions);
        if w + MIN_BAR_TEXT_WIDTH > bottom.width {
            end = l.footer(area, bottom_actions);
        } else {
            l.status.width = bottom.width - w;
            l.bar(
                Rect::new(bottom.right() - w, bottom.y, w, 1),
                bottom_actions,
            );
        }
    } else {
        let close = (Close, i18n::tr!("web-close"));
        let cancel = (Cancel, i18n::tr!("web-cancel"));
        let ok = (Apply, i18n::tr!("web-confirm"));
        let actions = match v.panel {
            Panel::Engine => {
                let width = area.width.min(32);
                let y = area.y + (area.height / 2 + 3).min(area.height.saturating_sub(2));
                let button = Rect::new(area.x + (area.width - width) / 2, y, width, 1);
                if v.offer_install && y > area.y {
                    let step = if area.height >= 14 { 2 } else { 1 };
                    let install = Rect {
                        y: y - step,
                        ..button
                    };
                    l.controls.push((Install, install, v.label(Label::Install)));
                }
                l.controls
                    .push((Settings, button, v.label(Label::Settings)));
                return l;
            }
            Panel::Menu => {
                let mut items = vec![
                    (Bookmarks, v.label(Label::Bookmarks)),
                    (History, v.label(Label::History)),
                    (Downloads, v.label(Label::Downloads)),
                    (CopyAddress, v.label(Label::CopyAddress)),
                ];
                if tundra_sdk::web::web_url(&v.page.url).is_some() {
                    items.push((SystemBrowser, v.label(Label::SystemBrowser)));
                }
                items.extend([
                    (
                        Refresh,
                        if v.page.loading {
                            i18n::tr!("web-stop")
                        } else {
                            i18n::tr!("web-reload")
                        },
                    ),
                    (Settings, v.label(Label::Settings)),
                    close,
                ]);
                let width = area.width.min(32);
                let step = if area.height >= 17 { 2 } else { 1 };
                let y = area.y
                    + area
                        .height
                        .saturating_sub((items.len() as u16 - 1) * step + 1)
                        / 2;
                for (i, (id, label)) in items.into_iter().enumerate() {
                    let rect = Rect::new(
                        area.x + (area.width - width) / 2,
                        y + i as u16 * step,
                        width,
                        1,
                    );
                    l.controls.push((id, rect, label));
                }
                return l;
            }
            Panel::Bookmarks | Panel::History => {
                l.bar(row(1), vec![(Field, String::new())]);
                top = 2;
                let mut a = vec![close];
                if v.panel == Panel::History {
                    a.push((ClearHistory, v.label(Label::ClearHistory)));
                }
                if v.selected < l.indices.len() {
                    if v.panel == Panel::Bookmarks {
                        a.extend([
                            (Edit, i18n::tr!("web-edit")),
                            (Remove, i18n::tr!("web-delete")),
                        ]);
                    }
                    a.push((Open, i18n::tr!("web-open")));
                }
                a
            }
            Panel::Downloads => {
                top = 1;
                let mut a = vec![close];
                if let Some(t) = l.indices.get(v.selected).and_then(|&i| v.transfers.get(i)) {
                    if t.saved.is_some() {
                        a.extend([
                            (Folder, v.label(Label::ShowFolder)),
                            (Open, i18n::tr!("web-open")),
                        ]);
                    } else if !matches!(
                        t.info.state,
                        DownloadState::Cancelled | DownloadState::Failed
                    ) {
                        a.push((CancelDownload, i18n::tr!("web-cancel")));
                        if t.can_choose_path() {
                            a.push((Open, i18n::tr!("web-save-as")));
                        }
                    }
                }
                a
            }
            Panel::Bookmark(index) => {
                l.bar(row(2), vec![(Field, String::new())]);
                l.bar(row(4), vec![(Url, String::new())]);
                let mut a = vec![cancel];
                if index.is_some() {
                    a.push((Remove, v.label(Label::Remove)));
                }
                a.push((Apply, i18n::tr!("web-save")));
                a
            }
            Panel::Dialog => {
                if v.dialog.as_ref().is_some_and(|d| d.kind == "prompt") {
                    l.bar(
                        row(area.height.saturating_sub(4)),
                        vec![(Field, String::new())],
                    );
                }
                vec![cancel, ok]
            }
            Panel::Select(_) => {
                l.bar(row(1), vec![(Field, String::new())]);
                top = 2;
                if v.selected < l.indices.len() {
                    vec![cancel, ok]
                } else {
                    vec![cancel]
                }
            }
            Panel::Save(_) => vec![cancel, (Apply, i18n::tr!("web-save-as"))],
            Panel::Upload => vec![cancel, (Apply, i18n::tr!("web-choose"))],
            Panel::ConfirmHistory => vec![cancel, ok],
            _ => vec![],
        };
        end = l.footer(area, actions);
    }
    let y = area.y.saturating_add(top);
    l.body = Rect::new(area.x, y, area.width, end.saturating_sub(y)).intersection(area);
    let mut body = l.body;
    if v.new_tab() {
        l.shortcuts(v);
    } else if v.graphics() && v.web() {
        l.controls.push((Canvas, body, String::new()));
    } else if v.web()
        || matches!(
            v.panel,
            Panel::Downloads | Panel::History | Panel::Bookmarks | Panel::Select(_)
        )
    {
        body.width = body.width.saturating_sub(1);
        let n = l.content_len;
        if n > body.height as usize {
            l.controls.push((
                Scroll,
                Rect::new(body.right(), body.y, 1, body.height),
                String::new(),
            ));
        }
        for i in 0..body
            .height
            .min(n.saturating_sub(v.offset()).min(u16::MAX as usize) as u16)
        {
            l.controls.push((
                Row(v.offset() + i as usize),
                Rect::new(body.x, body.y + i, body.width, 1),
                String::new(),
            ));
        }
    }
    l
}
pub fn tab_capacity(width: u16) -> usize {
    usize::from((width.saturating_sub(3) / 11).max(1))
}
