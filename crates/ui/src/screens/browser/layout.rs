use super::Control::*;
use super::*;

pub struct BrowserLayout {
    pub body: Rect,
    pub status: Rect,
    pub controls: Vec<(Control, Rect, String)>,
}

impl BrowserLayout {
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
        let fixed = actions
            .iter()
            .filter(|(c, _)| !matches!(c, Address | Field | Url))
            .map(|(_, l)| l.width() as u16 + 3)
            .sum::<u16>();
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
}

pub fn layout(area: Rect, v: &BrowserView) -> BrowserLayout {
    let row =
        |n: u16| Rect::new(area.x, area.y.saturating_add(n), area.width, 1).intersection(area);
    let bottom = row(area.height.saturating_sub(1));
    let mut l = BrowserLayout {
        body: area,
        status: bottom,
        controls: vec![],
    };
    let mut top = 0;
    let mut end = bottom.y;
    if v.web() {
        l.bar(
            row(0),
            vec![
                (Back, "<".into()),
                (Forward, ">".into()),
                (
                    Refresh,
                    if v.page.loading {
                        i18n::tr!("web-stop")
                    } else {
                        i18n::tr!("web-reload")
                    },
                ),
                (Address, String::new()),
                (Go, i18n::tr!("web-go")),
                (
                    Star,
                    if v.current_bookmark().is_some() {
                        i18n::tr!("web-starred")
                    } else {
                        i18n::tr!("web-star")
                    },
                ),
                (Downloads, i18n::tr!("web-downloads")),
                (More, i18n::tr!("web-more")),
            ],
        );
        let mut tabs = vec![(PrevTabs, "‹".to_owned())];
        let count = tab_capacity(area.width);
        for tab in v.tabs.iter().skip(v.first_tab).take(count) {
            let title = if tab.title.is_empty() || tab.url == "about:blank" {
                i18n::tr!("web-new")
            } else {
                tab.title.clone()
            };
            tabs.push((
                Tab(tab.id),
                crate::components::truncate_to_terminal_width(&title, 16),
            ));
        }
        tabs.extend([
            (NextTabs, "›".into()),
            (New, "+".into()),
            (CloseTab, "×".into()),
        ]);
        l.bar(row(1), tabs);
        top = 2;
        if v.panel == Panel::Find {
            l.bar(
                row(2),
                vec![
                    (Field, String::new()),
                    (Apply, i18n::tr!("web-find")),
                    (Close, i18n::tr!("web-close")),
                ],
            );
            top += 1;
        }
        let bottom_actions = vec![
            (Copy, i18n::tr!("web-copy")),
            (Paste, i18n::tr!("web-paste")),
            (Find, i18n::tr!("web-find")),
            (ZoomOut, "−".into()),
            (ZoomIn, format!("{}% +", v.zoom)),
            (
                Mode,
                if v.graphics() {
                    i18n::tr!("web-mode-text")
                } else {
                    i18n::tr!("web-mode-image")
                },
            ),
        ];
        let w = bottom_actions
            .iter()
            .map(|(_, s)| s.width() as u16 + 3)
            .sum::<u16>()
            .min(bottom.width);
        l.status.width = bottom.width - w;
        l.bar(
            Rect::new(bottom.right() - w, bottom.y, w, 1),
            bottom_actions,
        );
    } else {
        let close = (Close, i18n::tr!("web-close"));
        let cancel = (Cancel, i18n::tr!("web-cancel"));
        let ok = (Apply, i18n::tr!("web-confirm"));
        let actions = match v.panel {
            Panel::Engine => {
                let mut a = vec![];
                if v.engine.progress.is_some() {
                    a.push((CancelJob, i18n::tr!("web-cancel")));
                } else if !v.engine.busy {
                    if let Some(release) = &v.engine.available
                        && !v.engine.damaged
                    {
                        a.push((
                            Install,
                            match v.engine.installed.as_ref() {
                                Some(current) if current == &release.version => {
                                    i18n::tr!("web-reinstall")
                                }
                                Some(_) => i18n::tr!("web-update"),
                                None => i18n::tr!("web-install"),
                            },
                        ));
                    }
                    a.push((Check, i18n::tr!("web-check")));
                    if v.engine.damaged {
                        a.push((Rollback, i18n::tr!("web-rollback")));
                        a.push((Uninstall, i18n::tr!("web-uninstall")));
                    }
                    if v.engine.installed.is_none() {
                        a.push((DeleteData, i18n::tr!("web-delete-data")));
                    }
                    if v.engine.installed.is_some() {
                        a.push((Restart, i18n::tr!("web-restart")));
                        a.push((Rollback, i18n::tr!("web-rollback")));
                        a.push((Uninstall, i18n::tr!("web-uninstall")));
                    }
                }
                if v.engine.running {
                    a.push(close);
                }
                a
            }
            Panel::Menu => {
                l.bar(
                    row(1),
                    vec![
                        (Bookmarks, i18n::tr!("web-bookmarks")),
                        (History, i18n::tr!("web-history")),
                        (Downloads, i18n::tr!("web-downloads")),
                        (CopyAddress, i18n::tr!("web-copy-address")),
                    ],
                );
                l.bar(
                    row(2),
                    vec![
                        (
                            SearchEngine,
                            format!("{}  {}", i18n::tr!("web-search-engine"), v.provider()),
                        ),
                        (Engine, i18n::tr!("web-engine")),
                    ],
                );
                l.bar(
                    row(3),
                    vec![
                        (ClearSites, i18n::tr!("web-clear-site")),
                        (DeleteData, i18n::tr!("web-delete-data")),
                    ],
                );
                top = 4;
                vec![close]
            }
            Panel::Bookmarks | Panel::History => {
                l.bar(row(1), vec![(Field, String::new())]);
                top = 2;
                let mut a = vec![close];
                if v.panel == Panel::History {
                    a.push((ClearHistory, i18n::tr!("web-clear-history")));
                }
                if v.selected_item().is_some() {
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
                if let Some(t) = v.selected_item().and_then(|i| v.transfers.get(i)) {
                    if t.saved.is_some() {
                        a.extend([
                            (Folder, i18n::tr!("web-show-folder")),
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
                    a.push((Remove, i18n::tr!("web-remove")));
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
                if v.selected_item().is_some() {
                    vec![cancel, ok]
                } else {
                    vec![cancel]
                }
            }
            Panel::Save(_) => vec![cancel, (Apply, i18n::tr!("web-save-as"))],
            Panel::Upload => vec![cancel, (Apply, i18n::tr!("web-choose"))],
            Panel::Confirm(_) => vec![cancel, ok],
            _ => vec![],
        };
        use crate::components::{PageAction, PageActionBar};
        let mut actions = actions;
        if v.panel == Panel::Engine {
            actions.reverse();
        }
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
        end = footer.area.y;
        for placement in footer.actions.into_iter().rev() {
            let (id, label) = &actions[actions.len() - 1 - placement.index];
            l.controls.push((*id, placement.area, label.clone()));
        }
    }
    let y = area.y.saturating_add(top);
    l.body = Rect::new(area.x, y, area.width, end.saturating_sub(y)).intersection(area);
    let mut body = l.body;
    if v.graphics() && v.web() {
        l.controls.push((Canvas, body, String::new()));
    } else if v.web()
        || matches!(
            v.panel,
            Panel::Downloads | Panel::History | Panel::Bookmarks | Panel::Select(_)
        )
    {
        body.width = body.width.saturating_sub(1);
        let n = v.content_len();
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
    usize::from((width.saturating_sub(16) / 19).max(1))
}
