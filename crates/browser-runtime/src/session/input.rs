use super::{Reply, Session};
use crate::page;
use crate::{Command, Event, Kind};
use serde_json::json;
use std::io;

impl Session<'_> {
    pub(super) fn command(&mut self, command: Command) -> io::Result<()> {
        let tab = self.active;
        match command {
            Command::Navigate(ref url) | Command::NewTab(ref url) => {
                let Some(url) = page::destination(url) else {
                    self.events.push(Event::Error("UNSUPPORTED_URL".into()));
                    return Ok(());
                };
                if matches!(command, Command::NewTab(_)) {
                    self.send(0, "Target.createTarget", json!({"url":url}))?;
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
                graphics,
                visible,
            } => {
                self.set_view(width, height, graphics, visible)?;
            }
            Command::Zoom(percent) => self.zoom(percent)?,
            Command::Activate(id) => self.resolve(id, None)?,
            Command::SetValue { id, value } => self.resolve(id, Some(value))?,
            Command::Text(text) => {
                if text.len() <= 512 * 1024 {
                    self.send(tab, "Input.insertText", json!({"text":text}))?;
                    self.view.invalidate();
                } else {
                    self.events.push(Event::Error("INPUT_TOO_LARGE".into()));
                }
            }
            Command::Key { key, modifiers } => self.key(&key, modifiers)?,
            Command::Pointer {
                frame,
                x,
                y,
                action,
            } => self.pointer(frame, x, y, action)?,
            Command::Copy => self.evaluate(page::SELECTION, Reply::Copy)?,
            Command::Find { text, backwards } => {
                let expression = format!("window.find({}, false, {backwards}, true)", json!(text));
                self.evaluate(&expression, Reply::Find)?;
            }
            Command::Upload { id, paths } => {
                let Some(state) = self
                    .tabs
                    .iter_mut()
                    .find(|v| v.picker.is_some_and(|v| v.0 == id))
                else {
                    self.events.push(Event::Error("STALE_ELEMENT".into()));
                    return Ok(());
                };
                let (_, node, multiple) = state.picker.take().unwrap();
                if (!multiple && paths.len() > 1)
                    || paths
                        .iter()
                        .any(|p| !p.is_absolute() || p.to_str().is_none() || !p.is_file())
                {
                    self.events.push(Event::Error("INVALID_UPLOAD".into()));
                    return Ok(());
                }
                let tab = state.info.id;
                if !paths.is_empty() {
                    self.send(
                        tab,
                        "DOM.setFileInputFiles",
                        json!({"files":paths,"backendNodeId":node}),
                    )?;
                    self.view.invalidate();
                }
            }
            Command::Dialog { id, accept, text } => {
                if let Some(state) = self.tabs.iter_mut().find(|v| v.dialog == Some(id)) {
                    state.dialog = None;
                    let tab = state.info.id;
                    self.send(
                        tab,
                        "Page.handleJavaScriptDialog",
                        json!({"accept":accept,"promptText":text}),
                    )?;
                }
            }
            Command::AcceptDownload(id) => self.downloads.accept(&mut self.pipe, &id)?,
            Command::CancelDownload(id) => self.downloads.cancel(&mut self.pipe, &id)?,
            Command::ClearSiteData => unreachable!(),
        }
        Ok(())
    }

    fn resolve(&mut self, id: u64, value: Option<String>) -> io::Result<()> {
        let Some(tab) = self.tab(self.active) else {
            return Ok(());
        };
        let Some(world) = tab.world else {
            return Ok(());
        };
        let current = self
            .view
            .page
            .items
            .iter()
            .find(|v| v.id == id && v.interactive());
        if tab.generation != (id >> 32)
            || current.is_none()
            || value.is_some()
                && !matches!(
                    current.map(|v| &v.kind),
                    Some(Kind::Input | Kind::Textarea | Kind::Password | Kind::Select(_))
                )
        {
            self.events.push(Event::Error("STALE_ELEMENT".into()));
            return Ok(());
        }
        self.request(
            self.active,
            "DOM.resolveNode",
            json!({
                "backendNodeId": id as u32,"executionContextId":world
            }),
            Reply::Object(value),
        )
    }

    pub(super) fn activate(
        &mut self,
        tab: u64,
        value: Option<String>,
        object: &str,
    ) -> io::Result<()> {
        if object.is_empty() || tab != self.active {
            self.events.push(Event::Error("STALE_ELEMENT".into()));
            return Ok(());
        }
        self.request(
            tab,
            "Runtime.callFunctionOn",
            json!({
                "objectId":object,"functionDeclaration":page::ACTIVATE,
                "arguments":[{"value":value}],"userGesture":true,"returnByValue":true
            }),
            Reply::Activated,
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

    fn key(&mut self, key: &str, modifiers: u8) -> io::Result<()> {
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
            "Delete" => 46,
            _ if key.len() == 1 => key.as_bytes()[0].to_ascii_uppercase(),
            _ => 0,
        };
        let key = if key == "Space" { " " } else { key };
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
            "type":event, "key":key,"windowsVirtualKeyCode":vk,
            "modifiers":modifiers, "text":input, "unmodifiedText":input,
        });
        if modifiers & (2 | 4) != 0 && matches!(key, "a" | "A") {
            data["commands"] = json!(["SelectAll"]);
        }
        self.send(self.active, "Input.dispatchKeyEvent", data)?;
        self.send(
            self.active,
            "Input.dispatchKeyEvent",
            json!({
                "type":"keyUp","key":key,"windowsVirtualKeyCode":vk,"modifiers":modifiers
            }),
        )?;
        self.view.invalidate();
        Ok(())
    }
}
