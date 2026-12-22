use super::*;
use crate::process_host::registry::browser_downloads;
use web::{Bookmark, web_url};

impl BrowserPageState {
    pub(super) fn activate(
        &mut self,
        area: Rect,
        c: Control,
        clipboard: &dyn TextClipboard,
    ) -> Option<FileAction> {
        use Control::*;
        let v = &mut self.view;
        self.feedback.notice(String::new(), false);
        match c {
            Back | Forward | Refresh | New | Tab(_) | CloseTab(_) => {
                use web::Navigation as Nav;
                let event = match c {
                    Back => web::Event::Navigate(Nav::Back),
                    Forward => web::Event::Navigate(Nav::Forward),
                    Refresh => web::Event::Refresh {
                        loading: v.page.loading,
                    },
                    Tab(id) => web::Event::Navigate(Nav::Switch(id)),
                    CloseTab(id) => web::Event::Navigate(Nav::Close(id)),
                    _ => web::Event::Navigate(Nav::New),
                };
                let app = application(&mut self.app);
                let Some(web::Effect::Navigate(action)) = app.update(event).pop() else {
                    return None;
                };
                self.commands.push_back(match action {
                    Nav::Back => Command::Back,
                    Nav::Forward => Command::Forward,
                    Nav::Reload => Command::Reload,
                    Nav::Stop => Command::Stop,
                    Nav::Switch(id) => Command::SwitchTab(id),
                    Nav::Close(id) => Command::CloseTab(id),
                    Nav::New => Command::NewTab(String::new()),
                });
                if matches!(action, Nav::Close(id) if id != v.page.tab) {
                    if matches!(v.focus, CloseTab(_) | Tab(_)) {
                        v.focus = Tab(v.page.tab);
                    }
                    return None;
                }
                v.editing = None;
                let fresh =
                    action == Nav::New || (matches!(action, Nav::Close(_)) && v.tabs.len() == 1);
                v.panel_to(Panel::Web, if fresh { Address } else { Canvas });
                if fresh {
                    v.address.set_value("");
                }
            }
            Shortcut(i) if v.new_tab() => self.navigate(web::Event::OpenBookmark(i)),
            Address | Go => {
                let event = web::Event::Address(v.address.value().to_owned());
                self.navigate(event);
            }
            Reading => {
                let event = web::Event::SwitchReading {
                    new_tab: v.new_tab(),
                    reading: v.reading,
                };
                if let Some(web::Effect::ShowReading(reading)) =
                    application(&mut self.app).update(event).pop()
                {
                    v.set_reading(reading, area);
                }
            }
            Mode => {
                let event = web::Event::SwitchMode {
                    supported: v.image_support,
                    graphics: v.prefers_graphics(),
                };
                if let Some(web::Effect::ShowGraphics(graphics)) =
                    application(&mut self.app).update(event).pop()
                {
                    v.graphics_override = Some(graphics);
                    if v.reading {
                        v.set_reading(false, area);
                    }
                    v.frame = None;
                    v.selection = None;
                    v.focus = v.resume_focus();
                } else {
                    self.feedback.notice(v.label(web::Label::NoImage), true);
                }
            }
            ZoomIn | ZoomOut => {
                let event = web::Event::Zoom {
                    current: v.zoom,
                    increase: c == ZoomIn,
                };
                if let Some(web::Effect::Zoom(zoom)) =
                    application(&mut self.app).update(event).pop()
                {
                    v.zoom = zoom;
                    self.commands.push_back(Command::Zoom(zoom));
                }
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
                        self.feedback.notice(i18n::tr!("web-copied"), false);
                    } else {
                        self.feedback.notice(i18n::tr!("web-clipboard-error"), true);
                    }
                } else if v.reading {
                    return None;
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
            More => v.panel_to(Panel::Menu, Bookmarks),
            Install if v.panel == Panel::Engine && v.offer_install && self.job.is_none() => {
                if let Some(web::Effect::Manage(job)) =
                    application(&mut self.app).update(web::Event::Install).pop()
                {
                    self.job = Some(job);
                }
            }
            SystemBrowser => {
                let url = web_url(&v.page.url)?;
                v.panel_to(Panel::Web, More);
                return Some(FileAction::SystemBrowser(url));
            }
            Settings => {
                if v.panel == Panel::Menu {
                    v.panel_to(Panel::Web, More);
                }
                return Some(FileAction::Settings);
            }
            Bookmarks | History => {
                v.field = input("web.filter", v.label(web::Label::Filter));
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
                let event = web::Event::BookmarkDraft {
                    index,
                    page: Bookmark {
                        title: v.page.title.clone(),
                        url: v.page.url.clone(),
                    },
                };
                let web::Effect::BookmarkDraft(draft) =
                    update_library(&mut self.app, &mut v.data, event)?
                else {
                    return None;
                };
                v.field = input("web.title", i18n::tr!("web-title"));
                v.field.set_value(draft.title);
                v.url.set_value(draft.url);
                v.panel_to(Panel::Bookmark(index), Field);
            }
            Remove => {
                let index = match v.panel {
                    Panel::Bookmark(i) => i,
                    Panel::Bookmarks => v.selected_item(),
                    _ => None,
                };
                if let Some(i) = index
                    && update_library(&mut self.app, &mut v.data, web::Event::RemoveBookmark(i))
                        == Some(web::Effect::Save)
                {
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
                let i = v.selected_item()?;
                match v.panel {
                    Panel::Bookmarks => self.navigate(web::Event::OpenBookmark(i)),
                    Panel::History => self.navigate(web::Event::OpenHistory(i)),
                    Panel::Downloads => match browser_downloads::open(v.transfers.get(i)?)? {
                        browser_downloads::Open::Show(path) => {
                            return Some(FileAction::Show(path, c == Open));
                        }
                        browser_downloads::Open::ChooseDestination => {
                            v.panel_to(Panel::Save(i), Apply)
                        }
                    },
                    _ => {}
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
            ClearHistory => v.panel_to(Panel::ConfirmHistory, Cancel),
            Install => {}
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

    fn navigate(&mut self, event: web::Event) {
        let from_address = matches!(event, web::Event::Address(_));
        let v = &mut self.view;
        let url = match update_library(&mut self.app, &mut v.data, event) {
            Some(web::Effect::Go(url)) => url,
            Some(web::Effect::InvalidAddress) => {
                self.feedback.notice(v.label(web::Label::Invalid), true);
                if from_address {
                    v.focus = Control::Address;
                }
                return;
            }
            _ => return,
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
        if v.reading {
            v.focus = Control::Canvas;
            return;
        }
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
                let event = web::Event::SaveBookmark {
                    index,
                    entry: Bookmark {
                        title: v.field.value().to_owned(),
                        url: v.url.value().to_owned(),
                    },
                };
                if update_library(&mut self.app, &mut v.data, event) != Some(web::Effect::Save) {
                    v.focus = Control::Url;
                    self.feedback.notice(v.label(web::Label::Invalid), true);
                    return None;
                }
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
            Panel::ConfirmHistory => {
                update_library(&mut self.app, &mut v.data, web::Event::ClearHistory);
                self.dirty = true;
                return self.activate(area, Control::History, clipboard);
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
            Panel::ConfirmHistory => v.panel_to(Panel::History, Control::ClearHistory),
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
                }
                v.editing = None;
                v.selection = None;
                v.focus = Control::Canvas;
            }
            _ => v.panel_to(Panel::Web, v.resume_focus()),
        }
    }
}
