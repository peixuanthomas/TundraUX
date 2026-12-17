use super::*;

impl BrowserPageState {
    pub(super) fn key(
        &mut self,
        area: Rect,
        key: KeyInput,
        clipboard: &dyn TextClipboard,
    ) -> Option<FileAction> {
        use Control::*;
        use InputKey as K;
        let v = &mut self.view;
        v.hover = None;
        // A press on the page has already reached Chromium and needs a matching release.
        if v.pressed != Some(Canvas) {
            v.pressed = None;
        }
        if key.key == K::Escape {
            if v.pressed == Some(Canvas) {
                self.cancel_press();
            } else if v.panel == Panel::Web
                && v.focus == Canvas
                && v.graphics()
                && v.frame.is_some()
            {
                self.dom_key(key);
            } else if self.picker.is_none() {
                self.dismiss();
            }
            return None;
        }
        let m = key.modifiers;
        let ctrl = m.is_control() || m.super_key || m.meta;
        let focus = v.focus;
        let local = matches!(focus, Address | Field | Url);
        if v.web() {
            use crate::process_host::registry::Entry;
            use tundra_sdk::help::Key;
            let command = match key.key {
                K::Char(ch) if ctrl => Entry::Browser.command(Key::Ctrl(ch.to_ascii_lowercase())),
                K::Left if m.alt => Entry::Browser.command(Key::AltLeft),
                K::Right if m.alt => Entry::Browser.command(Key::AltRight),
                K::F(n) => Entry::Browser.command(Key::function(n)),
                _ => None,
            };
            let c = match command {
                Some("address") => {
                    v.focus = Address;
                    v.address.set_cursor(v.address.value().chars().count());
                    v.address.set_selection_anchor(Some(0));
                    v.editing = None;
                    return None;
                }
                Some("new-tab") => Some(New),
                Some("refresh") => Some(Refresh),
                Some("bookmark") => Some(Star),
                Some("find") => Some(Find),
                Some("downloads") => Some(Downloads),
                Some("zoom-in") => Some(ZoomIn),
                Some("zoom-out") => Some(ZoomOut),
                Some("back") => Some(Back),
                Some("forward") => Some(Forward),
                _ if ctrl && !local && matches!(key.key, K::Char('v' | 'V')) => {
                    self.paste_clipboard(area, clipboard, false);
                    return None;
                }
                _ if ctrl && !local && matches!(key.key, K::Char('c' | 'C')) => Some(Copy),
                _ => None,
            };
            if let Some(c) = c {
                return self.activate(area, c, clipboard);
            }
            match key.key {
                K::F(3) => {
                    self.find(m.shift, area);
                    return None;
                }
                K::Tab | K::BackTab if ctrl => {
                    if let Some(i) = v.tabs.iter().position(|t| t.id == v.page.tab) {
                        let n = v.tabs.len();
                        let dest = if key.key == K::BackTab || m.shift {
                            (i + n - 1) % n
                        } else {
                            (i + 1) % n
                        };
                        let id = v.tabs[dest].id;
                        return self.activate(area, Tab(id), clipboard);
                    }
                    return None;
                }
                _ => {}
            }
        }
        if v.new_tab() && !v.data.bookmarks.is_empty() && !key.has_non_shift_modifier() {
            let columns = BrowserView::SHORTCUT_COLUMNS;
            let end = v.data.bookmarks.len() - 1;
            let height = layout(area, v).body.height;
            let page = v.visible_rows(height).max(1) * columns;
            let next = match (focus, &key.key) {
                (Shortcut(i), K::Right) => Some(i + 1),
                (Shortcut(i), K::Left) => Some(i.saturating_sub(1)),
                (Shortcut(i), K::Up) if i < columns => {
                    v.focus = Address;
                    return None;
                }
                (Shortcut(i), K::Up) => Some(i - columns),
                (Shortcut(i), K::Down) => Some(i + columns),
                (Shortcut(i), K::PageUp) => Some(i.saturating_sub(page)),
                (Shortcut(i), K::PageDown) => Some(i + page),
                (Shortcut(_) | Canvas, K::Home) => Some(0),
                (Shortcut(_) | Canvas, K::End) => Some(end),
                (Address | Canvas, K::Down) => Some(v.scroll * columns),
                _ => None,
            };
            if let Some(i) = next {
                v.focus = Shortcut(i.min(end));
                scroll_to(v, i.min(end) / columns, height);
                return None;
            }
        }
        if v.web() && !v.new_tab() && v.graphics() && focus == Canvas {
            self.dom_key(key);
            return None;
        }
        if matches!(key.key, K::Tab | K::BackTab) {
            self.tab(area, key.key == K::BackTab || m.shift);
            return None;
        }
        if v.web() && v.editing.is_some() && matches!(focus, Row(_) | Canvas) {
            self.dom_key(key);
            return None;
        }
        let list = matches!(
            v.panel,
            Panel::Bookmarks | Panel::History | Panel::Downloads | Panel::Select(_)
        );
        if local && !(list && matches!(key.key, K::Up | K::Down | K::PageUp | K::PageDown)) {
            if key.key == K::Enter {
                if v.panel == Panel::Find && focus == Field {
                    self.find(m.shift, area);
                    return None;
                }
                if matches!(v.panel, Panel::Bookmark(_)) && focus == Field {
                    v.focus = Url;
                    return None;
                }
                return self.activate(area, focus, clipboard);
            }
            self.text_input(area, focus, InputEvent::Key(key));
            return None;
        }
        if key.has_non_shift_modifier() {
            return None;
        }
        if matches!(key.key, K::Enter | K::Space | K::Char(' ')) && focus != Canvas {
            if (v.panel == Panel::Engine || matches!(focus, Shortcut(_) | CloseTab(_) | Tab(_)))
                && layout(area, v).rect(focus).is_none()
            {
                return None;
            }
            return self.activate(area, focus, clipboard);
        }
        let height = layout(area, v).body.height;
        let step = usize::from(height.saturating_sub(1).max(1));
        let max = v.content_len().saturating_sub(1);
        let start = if list { v.selected } else { v.scroll };
        let next = match key.key {
            K::Down if list && focus == Field && !matches!(v.panel, Panel::Select(_)) => 0,
            K::Down => start.saturating_add(1),
            K::Up => start.saturating_sub(1),
            K::Home => 0,
            K::End => max,
            K::PageUp => start.saturating_sub(step),
            K::PageDown | K::Space | K::Char(' ') => start.saturating_add(step),
            K::Left | K::Right => {
                self.tab(area, key.key == K::Left);
                return None;
            }
            K::Delete if v.panel == Panel::Bookmarks => {
                return self.activate(area, Remove, clipboard);
            }
            _ => return None,
        }
        .min(max);
        if list && v.content_len() > 0 {
            v.selected = next;
            v.focus = Row(next);
            scroll_to(v, next, height);
        } else if v.web() {
            if v.graphics() && !v.new_tab() {
                self.dom_key(key);
            } else {
                v.focus = Canvas;
                v.set_offset(next, height);
            }
        } else if !list {
            self.tab(area, matches!(key.key, K::Up | K::PageUp | K::Home));
        }
        None
    }

    fn dom_key(&mut self, key: KeyInput) {
        use InputKey as K;
        let m = key.modifiers;
        let modifiers = u8::from(m.alt)
            | u8::from(m.is_control()) << 1
            | u8::from(m.meta || m.super_key) << 2
            | u8::from(m.shift || key.key == K::BackTab) << 3;
        let name = match key.key {
            K::Char(c) if !c.is_control() => c.to_string(),
            K::Space => " ".into(),
            K::Enter => "Enter".into(),
            K::Escape => "Escape".into(),
            K::Backspace => "Backspace".into(),
            K::Tab | K::BackTab => "Tab".into(),
            K::Insert => "Insert".into(),
            K::Delete => "Delete".into(),
            K::F(n @ 1..=24) => format!("F{n}"),
            K::Left => "ArrowLeft".into(),
            K::Right => "ArrowRight".into(),
            K::Up => "ArrowUp".into(),
            K::Down => "ArrowDown".into(),
            K::Home => "Home".into(),
            K::End => "End".into(),
            K::PageDown => "PageDown".into(),
            K::PageUp => "PageUp".into(),
            _ => return,
        };
        let is_text = modifiers & 7 == 0 && matches!(key.key, K::Char(_) | K::Space);
        let cmd = match (self.view.graphics(), self.view.editing, is_text) {
            // Media controls and form buttons listen for key events. IME text still needs insertText.
            (true, _, true) if !name.is_ascii() => Command::Text(name),
            (true, _, _) => Command::Key {
                key: name,
                modifiers,
            },
            (false, Some(id), true) => Command::Input { id, text: name },
            (false, Some(id), false) => Command::InputKey {
                id,
                key: name,
                modifiers,
            },
            _ => return,
        };
        self.commands.push_back(cmd);
    }

    pub(super) fn text_input(&mut self, area: Rect, control: Control, event: InputEvent) {
        let v = &mut self.view;
        let Some(rect) = layout(area, v).rect(control) else {
            return;
        };
        let Some(input) = native_input(v, control) else {
            return;
        };
        input.set_focused(true);
        input.handle_event_borderless(event, rect);
        v.focus = control;
        self.feedback.notice(String::new(), false);
        if v.panel == Panel::Find && control == Control::Field {
            v.selection = None;
        }
        if matches!(
            v.panel,
            Panel::Bookmarks | Panel::History | Panel::Select(_)
        ) {
            v.selected = 0;
            v.list_scroll = 0;
        }
    }

    pub(super) fn paste_clipboard(
        &mut self,
        area: Rect,
        clipboard: &dyn TextClipboard,
        from_button: bool,
    ) {
        match clipboard.read() {
            Ok(text) if !text.is_empty() => self.paste(area, text, from_button),
            _ => self.feedback.notice(i18n::tr!("web-empty-clip"), true),
        }
    }

    pub(super) fn paste(&mut self, area: Rect, text: String, from_button: bool) {
        use Control::*;
        let v = &mut self.view;
        let focus = v.focus;
        if matches!(focus, Address | Field | Url) {
            self.text_input(area, focus, InputEvent::Paste(text));
        } else if v.web() {
            // A shortcut on the toolbar must not send clipboard contents into the page.
            if from_button || matches!(focus, Canvas | Row(_)) {
                if v.graphics() && v.frame.is_some() {
                    self.commands.push_back(Command::Text(text));
                    return;
                }
                let target = v.editing.or(v.page.focused.filter(|_| from_button));
                if !v.graphics()
                    && let Some(id) = target
                    && v.page
                        .items
                        .iter()
                        .any(|i| i.id == id && !i.disabled && field(&i.kind))
                {
                    self.commands.push_back(Command::Input { id, text });
                    return;
                }
            }
            self.feedback.notice(v.label(web::Label::PasteTarget), true);
        }
    }

    fn tab(&mut self, area: Rect, reverse: bool) {
        let v = &mut self.view;
        let l = layout(area, v);
        let mut order = Vec::new();
        for &(c, _, _) in &l.controls {
            if matches!(c, Control::Row(_) | Control::Scroll | Control::Shortcut(_)) {
                continue;
            }
            order.push(c);
        }
        if v.new_tab() {
            order.extend((0..v.data.bookmarks.len()).map(Control::Shortcut));
        } else if v.web() && !v.graphics() {
            let mut previous = None;
            for (i, line) in v.lines.iter().enumerate() {
                let item = &v.page.items[line.index];
                if item.interactive() && previous != Some(line.index) {
                    previous = Some(line.index);
                    order.push(Control::Row(i));
                }
            }
        } else if !v.web() && v.selected_item().is_some() {
            order.push(Control::Row(v.selected));
        }
        if order.is_empty() {
            return;
        }
        let current = order.iter().position(|c| *c == v.focus);
        let n = order.len();
        let next = if v.focus == Control::Canvas && !v.graphics() && !reverse {
            order
                .iter()
                .position(|c| matches!(c,Control::Row(i) if *i>=v.scroll))
                .unwrap_or(0)
        } else if reverse {
            (current.unwrap_or(0) + n - 1) % n
        } else {
            current.map_or(0, |i| (i + 1) % n)
        };
        v.focus = order[next];
        v.editing = None;
        if let Control::Shortcut(i) = v.focus {
            scroll_to(v, i / BrowserView::SHORTCUT_COLUMNS, l.body.height);
        } else if let Control::Row(i) = v.focus {
            scroll_to(v, i, l.body.height);
            if v.web() {
                let item = &v.page.items[v.lines[i].index];
                if field(&item.kind) {
                    v.selection = None;
                    v.editing = Some(item.id);
                    self.commands.push_back(Command::Activate(item.id));
                }
            }
        }
    }

    pub(super) fn find(&mut self, backwards: bool, area: Rect) {
        let v = &mut self.view;
        let text = v.field.value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        if v.graphics() {
            self.commands.push_back(Command::Find { text, backwards });
            return;
        }
        if let Some(row) = v.find_text(&text, backwards) {
            scroll_to(v, row, layout(area, v).body.height);
            self.feedback.notice(String::new(), false);
        } else {
            self.feedback.notice(i18n::tr!("web-not-found"), true);
        }
    }
}
