use super::{Reply, Session};
use crate::page;
use crate::{Command, Event, Kind};
use serde_json::json;
use std::io;

pub(super) enum Action {
    Activate(Option<String>),
    Text(String),
    Key(String, u8),
    Copy,
}

impl Action {
    fn stale(&self) -> Event {
        Event::Error(
            if matches!(self, Self::Activate(_)) {
                "STALE_ELEMENT"
            } else {
                "STALE_INPUT"
            }
            .into(),
        )
    }
}

impl Session<'_> {
    pub(super) fn command(&mut self, command: Command) -> io::Result<()> {
        let tab = self.active;
        match command {
            Command::SetRegion(region) => {
                *self.region = region;
                for tab in &self.tabs {
                    self.region.apply(&mut self.pipe, &tab.session)?;
                }
            }
            Command::Navigate(ref url) | Command::NewTab(ref url) => {
                let Some(url) = page::destination(url) else {
                    self.events.push(Event::Error("UNSUPPORTED_URL".into()));
                    return Ok(());
                };
                if matches!(command, Command::NewTab(_)) {
                    // Creating a target with its URL can start the request before we set its language.
                    self.request(
                        0,
                        "Target.createTarget",
                        json!({"url":"about:blank"}),
                        Reply::NewTab(url),
                    )?;
                } else {
                    self.request(tab, "Page.navigate", json!({"url":url}), Reply::Navigate)?;
                }
            }
            Command::Back | Command::Forward => {
                let step = if matches!(command, Command::Back) {
                    -1
                } else {
                    1
                };
                self.request(
                    tab,
                    "Page.getNavigationHistory",
                    json!({}),
                    Reply::NavigationHistory(step),
                )?;
            }
            Command::Reload => {
                self.send(tab, "Page.reload", json!({}))?;
            }
            Command::Stop => {
                self.send(tab, "Page.stopLoading", json!({}))?;
            }
            Command::SwitchTab(id) => self.switch(id)?,
            Command::CloseTab(id) => {
                if let Some(state) = self.tab(id) {
                    if self.tabs.len() == 1 {
                        self.send(id, "Page.navigate", json!({"url":"about:blank"}))?;
                    } else {
                        self.send(0, "Target.closeTarget", json!({"targetId":state.target}))?;
                    }
                }
            }
            Command::Viewport {
                width,
                height,
                mode,
                visible,
                jpeg_height,
            } => {
                self.set_view(width, height, mode, visible, jpeg_height)?;
            }
            Command::Zoom(percent) => self.zoom(percent)?,
            Command::Activate(id) => self.resolve(id, Action::Activate(None))?,
            Command::SetValue { id, value } => self.resolve(id, Action::Activate(Some(value)))?,
            Command::Text(text) | Command::Input { text, .. } if text.len() > 512 * 1024 => {
                self.events.push(Event::Error("INPUT_TOO_LARGE".into()));
            }
            Command::Input { id, text } => self.resolve(id, Action::Text(text))?,
            Command::InputKey { id, key, modifiers } => {
                self.resolve(id, Action::Key(key, modifiers))?
            }
            Command::InputCopy(id) => self.resolve(id, Action::Copy)?,
            Command::Text(_) | Command::Key { .. }
                if self.view.mode != crate::ViewMode::Graphics =>
            {
                self.events.push(Event::Error("STALE_INPUT".into()));
            }
            Command::Text(text) => {
                self.request(
                    tab,
                    "Input.insertText",
                    json!({"text":text}),
                    Reply::InputDispatched,
                )?;
            }
            Command::Key { key, modifiers } => self.key(&key, modifiers)?,
            Command::Pointer {
                frame,
                x,
                y,
                action,
            } => self.pointer(frame, x, y, action)?,
            Command::CancelPointer => self.cancel_pointer()?,
            Command::Copy => self.evaluate(page::SELECTION, Reply::Copy)?,
            Command::Find { text, backwards } => {
                let expression = format!("window.find({}, false, {backwards}, true)", json!(text));
                self.evaluate(&expression, Reply::Find)?;
            }
            Command::Upload { id, paths } => self.upload(id, paths)?,
            Command::Dialog { id, accept, text } => {
                let Some(dialog) = self
                    .tabs
                    .iter_mut()
                    .filter_map(|v| v.dialog.as_mut())
                    .find(|d| d.value.id == id)
                else {
                    return Ok(());
                };
                if dialog.value.tab != tab {
                    dialog.announced = false;
                    return Ok(());
                }
                let mut answer = json!({"accept":accept});
                if accept && dialog.value.kind == "prompt" {
                    answer["promptText"] = text.into();
                }
                self.send(tab, "Page.handleJavaScriptDialog", answer)?;
            }
            Command::AcceptDownload(id) => self.downloads.accept(&mut self.pipe, &id)?,
            Command::CancelDownload(id) => self.downloads.cancel(&mut self.pipe, &id)?,
            Command::ClearSiteData => unreachable!(),
        }
        Ok(())
    }

    fn resolve(&mut self, id: u64, action: Action) -> io::Result<()> {
        let Some(tab) = self.tab(self.active) else {
            return Ok(());
        };
        let Some(world) = tab.world else {
            self.events.push(action.stale());
            return Ok(());
        };
        let current = self
            .view
            .page
            .items
            .iter()
            .find(|v| v.id == id && v.interactive());
        let allowed = match current.map(|item| &item.kind) {
            None => false,
            Some(Kind::Input | Kind::Textarea | Kind::Password) => true,
            Some(Kind::Select(_)) => matches!(action, Action::Activate(_)),
            Some(_) => matches!(action, Action::Activate(None)),
        };
        if tab.generation != (id >> 32) || !allowed {
            self.events.push(action.stale());
            return Ok(());
        }
        self.request(
            self.active,
            "DOM.resolveNode",
            json!({
                "backendNodeId": id as u32,"executionContextId":world
            }),
            Reply::Object(action),
        )
    }

    pub(super) fn activate(&mut self, tab: u64, action: Action, object: &str) -> io::Result<()> {
        if tab != self.active {
            if !object.is_empty() {
                self.send(tab, "Runtime.releaseObject", json!({"objectId":object}))?;
            }
            return Ok(());
        }
        if object.is_empty() {
            self.events.push(action.stale());
            return Ok(());
        }
        let (script, arguments, reply) = match action {
            Action::Activate(value) => (page::ACTIVATE, json!([{"value":value}]), Reply::Activated),
            Action::Text(text) => (
                page::EDIT,
                json!([{"value":"text"},{"value":text}]),
                Reply::Edited(None),
            ),
            Action::Key(key, modifiers) => (
                page::EDIT,
                json!([{"value":"key"}]),
                Reply::Edited(Some((key, modifiers))),
            ),
            Action::Copy => (page::EDIT, json!([{"value":"copy"}]), Reply::FieldCopy),
        };
        self.request(
            tab,
            "Runtime.callFunctionOn",
            json!({
                "objectId":object,"functionDeclaration":script,
                "arguments":arguments,"userGesture":true,"returnByValue":true
            }),
            reply,
        )?;
        self.send(tab, "Runtime.releaseObject", json!({"objectId":object}))?;
        Ok(())
    }

    pub(super) fn evaluate(&mut self, expression: &str, reply: Reply) -> io::Result<()> {
        let Some(world) = self.tab(self.active).and_then(|v| v.world) else {
            return Ok(());
        };
        self.request(
            self.active,
            "Runtime.evaluate",
            json!({
                "expression":expression,"contextId":world,"returnByValue":true,
            }),
            reply,
        )
    }

    pub(super) fn key(&mut self, key: &str, modifiers: u8) -> io::Result<()> {
        let vk = match key {
            "Backspace" => 8,
            "Tab" => 9,
            "Enter" => 13,
            "Escape" => 27,
            " " | "Space" => 32,
            "PageUp" => 33,
            "PageDown" => 34,
            "End" => 35,
            "Home" => 36,
            "ArrowLeft" => 37,
            "ArrowUp" => 38,
            "ArrowRight" => 39,
            "ArrowDown" => 40,
            "Insert" => 45,
            "Delete" => 46,
            _ if key.len() == 1 => key.as_bytes()[0].to_ascii_uppercase(),
            _ => key
                .strip_prefix('F')
                .and_then(|number| number.parse::<u8>().ok())
                .filter(|n| (1..=24).contains(n))
                .map_or(0, |n| 111 + n),
        };
        let key = if key == "Space" { " " } else { key };
        let code = match key.as_bytes() {
            b" " => "Space".to_owned(),
            [letter] if letter.is_ascii_alphabetic() => format!("Key{}", key.to_ascii_uppercase()),
            [digit] if digit.is_ascii_digit() => format!("Digit{key}"),
            [_] => String::new(),
            _ => key.to_owned(),
        };
        let input = if key == "Enter" {
            "\r"
        } else if key.chars().count() == 1 && modifiers & !8 == 0 {
            key
        } else {
            ""
        };
        let event = if input.is_empty() {
            "rawKeyDown"
        } else {
            "keyDown"
        };
        let mut data = json!({
            "type":event, "key":key, "code":code, "windowsVirtualKeyCode":vk,
            "modifiers":modifiers, "text":input, "unmodifiedText":input,
        });
        if modifiers & (2 | 4) != 0 && matches!(key, "a" | "A") {
            data["commands"] = json!(["SelectAll"]);
        }
        self.send(self.active, "Input.dispatchKeyEvent", data)?;
        let reply = if key == "Escape" && modifiers == 0 {
            Reply::Escape
        } else {
            Reply::InputDispatched
        };
        self.request(
            self.active,
            "Input.dispatchKeyEvent",
            json!({
                "type":"keyUp","key":key,"code":code,"windowsVirtualKeyCode":vk,"modifiers":modifiers
            }),
            reply,
        )
    }
}
