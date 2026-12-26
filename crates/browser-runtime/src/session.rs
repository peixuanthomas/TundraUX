use crate::downloads::Downloads;
use crate::page::{clean, destination, text};
use crate::pipe::Pipe;
use crate::{Command, Dialog, Event, Events, Page, Region, Tab};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use watchdog::ThreadCancellation;

mod input;
mod reading;
mod upload;
mod view;

struct TabState {
    info: Tab,
    target: String,
    session: String,
    frame: String,
    world: Option<u64>,
    generation: u64,
    loading: Option<Instant>,
    reported_http_error: bool,
    dialog: Option<PendingDialog>,
    picker: Option<upload::Chooser>,
}

struct PendingDialog {
    value: Dialog,
    announced: bool,
}

enum Reply {
    DownloadPolicy,
    NewTab(String),
    FrameTree,
    World,
    Navigate,
    NavigationHistory(i64),
    Changes,
    StartScreencast,
    Screenshot,
    Tree,
    Excerpt,
    Element(usize),
    Image(String),
    Object(input::Action),
    Activated,
    Edited(Option<(String, u8)>),
    Escape,
    InputDispatched,
    PointerMoved,
    FieldCopy,
    Copy,
    Find,
    File(upload::Request),
}

impl Reply {
    fn is_visual(&self) -> bool {
        matches!(
            self,
            Self::Changes
                | Self::StartScreencast
                | Self::Screenshot
                | Self::Tree
                | Self::Excerpt
                | Self::Element(_)
                | Self::Image(_)
        )
    }
}

struct Pending {
    tab: u64,
    generation: u64,
    since: Instant,
    reply: Reply,
}

pub(crate) struct Session<'a> {
    pipe: Pipe,
    events: &'a Events,
    serial: &'a mut u64,
    region: &'a mut Region,
    tabs: Vec<TabState>,
    active: u64,
    pending: HashMap<u64, Pending>,
    view: view::View,
    downloads: Downloads<'a>,
    html_url: Option<&'a str>,
}

fn tab_url(value: &Value) -> String {
    destination(text(value))
        .filter(|v| v.len() <= 8192)
        .unwrap_or_default()
}

impl Region {
    fn apply(&self, pipe: &mut Pipe, session: &str) -> io::Result<()> {
        let languages = match self.language.split_once('-') {
            Some((base, _)) => format!("{},{base}", self.language),
            None => self.language.clone(),
        };
        // An empty userAgent keeps the desktop user agent supplied at launch.
        pipe.send(
            session,
            "Emulation.setUserAgentOverride",
            json!({"userAgent":"","acceptLanguage":languages}),
        )?;
        pipe.send(
            session,
            "Emulation.setLocaleOverride",
            json!({"locale":self.language}),
        )?;
        pipe.send(
            session,
            "Emulation.setTimezoneOverride",
            json!({"timezoneId":self.timezone}),
        )?;
        Ok(())
    }
}

impl<'a> Session<'a> {
    pub(crate) fn new(
        pipe: Pipe,
        downloads: &'a Path,
        events: &'a Events,
        serial: &'a mut u64,
        region: &'a mut Region,
        html_url: Option<&'a str>,
    ) -> io::Result<Self> {
        let mut session = Self {
            pipe,
            events,
            serial,
            region,
            tabs: Vec::new(),
            active: 0,
            pending: HashMap::new(),
            view: view::View::default(),
            downloads: Downloads::new(downloads, events),
            html_url,
        };
        session.request(
            0,
            "Browser.setDownloadBehavior",
            if html_url.is_some() {
                json!({"behavior":"deny"})
            } else {
                json!({
                    "behavior":"allowAndName","downloadPath":downloads,"eventsEnabled":true,
                })
            },
            Reply::DownloadPolicy,
        )?;
        Ok(session)
    }

    fn next(&mut self) -> u64 {
        *self.serial += 1;
        *self.serial
    }

    fn tab(&self, id: u64) -> Option<&TabState> {
        self.tabs.iter().find(|t| t.info.id == id)
    }

    fn tab_mut(&mut self, id: u64) -> Option<&mut TabState> {
        self.tabs.iter_mut().find(|t| t.info.id == id)
    }

    fn send(&mut self, tab: u64, method: &str, params: Value) -> io::Result<u64> {
        let session = if tab == 0 {
            ""
        } else {
            &self
                .tabs
                .iter()
                .find(|t| t.info.id == tab)
                .ok_or(io::ErrorKind::NotFound)?
                .session
        };
        self.pipe.send(session, method, params)
    }

    fn request(&mut self, tab: u64, method: &str, params: Value, reply: Reply) -> io::Result<()> {
        if self.pending.len() >= 512 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let id = self.send(tab, method, params)?;
        let generation = self.tab(tab).map_or(0, |t| t.generation);
        self.pending.insert(
            id,
            Pending {
                tab,
                generation,
                since: Instant::now(),
                reply,
            },
        );
        Ok(())
    }

    pub(crate) fn run(
        &mut self,
        commands: &mpsc::Receiver<(u64, Command)>,
        cancel: &ThreadCancellation,
    ) -> io::Result<bool> {
        let start = Instant::now();
        let mut deferred = None;
        while !cancel.is_cancelled() {
            self.pipe.flush()?;
            for _ in 0..64 {
                let Some(message) = self.pipe.read()? else {
                    break;
                };
                if message.is_null() {
                    self.excerpt()?;
                } else if let Some(id) = message["id"].as_u64() {
                    if let Some(request) = self.pending.remove(&id)
                        && (request.tab == 0
                            || self
                                .tab(request.tab)
                                .is_some_and(|t| t.generation == request.generation))
                    {
                        self.reply(request.tab, request.reply, &message["result"])?;
                    }
                } else {
                    self.event(
                        text(&message["sessionId"]),
                        text(&message["method"]),
                        &message["params"],
                    )?;
                }
            }
            self.tick()?;
            if self.active == 0 {
                if start.elapsed() > Duration::from_secs(15) {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            // DOM evaluation can overtake input routed through Chromium's renderer queue.
            if self.pending.values().any(|v| {
                v.tab == self.active
                    && matches!(
                        v.reply,
                        Reply::Object(_)
                            | Reply::Activated
                            | Reply::Edited(_)
                            | Reply::FieldCopy
                            | Reply::Escape
                            | Reply::InputDispatched
                    )
            }) && self.tab(self.active).is_some_and(|v| v.dialog.is_none())
            {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            // Drain related mouse events together before decoding another large frame.
            let mut wait = if self.pipe.reading_message() {
                1
            } else if !self.pending.is_empty() || self.view.streaming() {
                4
            } else {
                32
            };
            let mut released = false;
            for _ in 0..32 {
                let next = deferred
                    .take()
                    .map(Ok)
                    .unwrap_or_else(|| commands.recv_timeout(Duration::from_millis(wait)));
                match next {
                    // Keep the second click in this batch. DOM commands must wait for the release.
                    Ok(next)
                        if released
                            && !matches!(
                                next.1,
                                Command::Pointer { .. } | Command::CancelPointer
                            ) =>
                    {
                        deferred = Some(next);
                        break;
                    }
                    Ok((_, Command::ClearSiteData)) => return Ok(true),
                    // A navigation or tab change must never redirect queued keystrokes to a new page.
                    Ok((
                        doc,
                        Command::Key { .. }
                        | Command::Text(_)
                        | Command::Copy
                        | Command::Find { .. },
                    )) if !self.tab(self.active).is_some_and(|t| t.generation == doc) => {}
                    Ok((_, command)) => {
                        let more =
                            matches!(command, Command::Pointer { .. } | Command::CancelPointer);
                        released |= matches!(
                            command,
                            Command::Pointer {
                                action: crate::Pointer::Release,
                                ..
                            }
                        );
                        self.command(command)?;
                        if !more {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(false),
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                }
                wait = 0;
            }
        }
        Ok(false)
    }

    fn tick(&mut self) -> io::Result<()> {
        self.downloads.retire(None);
        for tab in &mut self.tabs {
            if let Some(since) = tab.loading
                && since.elapsed() > Duration::from_secs(30)
                && tab.dialog.is_none()
                && !self.downloads.waiting(&tab.session)
            {
                self.pipe
                    .send(&tab.session, "Page.stopLoading", json!({}))?;
                tab.loading = None;
                self.events.push(Event::Error("NAVIGATION_TIMEOUT".into()));
            }
        }
        // A save dialog may hold the navigation at response headers until the user decides.
        let mut stalled = false;
        self.pending.retain(|_, p| {
            let navigation = matches!(p.reply, Reply::Navigate);
            if p.since.elapsed() < Duration::from_secs(if navigation { 30 } else { 15 }) {
                return true;
            }
            if let Some(tab) = self.tabs.iter().find(|t| t.info.id == p.tab)
                && (tab.dialog.is_some() || navigation && self.downloads.waiting(&tab.session))
            {
                return true;
            }
            stalled |= !navigation;
            false
        });
        if stalled {
            self.pending.retain(|_, p| !p.reply.is_visual());
            self.view.reset_text();
            self.events.push(Event::Error("RENDERER_TIMEOUT".into()));
        }
        self.sample()
    }

    fn publish_tabs(&mut self) {
        let tabs = self.tabs.iter().map(|t| t.info.clone()).collect();
        self.events.push(Event::Tabs {
            active: self.active,
            tabs,
        });
        self.publish_page();
    }

    fn publish_page(&mut self) {
        let Some(tab) = self.tabs.iter().find(|t| t.info.id == self.active) else {
            return;
        };
        // A temporary blank document would move keyboard focus back to the address bar.
        if tab.info.url == "about:blank" && (tab.frame.is_empty() || tab.loading.is_some()) {
            return;
        }
        self.view.page.tab = self.active;
        self.view.page.document = tab.generation;
        self.view.page.title.clone_from(&tab.info.title);
        self.view.page.url.clone_from(&tab.info.url);
        self.view.page.loading = tab.loading.is_some();
        self.events
            .publish(tab.generation, Event::Page(self.view.page.clone()));
    }

    fn switch(&mut self, id: u64) -> io::Result<()> {
        if self.active == id || self.tab(id).is_none() {
            return Ok(());
        }
        self.stop_capture()?;
        self.active = id;
        self.view.page = Page::default();
        self.setup_view()?;
        self.send(id, "Page.bringToFront", json!({}))?;
        self.publish_tabs();
        self.show_dialog();
        Ok(())
    }

    fn show_dialog(&mut self) {
        if let Some(dialog) = self.tab_mut(self.active).and_then(|t| t.dialog.as_mut())
            && !dialog.announced
        {
            dialog.announced = true;
            let message = dialog.value.clone();
            self.events.push(Event::Dialog(message));
        }
    }

    fn attach(&mut self, info: &Value, session: &str) -> io::Result<()> {
        if session.is_empty() {
            self.events.push(Event::Error("ATTACH_FAILED".into()));
            return Ok(());
        }
        self.region.apply(&mut self.pipe, session)?;
        self.pipe
            .send(session, "Runtime.runIfWaitingForDebugger", json!({}))?;
        if info["subtype"] == "prerender" {
            return Ok(());
        }
        if self.tabs.len() >= crate::MAX_TABS || (self.html_url.is_some() && !self.tabs.is_empty())
        {
            self.send(
                0,
                "Target.closeTarget",
                json!({"targetId":info["targetId"]}),
            )?;
            self.events.push(Event::Error("TAB_LIMIT".into()));
            return Ok(());
        }
        let id = self.next();
        self.tabs.push(TabState {
            info: Tab {
                id,
                title: clean(text(&info["title"]), 1024),
                url: tab_url(&info["url"]),
            },
            target: text(&info["targetId"]).into(),
            session: session.into(),
            generation: id,
            frame: String::new(),
            world: None,
            loading: None,
            reported_http_error: false,
            dialog: None,
            picker: None,
        });
        self.send(id, "Page.enable", json!({}))?;
        self.send(
            id,
            "Page.setInterceptFileChooserDialog",
            json!({"enabled":true}),
        )?;
        if let Some(url) = self.html_url {
            self.request(id, "Page.navigate", json!({"url":url}), Reply::Navigate)?;
            return self.switch(id);
        }
        self.send(
            id,
            "Fetch.enable",
            json!({"patterns":[
                {"resourceType":"Document","requestStage":"Response"},
                {"resourceType":"Other","requestStage":"Response"}
            ]}),
        )?;
        self.request(id, "Page.getFrameTree", json!({}), Reply::FrameTree)?;
        self.switch(id)
    }

    fn new_document(&mut self, tab: u64, frame: &Value) -> io::Result<()> {
        if frame["parentId"].is_string() || !frame["id"].is_string() {
            return Ok(());
        }
        let generation = self.next();
        let Some(state) = self.tab_mut(tab) else {
            return Ok(());
        };
        state.frame = text(&frame["id"]).into();
        state.generation = generation;
        state.world = None;
        state.picker = None;
        state.dialog = None;
        let url = if frame["unreachableUrl"].is_string() {
            &frame["unreachableUrl"]
        } else {
            &frame["url"]
        };
        state.info.url = tab_url(url);
        self.pending.retain(|_, v| v.tab != tab);
        self.request(
            tab,
            "Page.createIsolatedWorld",
            json!({
                "frameId":frame["id"],"worldName":"TundraUX"
            }),
            Reply::World,
        )?;
        if tab == self.active {
            self.view.page = Page::default();
            self.view.reset_text();
            self.view.reset_frame();
        }
        self.publish_tabs();
        Ok(())
    }

    fn target(&mut self, method: &str, data: &Value) -> io::Result<()> {
        let info = &data["targetInfo"];
        match method {
            "Target.attachedToTarget" => self.attach(info, text(&data["sessionId"]))?,
            "Target.targetInfoChanged" => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.target == info["targetId"]) {
                    tab.info.title = clean(text(&info["title"]), 1024);
                    let url = tab_url(&info["url"]);
                    if !url.is_empty() {
                        tab.info.url = url;
                    }
                    self.publish_tabs();
                }
            }
            "Target.targetDestroyed" | "Target.detachedFromTarget" => {
                let Some(pos) = self
                    .tabs
                    .iter()
                    .position(|t| t.target == data["targetId"] || t.session == data["sessionId"])
                else {
                    return Ok(());
                };
                let old = self.tabs.remove(pos);
                self.pending.retain(|_, v| v.tab != old.info.id);
                self.downloads.retire(Some(&old.session));
                if self.active == old.info.id {
                    self.active = 0;
                    if let Some(tab) = self.tabs.get(pos.min(self.tabs.len().saturating_sub(1))) {
                        self.switch(tab.info.id)?;
                    } else {
                        return Err(io::ErrorKind::BrokenPipe.into());
                    }
                } else {
                    self.publish_tabs();
                }
            }
            "Target.targetCrashed" => self.events.push(Event::Error("RENDERER_CRASHED".into())),
            _ => {}
        }
        Ok(())
    }

    fn event(&mut self, session: &str, method: &str, data: &Value) -> io::Result<()> {
        match method {
            "Browser.downloadWillBegin" => return self.downloads.starting(&mut self.pipe, data),
            "Browser.downloadProgress" => {
                self.downloads.progress(data);
                return Ok(());
            }
            v if v.starts_with("Target.") => return self.target(v, data),
            "Fetch.requestPaused" => {
                if let Some(code @ (403 | 429)) = data["responseStatusCode"].as_u64()
                    && data["resourceType"] == "Document"
                    && let Some(tab) = self.tab_mut(self.active)
                    && tab.session == session
                    && tab.frame == data["frameId"]
                {
                    tab.reported_http_error = true;
                    self.events.push(Event::Error(format!("HTTP_{code}")));
                }
                return self.downloads.intercept(&mut self.pipe, session, data);
            }
            _ => {}
        }
        let Some(tab) = self.tabs.iter_mut().find(|t| t.session == session) else {
            return Ok(());
        };
        let id = tab.info.id;
        match method {
            "Page.frameNavigated" => self.new_document(id, &data["frame"])?,
            "Page.navigatedWithinDocument" if tab.frame == data["frameId"] => {
                tab.info.url = tab_url(&data["url"]);
                self.publish_tabs();
            }
            "Page.frameStartedLoading" | "Page.frameStoppedLoading"
                if tab.frame == data["frameId"] =>
            {
                tab.loading = (method == "Page.frameStartedLoading").then(Instant::now);
                if tab.loading.is_some() {
                    tab.reported_http_error = false;
                }
                if id == self.active {
                    if tab.loading.is_none() {
                        self.view.await_paint();
                    }
                    self.view.invalidate();
                    self.publish_page();
                }
            }
            "Page.javascriptDialogOpening" => {
                let Some(origin) = crate::page::origin(text(&data["url"])) else {
                    self.send(id, "Page.handleJavaScriptDialog", json!({"accept":false}))?;
                    self.events.push(Event::Error("UNSUPPORTED_URL".into()));
                    return Ok(());
                };
                let value = Dialog {
                    id: self.next(),
                    tab: id,
                    origin,
                    kind: text(&data["type"]).into(),
                    message: clean(text(&data["message"]), 4096),
                    default: clean(text(&data["defaultPrompt"]), 1024),
                };
                self.tab_mut(id).unwrap().dialog = Some(PendingDialog {
                    value,
                    announced: false,
                });
                self.show_dialog();
            }
            "Page.javascriptDialogClosed" => tab.dialog = None,
            "Page.fileChooserOpened" => self.open_chooser(id, data)?,
            "Page.screencastFrame" => self.screencast(id, data)?,
            _ => {}
        }
        Ok(())
    }

    fn reply(&mut self, tab: u64, reply: Reply, data: &Value) -> io::Result<()> {
        match reply {
            Reply::DownloadPolicy => {
                if !data.is_object() {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                self.send(0, "Target.setDiscoverTargets", json!({"discover":true}))?;
                // Apply the language before pages opened by links can run their first script.
                self.send(
                    0,
                    "Target.setAutoAttach",
                    json!({"autoAttach":true,"flatten":true,"waitForDebuggerOnStart":true,
                        "filter":[{"type":"page"}]}),
                )?;
            }
            Reply::NewTab(url) => {
                if url != "about:blank"
                    && let Some(tab) = self.tabs.iter_mut().find(|t| t.target == data["targetId"])
                {
                    tab.loading = Some(Instant::now());
                    let id = tab.info.id;
                    self.request(id, "Page.navigate", json!({"url":url}), Reply::Navigate)?;
                }
            }
            Reply::FrameTree => self.new_document(tab, &data["frameTree"]["frame"])?,
            Reply::World => {
                self.tab_mut(tab).unwrap().world = data["executionContextId"].as_u64();
                if tab == self.active {
                    self.view.invalidate();
                }
            }
            Reply::Navigate => {
                let error = text(&data["errorText"]);
                // Chromium follows an empty HTTP refusal with a less specific navigation error.
                let duplicate = error == "net::ERR_HTTP_RESPONSE_CODE_FAILURE"
                    && self.tab(tab).is_some_and(|t| t.reported_http_error);
                if !error.is_empty() && error != "net::ERR_ABORTED" && !duplicate {
                    self.events.push(Event::Error(clean(error, 128)));
                }
            }
            Reply::NavigationHistory(direction) => {
                let index = data["currentIndex"].as_i64().unwrap_or(-1) + direction;
                if let Some(entry) = data["entries"][index as usize]["id"].as_i64() {
                    self.send(tab, "Page.navigateToHistoryEntry", json!({"entryId":entry}))?;
                }
            }
            Reply::File(request) => self.file_reply(tab, request, data)?,
            Reply::Copy | Reply::Find | Reply::Edited(_) | Reply::FieldCopy | Reply::Activated
                if tab != self.active => {}
            Reply::Copy => {
                let selection = text(&data["result"]["value"]);
                if !selection.is_empty() {
                    self.events.push(Event::Copied(selection.into()));
                }
            }
            Reply::Find => self
                .events
                .push(Event::Found(data["result"]["value"] == true)),
            Reply::Object(action) => {
                self.activate(tab, action, text(&data["object"]["objectId"]))?
            }
            Reply::Edited(key) => {
                if data["result"]["value"] != true {
                    self.events.push(Event::Error("STALE_INPUT".into()));
                } else if let Some((key, modifiers)) = key {
                    self.key(&key, modifiers)?;
                }
                self.view.invalidate();
            }
            Reply::Escape => {
                // DevTools sends the key to the renderer without Chromium's window-level Escape action.
                if tab == self.active {
                    self.evaluate(
                        "if (document.fullscreenElement) document.exitFullscreen()",
                        Reply::InputDispatched,
                    )?;
                }
            }
            Reply::InputDispatched => {
                if tab == self.active {
                    self.view.invalidate();
                    if self.view.mode == crate::ViewMode::Graphics {
                        self.view.await_paint();
                    }
                }
            }
            Reply::FieldCopy => match data["result"]["value"].as_str() {
                Some("") => {}
                Some(text) => self.events.push(Event::Copied(text.into())),
                _ => self.events.push(Event::Error("STALE_INPUT".into())),
            },
            Reply::Activated => {
                if data["result"]["value"] != true {
                    self.events.push(Event::Error("STALE_ELEMENT".into()));
                }
                self.view.invalidate();
            }
            other => {
                if tab == self.active {
                    self.view_reply(other, data)?
                }
            }
        }
        Ok(())
    }
}
