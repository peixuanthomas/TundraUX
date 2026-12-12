use super::*;
use app::browser::{Bookmark, address, web_url};
use std::sync::Arc;

impl BrowserPageState {
    pub(super) fn activate(
        &mut self,
        area: Rect,
        c: Control,
        clipboard: &dyn TextClipboard,
    ) -> Option<FileAction> {
        use Control::*;
        let v = &mut self.view;
        v.notice(String::new(), false);
        match c {
            CloseTab(id) if id != v.page.tab => {
                self.commands.push_back(Command::CloseTab(id));
                if matches!(v.focus, CloseTab(_) | Tab(_)) {
                    v.focus = Tab(v.page.tab);
                }
            }
            Back | Forward | Refresh | New | Tab(_) | CloseTab(_) => {
                let command = match c {
                    Back => Command::Back,
                    Forward => Command::Forward,
                    Refresh if v.page.loading => Command::Stop,
                    Refresh => Command::Reload,
                    Tab(id) => Command::SwitchTab(id),
                    CloseTab(id) => Command::CloseTab(id),
                    _ => Command::NewTab(String::new()),
                };
                self.commands.push_back(command);
                v.editing = None;
                let fresh = c == New || (matches!(c, CloseTab(_)) && v.tabs.len() == 1);
                v.panel_to(Panel::Web, if fresh { Address } else { Canvas });
                if fresh {
                    v.address.set_value("");
                }
            }
            Shortcut(i) if v.new_tab() => {
                let url = v.data.bookmarks.get(i)?.url.clone();
                self.navigate(url);
            }
            Address | Go => {
                if let Some(url) = address(v.address.value(), v.data.search_engine) {
                    self.navigate(url);
                } else {
                    v.notice(i18n::tr!("web-invalid"), true);
                    v.focus = Address;
                }
            }
            Mode => {
                if !v.image_support {
                    v.notice(i18n::tr!("web-no-image"), true);
                } else {
                    let graphics = !v.graphics();
                    Arc::make_mut(&mut v.data).graphics = graphics;
                    self.dirty = true;
                    v.frame = None;
                    v.selection = None;
                    v.focus = v.resume_focus();
                }
            }
            ZoomIn | ZoomOut => {
                v.zoom = v
                    .zoom
                    .saturating_add_signed(if c == ZoomIn { 10 } else { -10 })
                    .clamp(50, 200);
                self.commands.push_back(Command::Zoom(v.zoom));
            }
            Find => {
                v.field = input("web.find", i18n::tr!("web-in-page"));
                v.panel_to(Panel::Find, Field);
            }
            Copy | CopyAddress => {
                let text = if c == CopyAddress {
                    Some(v.page.url.clone())
                } else {
                    v.selected_text()
                };
                if let Some(text) = text {
                    if text.is_empty() {
                        return None;
                    }
                    if clipboard.write(text).is_ok() {
                        v.notice(i18n::tr!("web-copied"), false);
                    } else {
                        v.notice(i18n::tr!("web-clipboard-error"), true);
                    }
                } else if !v.graphics()
                    && let Some(id) = v.editing.or(v.page.focused)
                    && let Some(item) = v.page.items.iter().find(|i| i.id == id && field(&i.kind))
                {
                    if !item.disabled && item.kind != Kind::Password {
                        self.commands.push_back(Command::InputCopy(id));
                    }
                } else {
                    self.commands.push_back(Command::Copy);
                }
            }
            Paste => self.paste_clipboard(area, clipboard, true),
            More => v.panel_to(Panel::Menu, Bookmarks),
            SearchEngine => {
                let data = Arc::make_mut(&mut v.data);
                data.search_engine = match data.search_engine {
                    app::browser::SearchEngine::DuckDuckGo => app::browser::SearchEngine::Google,
                    app::browser::SearchEngine::Google => app::browser::SearchEngine::Bing,
                    app::browser::SearchEngine::Bing => app::browser::SearchEngine::DuckDuckGo,
                };
                self.dirty = true;
            }
            Bookmarks | History => {
                v.field = input("web.filter", i18n::tr!("web-filter"));
                v.panel_to(
                    if c == Bookmarks {
                        Panel::Bookmarks
                    } else {
                        Panel::History
                    },
                    Field,
                );
            }
            Star | Edit => {
                let index = if c == Star {
                    v.current_bookmark()
                } else {
                    v.selected_item()
                };
                let item = index.and_then(|i| v.data.bookmarks.get(i));
                v.field = input("web.title", i18n::tr!("web-title"));
                v.field
                    .set_value(item.map_or(&v.page.title, |b| &b.title).clone());
                v.url.set_value(item.map_or_else(
                    || web_url(&v.page.url).unwrap_or_default(),
                    |b| b.url.clone(),
                ));
                v.panel_to(Panel::Bookmark(index), Field);
            }
            Remove => {
                let index = match v.panel {
                    Panel::Bookmark(i) => i,
                    Panel::Bookmarks => v.selected_item(),
                    _ => None,
                };
                if let Some(i) = index
                    && i < v.data.bookmarks.len()
                {
                    Arc::make_mut(&mut v.data).bookmarks.remove(i);
                    self.dirty = true;
                    if v.panel == Panel::Bookmarks {
                        v.selected = v.selected.min(v.indices().len().saturating_sub(1));
                        v.focus = if v.selected_item().is_some() {
                            Row(v.selected)
                        } else {
                            Field
                        };
                        v.set_offset(v.list_scroll, layout(area, v).body.height);
                    } else {
                        v.panel_to(Panel::Web, Star);
                    }
                }
            }
            Open | Folder => {
                if let Some(i) = v.selected_item() {
                    match v.panel {
                        Panel::Bookmarks => {
                            let url = v.data.bookmarks[i].url.clone();
                            self.navigate(url)
                        }
                        Panel::History => {
                            let url = v.data.history[i].url.clone();
                            self.navigate(url)
                        }
                        Panel::Downloads => {
                            if let Some(path) = &v.transfers[i].saved {
                                return Some(FileAction::Show(path.clone(), c == Open));
                            }
                            if v.transfers[i].can_choose_path() {
                                v.panel_to(Panel::Save(i), Apply);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Downloads => v.panel_to(
                Panel::Downloads,
                if v.transfers.is_empty() {
                    Close
                } else {
                    Row(0)
                },
            ),
            CancelDownload => {
                if let Some(i) = v.selected_item() {
                    self.commands
                        .push_back(Command::CancelDownload(v.transfers[i].info.id.clone()));
                    v.focus = Row(v.selected);
                }
            }
            Engine => v.panel_to(Panel::Engine, v.engine.primary_control()),
            ClearHistory | ClearSites | Uninstall | DeleteData => {
                v.panel_to(Panel::Confirm(c), Cancel)
            }
            Install | Restart | Rollback if v.engine.running => {
                v.panel_to(Panel::Confirm(c), Cancel)
            }
            Check | Install | Restart | Rollback | CancelJob => self.job = Some(c),
            Close | Cancel => self.dismiss(),
            Apply | Field | Url => return self.confirm(area, clipboard),
            Row(row) if v.web() => self.follow(row, area),
            Row(row) => {
                if v.panel == Panel::Downloads
                    || matches!(
                        v.panel,
                        Panel::Bookmarks | Panel::History | Panel::Select(_)
                    )
                {
                    v.selected = row;
                    v.focus = Row(row);
                    let control = if matches!(v.panel, Panel::Select(_)) {
                        Apply
                    } else {
                        Open
                    };
                    return self.activate(area, control, clipboard);
                }
            }
            Scroll | Canvas | Shortcut(_) => {}
        }
        None
    }

    fn navigate(&mut self, url: String) {
        let v = &mut self.view;
        let Some(url) = web_url(&url) else {
            v.notice(i18n::tr!("web-invalid"), true);
            return;
        };
        v.address.set_value(url.clone());
        v.panel_to(Panel::Web, Control::Canvas);
        v.editing = None;
        v.selection = None;
        self.commands.push_back(Command::Navigate(url));
    }

    fn follow(&mut self, row: usize, area: Rect) {
        let v = &mut self.view;
        let Some(line) = v.lines.get(row) else { return };
        let item = &v.page.items[line.index];
        if !item.interactive() {
            return;
        }
        let id = item.id;
        v.focus = Control::Row(row);
        v.selection = None;
        v.editing = field(&item.kind).then_some(id);
        if let Kind::Select(options) = &item.kind {
            let index = options
                .iter()
                .position(|opt| opt.1 == item.value)
                .unwrap_or(0);
            v.field = input("web.filter", i18n::tr!("ui-workspace-search"));
            v.panel_to(Panel::Select(id), Control::Field);
            v.selected = index;
            scroll_to(v, index, layout(area, v).body.height);
        } else {
            self.commands.push_back(Command::Activate(id));
        }
    }

    fn confirm(&mut self, area: Rect, clipboard: &dyn TextClipboard) -> Option<FileAction> {
        let v = &mut self.view;
        match v.panel {
            Panel::Find => self.find(false, area),
            Panel::History | Panel::Bookmarks => {
                return self.activate(area, Control::Open, clipboard);
            }
            Panel::Bookmark(index) => {
                let Some(url) = web_url(v.url.value()) else {
                    v.focus = Control::Url;
                    v.notice(i18n::tr!("web-invalid"), true);
                    return None;
                };
                let title = v.field.value().trim();
                let entry = Bookmark {
                    title: if title.is_empty() {
                        url.clone()
                    } else {
                        title.to_string()
                    },
                    url,
                };
                let entries = &mut Arc::make_mut(&mut v.data).bookmarks;
                if let Some(i) = index.filter(|&i| i < entries.len()) {
                    entries.remove(i);
                }
                entries.retain(|b| b.url != entry.url);
                entries.insert(index.unwrap_or(0).min(entries.len()), entry);
                self.dirty = true;
                v.panel_to(Panel::Web, Control::Star);
            }
            Panel::Select(id) => {
                let index = v.selected_item()?;
                if let Some(value) = v.page.items.iter().find_map(|item| match &item.kind {
                    Kind::Select(opts) if item.id == id => opts.get(index).map(|o| o.1.clone()),
                    _ => None,
                }) {
                    self.commands.push_back(Command::SetValue { id, value });
                }
                self.dismiss();
            }
            Panel::Dialog => self.reply(true),
            Panel::Upload => {
                if let Some(upload) = &v.upload {
                    return Some(FileAction::Pick(PickMode::Files {
                        multiple: upload.multiple,
                        accept: upload.accept.clone(),
                    }));
                }
            }
            Panel::Save(i) => {
                if let Some(t) = v.transfers.get(i).filter(|t| t.can_choose_path()) {
                    return Some(FileAction::Pick(PickMode::Download(t.info.name.clone())));
                }
            }
            Panel::Confirm(Control::ClearHistory) => {
                Arc::make_mut(&mut v.data).history.clear();
                self.dirty = true;
                return self.activate(area, Control::History, clipboard);
            }
            Panel::Confirm(Control::ClearSites) => {
                v.panel_to(Panel::Web, Control::Address);
                self.commands.push_back(Command::ClearSiteData);
            }
            Panel::Confirm(job) => {
                v.panel_to(Panel::Engine, Control::Check);
                self.job = Some(job);
            }
            _ => {}
        }
        None
    }

    fn reply(&mut self, accept: bool) {
        let v = &mut self.view;
        if let Some(dialog) = v.dialog.take() {
            self.commands.push_back(Command::Dialog {
                id: dialog.id,
                accept,
                text: if accept {
                    v.field.value().to_owned()
                } else {
                    String::new()
                },
            });
            v.field.set_value("");
        }
        v.panel_to(Panel::Web, v.resume_focus());
    }

    pub(super) fn dismiss(&mut self) {
        let v = &mut self.view;
        match v.panel {
            Panel::Dialog => self.reply(false),
            panel @ (Panel::Save(_) | Panel::Upload) => self.answer_picker(panel, vec![]),
            Panel::Confirm(Control::ClearSites | Control::ClearHistory) => {
                v.panel_to(Panel::Menu, Control::History)
            }
            Panel::Confirm(Control::DeleteData) if v.engine.running => {
                v.panel_to(Panel::Menu, Control::DeleteData)
            }
            Panel::Confirm(c) => v.panel_to(Panel::Engine, c),
            Panel::Engine if !v.engine.running => {}
            Panel::Select(id) => {
                let focus = v
                    .lines
                    .iter()
                    .position(|line| v.page.items[line.index].id == id)
                    .map_or(Control::Canvas, Control::Row);
                v.panel_to(Panel::Web, focus);
            }
            Panel::Web => {
                if v.focus == Control::Address {
                    v.address
                        .set_value(web_url(&v.page.url).unwrap_or_default());
                } else if v.editing.is_none() && v.page.loading {
                    self.commands.push_back(Command::Stop);
                } else if v.graphics() {
                    self.commands.push_back(Command::Key {
                        key: "Escape".into(),
                        modifiers: 0,
                    });
                }
                v.editing = None;
                v.selection = None;
                v.focus = Control::Canvas;
            }
            _ => v.panel_to(Panel::Web, v.resume_focus()),
        }
    }
}
