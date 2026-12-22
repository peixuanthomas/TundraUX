//! One host per browser window. Only browser-runtime owns Chromium and its pipes.
use super::page_state::BrowserPageState;
use super::*;
use browser_runtime::{Browser, Command, DownloadState, Event, Region, ViewMode};
use tundra_sdk::web::Library as BrowserData;
use tundra_sdk::{App, Instance, Launch, web};
use ui::browser::{BrowserView, Control, Panel};
use update_service::{UpdateCancellation, browser as engine};
use web::{Job, WebTemplate};

mod downloads;
mod management;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct BrowserHost {
    browser: Option<Browser>,
    region: Option<Region>,
    published: Option<BrowserSettings>,
    settings_error: Option<String>,
    profile: Option<Profile>,
    management: Option<management::Operation>,
    checked: Option<Instant>,
    save: Option<Worker<()>>,
    pending_save: Option<Arc<BrowserData>>,
    deliveries: HashMap<String, Worker<PathBuf>>,
    samples: HashMap<String, (Instant, u64)>,
    prompts: VecDeque<Prompt>,
    viewport: Option<Command>,
    jpeg_height: Option<u16>,
    layout: Option<(Rect, Panel, Rect)>,
}

enum Prompt {
    Save(usize),
    Upload(browser_runtime::Upload),
    Dialog(browser_runtime::Dialog),
}

#[derive(Clone)]
struct Profile {
    storage: StorageManager,
    user: String,
}

struct Worker<T> {
    task: ManagedThreadHandle<()>,
    cancel: UpdateCancellation,
    done: mpsc::Receiver<io::Result<T>>,
}

impl<T: Send + 'static> Worker<T> {
    fn start(
        watchdog: &AppWatchdog,
        name: &'static str,
        work: impl FnOnce(&UpdateCancellation) -> io::Result<T> + Send + 'static,
    ) -> io::Result<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let group = watchdog.task_group("browser-host");
        group.reap_finished();
        let id = TaskId::new(format!("{name}-{}", NEXT.fetch_add(1, Ordering::Relaxed)))
            .map_err(io::Error::other)?;
        let (tx, done) = platform::task_events::channel();
        let cancel = UpdateCancellation::default();
        let token = cancel.clone();
        let mut work = Some(work);
        let task = group
            .spawn_thread_with_cancellation(TaskSpec::one_shot(id), move |cancellation| {
                let result = work.take().unwrap()(&token.with_watchdog(cancellation));
                let _ = tx.send(result);
            })
            .map_err(io::Error::other)?;
        Ok(Self { task, cancel, done })
    }

    fn poll(&self) -> Option<io::Result<T>> {
        match self.done.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(io::ErrorKind::BrokenPipe.into())),
        }
    }
}

fn failed(feedback: &mut page_state::BrowserFeedback, error: impl ToString) {
    feedback.notice(i18n::tr!("web-failed", error = error.to_string()), true);
}

fn browser_error(error: String) -> String {
    if error.ends_with("_TIMEOUT") || error.ends_with("_TIMED_OUT") {
        i18n::tr!("web-timeout", error = error)
    } else if error.starts_with("net::ERR_CERT_") || error.contains("_CERTIFICATE_") {
        i18n::tr!("web-certificate-error", error = error)
    } else if error == "net::ERR_NAME_NOT_RESOLVED" || error.starts_with("net::ERR_DNS_") {
        i18n::tr!("web-dns-error", error = error)
    } else if error == "net::ERR_HTTP_RESPONSE_CODE_FAILURE" {
        i18n::tr!("web-http-error", error = error)
    } else if error == "HTTP_403" {
        i18n::tr!("web-forbidden")
    } else if error == "HTTP_429" {
        i18n::tr!("web-rate-limited")
    } else if error.starts_with("net::") {
        i18n::tr!("web-network-error", error = error)
    } else if error == "RENDERER_CRASHED" || error.starts_with("CHROMIUM_") {
        i18n::tr!("web-crashed", error = error)
    } else {
        i18n::tr!("web-failed", error = error)
    }
}

pub(super) fn application(slot: &mut Option<Instance<WebTemplate>>) -> &mut Instance<WebTemplate> {
    slot.get_or_insert_with(|| {
        let mut app = crate::process_host::registry::browser();
        app.start(Launch::default());
        app
    })
}

pub(super) fn update_library(
    slot: &mut Option<Instance<WebTemplate>>,
    data: &mut Arc<BrowserData>,
    event: web::Event,
) -> Option<web::Effect> {
    let app = application(slot);
    if !Arc::ptr_eq(data, app.page().library) {
        app.update(web::Event::Library(data.clone()));
    }
    let effect = app.update(event).pop();
    if effect == Some(web::Effect::Save) {
        *data = app.page().library.clone();
    }
    effect
}

fn engine_status(view: &ui::browser::EngineView) -> web::Engine {
    use engine::Phase;
    web::Engine {
        installed: view.installed.clone(),
        available: view
            .available
            .as_ref()
            .map(|release| release.version.clone()),
        damaged: view.damaged,
        can_reinstall: view.recovery.can_reinstall,
        can_rollback: view.recovery.can_rollback,
        progress: view.progress.map(|progress| match progress.phase {
            Phase::Checking => web::Progress::Checking,
            Phase::Downloading => web::Progress::Downloading {
                downloaded: progress.downloaded,
                total: progress.total,
            },
            Phase::Extracting => web::Progress::Extracting,
            Phase::Verifying => web::Progress::Verifying,
        }),
        busy: view.busy,
        running: view.running,
    }
}

impl BrowserPageState {
    fn prompt_open(&self) -> bool {
        self.view.modal()
            || self.picker.is_some()
            || matches!(self.view.panel, Panel::Bookmark(_) | Panel::Select(_))
    }

    fn restore_tabs(&mut self) {
        let event = web::Event::Restore {
            incoming: self.links.drain(..).collect(),
            limit: browser_runtime::MAX_TABS,
        };
        if let Some(web::Effect::Open(links)) =
            update_library(&mut self.app, &mut self.view.data, event)
        {
            self.links = links.into();
        }
    }

    fn open_pending_links(&mut self) {
        if self.links.is_empty() || self.prompt_open() {
            return;
        }
        self.view.editing = None;
        self.view.panel_to(Panel::Web, Control::Canvas);
        if self.view.page.tab == 0
            && let Some(url) = self.links.pop_front()
        {
            self.commands.push_back(Command::Navigate(url));
        }
        self.commands
            .extend(self.links.drain(..).map(Command::NewTab));
    }
}

impl BrowserHost {
    pub(super) fn poll(
        &mut self,
        state: &mut ShellSession,
        platform: &dyn Platform,
        watchdog: &AppWatchdog,
        visible: bool,
    ) -> bool {
        let main = match state.shell_layout_for(Rect::new(
            0,
            0,
            state.terminal_size.0,
            state.terminal_size.1,
        )) {
            ui::ShellLayout::Full { main, .. } | ui::ShellLayout::Compact(main) => main,
        };
        let clipboard = state.text_clipboard();
        let language = state.language.clone();
        let mut changed = false;
        if self.profile.is_none() {
            let (Some(storage), Some(auth)) =
                (state.storage_manager.clone(), state.app.auth_session())
            else {
                let feedback = &mut state.pages.browser.feedback;
                if feedback.error.is_some() {
                    return false;
                }
                feedback.notice(i18n::tr!("web-failed-data"), true);
                state.publish_browser_notices();
                return true;
            };
            self.profile = Some(Profile {
                storage,
                user: auth.user_id.clone(),
            });
            let page = &mut state.pages.browser;
            match engine::directory(platform) {
                Ok(directory) => {
                    page.view.engine.directory = directory;
                    page.job = Some(Job::Start);
                }
                Err(error) => failed(&mut page.feedback, error),
            }
            changed = true;
        }
        let images = state.render_capabilities().image_protocol;
        self.jpeg_height = state.jpeg_height;
        let graphical_icons = state.graphical_icons_enabled();
        let can_install = !state.is_strict_guest();
        let cell = state.terminal_image_cell_size;
        let timezone = state
            .app
            .storage_config()
            .timezone
            .trim()
            .parse::<chrono_tz::Tz>()
            .unwrap_or(chrono_tz::UTC)
            .name();
        let page = &mut *state.pages.browser;
        if self
            .region
            .as_ref()
            .is_none_or(|region| region.language != language.code() || region.timezone != timezone)
        {
            let region = Region::new(language.code(), timezone);
            if page.view.engine.running {
                page.commands.push_back(Command::SetRegion(region.clone()));
            }
            self.region = Some(region);
        }
        if page.view.image_support != images
            || page.view.graphical_icons != graphical_icons
            || page.view.cell != cell
        {
            let graphics = page.view.graphics();
            page.view.image_support = images;
            page.view.graphical_icons = graphical_icons;
            page.view.cell = cell;
            if page.view.reading {
                page.view.wrap_width = 0;
            }
            if graphics != page.view.graphics() && page.view.web() {
                page.cancel_press();
                page.view.selection = None;
                page.view.editing = None;
                if matches!(page.view.focus, Control::Row(_)) {
                    page.view.focus = Control::Canvas;
                }
            }
            changed = true;
        }
        if page.job == Some(Job::Install) {
            self.settings_error = None;
        }
        if page.job.is_none()
            && self.management.as_ref().is_none_or(|op| !op.startup())
            && let Some(action) = page.settings_actions.pop_front()
        {
            self.settings_error = None;
            let event = web::Event::Change {
                request: action,
                engine: engine_status(&page.view.engine),
            };
            if let Some(effect) = update_library(&mut page.app, &mut page.view.data, event) {
                match effect {
                    web::Effect::Save => page.dirty = true,
                    web::Effect::ClearLiveSites => page.commands.push_back(Command::ClearSiteData),
                    web::Effect::Manage(job) => page.job = Some(job),
                    _ => unreachable!("preference operation"),
                }
            }
            changed = true;
        }
        changed |= self.manage(page, watchdog, language);
        changed |= self.poll_browser(page, watchdog, &clipboard, main, visible);
        changed |= self.save_data(page, watchdog);
        let view = &mut page.view;
        let app = application(&mut page.app);
        let engine = engine_status(&view.engine);
        app.update(web::Event::FirstRun {
            engine: engine.clone(),
            can_install: can_install
                && view.panel == Panel::Engine
                && !view.engine.directory.as_os_str().is_empty()
                && self.management.as_ref().is_none_or(|op| {
                    op.requested == Job::Check && !op.worker.cancel.is_cancelled()
                }),
        });
        let offer_install = app.page().offer_install;
        if view.offer_install != offer_install {
            view.offer_install = offer_install;
            if view.panel == Panel::Engine {
                view.panel_to(
                    Panel::Engine,
                    if offer_install {
                        Control::Install
                    } else {
                        Control::Settings
                    },
                );
            }
            changed = true;
        }
        let error = self.settings_error.as_deref().or_else(|| {
            page.feedback
                .error
                .as_deref()
                .filter(|_| view.panel == Panel::Engine)
        });
        let status = BrowserSettings {
            provider: view.data.search_engine,
            restore_tabs: view.data.restore_tabs,
            engine,
            error: error.map(str::to_owned),
            error_reported: error.is_some(),
        };
        if self.published.as_ref() != Some(&status) {
            self.published = Some(status.clone());
            state
                .window_launches
                .push_back(WindowRequest::BrowserStatus(status));
        }
        state.publish_browser_notices();
        changed
    }

    fn poll_browser(
        &mut self,
        page: &mut BrowserPageState,
        watchdog: &AppWatchdog,
        clipboard: &dyn TextClipboard,
        main: Rect,
        visible: bool,
    ) -> bool {
        let mut changed = false;
        if self.browser.is_some() {
            // Dispatch input against the document the user saw before consuming newer snapshots.
            self.send_commands(page);
            while page.commands.is_empty()
                && let Some(event) = self.browser.as_ref().and_then(Browser::try_recv)
            {
                self.event(page, event, clipboard, main.width);
                changed = true;
            }
            changed |= self.show_prompt(page);
            changed |= self.poll_downloads(page, watchdog);
            changed |= self.update_viewport(&mut page.view, main, visible);
        }
        changed
    }

    fn send_commands(&mut self, page: &mut BrowserPageState) {
        page.open_pending_links();
        while let Some(command) = page.commands.pop_front() {
            if let Command::CancelDownload(id) = &command {
                if self.cancel_download(&mut page.view, id) {
                    continue;
                }
            } else if command == Command::ClearSiteData {
                self.cancel_downloads(&mut page.view);
            }
            // A full queue must not silently lose a paste, file confirmation or dialog answer.
            if let Err(error) = self.browser.as_ref().unwrap().send(command.clone()) {
                if error.kind() == io::ErrorKind::WouldBlock {
                    page.commands.push_front(command);
                }
                break;
            }
        }
    }

    fn event(
        &mut self,
        page: &mut BrowserPageState,
        event: Event,
        clipboard: &dyn TextClipboard,
        width: u16,
    ) {
        let v = &mut page.view;
        match event {
            Event::Tabs { active, tabs } => {
                let count = ui::browser::tab_capacity(width);
                v.first_tab = v.first_tab.min(tabs.len().saturating_sub(count));
                if active != v.page.tab
                    && let Some(i) = tabs.iter().position(|t| t.id == active)
                {
                    v.first_tab = v.first_tab.clamp((i + 1).saturating_sub(count), i);
                }
                let app = application(&mut page.app);
                app.update(web::Event::Tabs { active, tabs });
                v.tabs = app.page().tabs.to_vec();
            }
            Event::Page(next) => {
                if v.panel == Panel::Dialog
                    && let Some(dialog) = v.dialog.take_if(|dialog| dialog.tab != next.tab)
                {
                    self.prompts.push_back(Prompt::Dialog(dialog));
                    v.field.set_value("");
                    v.panel_to(Panel::Web, Control::Canvas);
                }
                update_page(page, next, width.saturating_sub(1));
            }
            Event::Frame(frame) => {
                if v.graphics()
                    && v.web()
                    && frame.tab == v.page.tab
                    && matches!(self.viewport, Some(Command::Viewport { visible: true, .. }))
                {
                    v.frame = Some(frame);
                }
            }
            Event::Dialog(dialog) => self.prompts.push_back(Prompt::Dialog(dialog)),
            Event::Upload(upload) => self.prompts.push_back(Prompt::Upload(upload)),
            Event::Download(download) => self.download(v, download),
            Event::Copied(text) => match clipboard.write(text) {
                Ok(()) => page.feedback.notice(i18n::tr!("web-copied"), false),
                Err(_) => page.feedback.notice(i18n::tr!("web-clipboard-error"), true),
            },
            Event::Found(found) => page.feedback.notice(
                if found {
                    String::new()
                } else {
                    i18n::tr!("web-not-found")
                },
                !found,
            ),
            Event::SiteDataCleared => {
                self.reset_page(page);
                page.view.panel_to(Panel::Web, Control::Address);
                page.feedback.notice(String::new(), false);
            }
            Event::Error(error) if error == "STALE_INPUT" => {
                v.editing = None;
                page.feedback.notice(i18n::tr!("web-stale-input"), true);
            }
            Event::Error(error) => page.feedback.notice(browser_error(error), true),
            Event::Closed => {
                self.browser.take();
                self.reset_page(page);
                page.view.engine.running = false;
                page.view.panel_to(Panel::Engine, Control::Settings);
                if page.feedback.error.is_none() {
                    page.feedback
                        .notice(page.view.label(web::Label::Closed), true);
                }
            }
        }
    }

    fn show_prompt(&mut self, page: &mut BrowserPageState) -> bool {
        if page.prompt_open() {
            return false;
        }
        let v = &mut page.view;
        for _ in 0..self.prompts.len() {
            let Some(prompt) = self.prompts.pop_front() else {
                break;
            };
            match prompt {
                Prompt::Upload(upload) => {
                    v.upload = Some(upload);
                    v.panel_to(Panel::Upload, Control::Apply);
                }
                Prompt::Save(i) => {
                    if !v.transfers.get(i).is_some_and(|t| t.can_choose_path()) {
                        continue;
                    }
                    v.panel_to(Panel::Save(i), Control::Apply);
                }
                Prompt::Dialog(dialog) => {
                    if dialog.tab != v.page.tab {
                        if v.tabs.iter().any(|tab| tab.id == dialog.tab) {
                            self.prompts.push_back(Prompt::Dialog(dialog));
                        }
                        continue;
                    }
                    let focus = if dialog.kind == "prompt" {
                        v.field = ui::browser::input("web.prompt", i18n::tr!("web-dialog"));
                        v.field.set_value(&dialog.default);
                        Control::Field
                    } else {
                        Control::Apply
                    };
                    v.dialog = Some(dialog);
                    v.panel_to(Panel::Dialog, focus);
                }
            }
            return true;
        }
        false
    }

    fn update_viewport(&mut self, v: &mut BrowserView, main: Rect, visible: bool) -> bool {
        let Some(browser) = &self.browser else {
            return false;
        };
        // The toolbar's height only changes when switching panels or resizing the window.
        let body = match self.layout {
            Some((area, panel, body)) if area == main && panel == v.panel => body,
            _ => {
                let body = ui::browser::layout(main, v).body;
                self.layout = Some((main, v.panel, body));
                body
            }
        };
        let width = body.width.saturating_sub(1);
        let mut changed = false;
        if v.new_tab() {
            let before = v.scroll;
            v.set_offset(v.scroll, body.height);
            changed |= before != v.scroll;
        } else if v.web() && !v.graphics() {
            let before = (v.scroll, v.wrap_width);
            v.reflow(width);
            v.set_offset(v.scroll, body.height);
            changed = before != (v.scroll, v.wrap_width);
        }
        let (width, height) = browser_runtime::viewport_size(
            u32::from(body.width) * u32::from(v.cell[0]),
            u32::from(body.height) * u32::from(v.cell[1]),
        );
        let viewport = Command::Viewport {
            jpeg_height: self.jpeg_height,
            width,
            height,
            visible: visible && v.web() && !body.is_empty(),
            mode: if v.new_tab() {
                ViewMode::Text
            } else if v.reading {
                ViewMode::Reading {
                    images: v.image_support,
                }
            } else if v.graphics() {
                ViewMode::Graphics
            } else {
                ViewMode::Text
            },
        };
        if self.viewport.as_ref() != Some(&viewport) && browser.send(viewport.clone()).is_ok() {
            if !matches!(&self.viewport, Some(Command::Viewport {
                width: w, height: h, mode: ViewMode::Graphics, visible: true, ..
            }) if (*w, *h) == (width, height) && visible && v.graphics() && v.web() && !v.new_tab())
            {
                v.frame = None;
            }
            self.viewport = Some(viewport);
            changed = true;
        }
        changed
    }

    fn reset_page(&mut self, page: &mut BrowserPageState) {
        self.prompts.clear();
        self.viewport = None;
        page.commands.clear();
        application(&mut page.app).update(web::Event::Reset);
        page.picker = None;
        let v = &mut page.view;
        self.cancel_downloads(v);
        v.page = Arc::default();
        v.reading = false;
        v.tabs.clear();
        v.first_tab = 0;
        v.frame = None;
        v.address.set_value("");
        v.field.set_value("");
        v.url.set_value("");
        v.dialog = None;
        v.upload = None;
        v.wrap_width = 0;
        v.lines = Arc::default();
        v.scroll = 0;
        v.selection = None;
        v.editing = None;
        v.zoom = 100;
    }

    pub(super) fn remember_tabs(&mut self, page: &mut BrowserPageState) {
        let effect = update_library(&mut page.app, &mut page.view.data, web::Event::RememberTabs);
        if effect == Some(web::Effect::Save) {
            self.pending_save = Some(page.view.data.clone());
        }
    }

    pub(super) fn stop(&mut self) {
        if let Some(operation) = self.management.take() {
            operation.worker.cancel.cancel();
            let _ = operation.worker.task.join();
        }
        for (_, worker) in self.deliveries.drain() {
            worker.cancel.cancel();
            let _ = worker.task.join();
        }
        if let Some(browser) = self.browser.take() {
            browser.shutdown();
        }
        if let Some(save) = self.save.take() {
            let _ = save.task.join();
        }
        if let (Some(profile), Some(data)) = (self.profile.take(), self.pending_save.take()) {
            let _ = profile.storage.save_browser_data(&profile.user, &data);
        }
    }
}

impl Drop for BrowserHost {
    fn drop(&mut self) {
        self.stop();
    }
}

fn display_address(url: &str) -> &str {
    if url == "about:blank" { "" } else { url }
}

fn update_page(page: &mut BrowserPageState, next: browser_runtime::Page, width: u16) {
    let v = &mut page.view;
    let old = &v.page;
    let switched = old.tab != next.tab;
    let replaced = switched || old.document != next.document;
    let moved = replaced || old.url != next.url;
    // Chromium can report its startup tab after the user has already submitted an address.
    let initial_blank = v.new_tab() && (old.tab == 0 || !switched) && next.url == "about:blank";
    if moved
        && !initial_blank
        && (v.focus != Control::Address || v.address.value() == display_address(&old.url))
    {
        v.address.set_value(display_address(&next.url));
    }
    if replaced {
        v.reading = false;
        v.frame = None;
        v.scroll = 0;
        v.selection = None;
        v.editing = None;
        if v.web() && matches!(v.focus, Control::Row(_) | Control::Shortcut(_)) {
            v.focus = Control::Canvas;
        }
        if v.web() && next.url == "about:blank" && !initial_blank {
            v.focus = Control::Address;
        }
        if let Some(index) = v.tabs.iter().position(|tab| tab.id == next.tab) {
            let capacity = ui::browser::tab_capacity(width.saturating_add(1));
            v.first_tab = v
                .first_tab
                .clamp((index + 1).saturating_sub(capacity), index);
        }
    }
    if !next.loading && (moved || old.loading || (old.title.is_empty() && !next.title.is_empty())) {
        let visit = web::Event::Visit {
            tab: next.tab,
            document: next.document,
            url: next.url.clone(),
            title: next.title.clone(),
        };
        if update_library(&mut page.app, &mut v.data, visit) == Some(web::Effect::Save) {
            page.dirty = true;
        }
    }
    if old.focused != next.focused && v.editing == old.focused {
        v.editing = None;
    }
    if !replaced && old.items == next.items && old.images == next.images {
        v.page = Arc::new(next);
        return;
    }
    let focused = match v.focus {
        Control::Row(row) if v.web() => v.lines.get(row).map(|line| old.items[line.index].id),
        _ => None,
    };
    let anchor = (!replaced && v.scroll > 0)
        .then(|| {
            let index = v.lines.get(v.scroll)?.index;
            let start = v.lines.partition_point(|line| line.index < index);
            Some((old.items[index].id, v.scroll - start))
        })
        .flatten();
    v.wrap_width = 0;
    v.selection = None;
    v.editing = v
        .editing
        .filter(|id| next.items.iter().any(|item| item.id == *id));
    v.page = Arc::new(next);
    // Even a hidden page may be consulted when a file dialog restores focus.
    if v.graphics() {
        v.lines = Arc::default();
    } else {
        v.reflow(width);
        if let Some((id, offset)) = anchor
            && let Some(start) = v
                .lines
                .iter()
                .position(|line| v.page.items[line.index].id == id)
        {
            v.scroll = (start + offset).min(v.lines.len().saturating_sub(1));
        }
        if let Some(id) = focused {
            v.focus = v
                .lines
                .iter()
                .position(|line| v.page.items[line.index].id == id)
                .map_or(Control::Canvas, Control::Row);
        }
    }
}
