use crate::session::{
    page_state::{BrowserFileRequest, BrowserPageState},
    *,
};
use browser_host::{application, update_library};
use browser_runtime::{Command, Kind};
use tundra_sdk::{App, files::PickMode, web};
use ui::browser::{BrowserView, Control, Panel, input, layout};
use ui::components::TextInput;

mod actions;
mod keyboard;
mod pointer;

enum FileAction {
    Settings,
    SystemBrowser(String),
    Pick(PickMode),
    Show(PathBuf, bool),
}

impl ShellSession {
    pub(in crate::session) fn publish_browser_notices(&mut self) {
        for (text, error) in std::mem::take(&mut self.pages.browser.feedback.pending) {
            if error {
                self.notify_page_error(text);
            } else if text.is_empty() {
                self.notify_status(if self.pages.browser.view.page_only {
                    i18n::msg!("app-browser-page")
                } else {
                    i18n::msg!(window_launch::WindowApplication::Browser.name_key())
                });
            } else {
                self.notify_status(text);
            }
        }
    }

    pub(in crate::session) fn handle_browser_input(&mut self, event: InputEvent) {
        self.handle_browser_input_at(event, Instant::now(), platform::native_platform().as_ref());
    }

    pub(in crate::session) fn handle_browser_input_at(
        &mut self,
        event: InputEvent,
        at: Instant,
        platform: &dyn Platform,
    ) {
        if matches!(event, InputEvent::FocusLost | InputEvent::Resize { .. }) {
            self.pages.browser.cancel_press();
            return;
        }
        let (width, height) = self.terminal_size;
        let ui::ShellLayout::Full { main, .. } =
            self.shell_layout_for(Rect::new(0, 0, width, height))
        else {
            return;
        };
        let double_press = if let InputEvent::Mouse(mouse) = &event
            && mouse.kind == ui::MouseEventKind::Down(PointerButton::Left)
            && self.pages.browser.view.frame.is_some()
        {
            self.register_click(
                Some(ShellComponent::Browser),
                mouse.coordinates(),
                PointerButton::Left,
                at,
            ) == ClickKind::Double
        } else {
            false
        };
        let clipboard = self.text_clipboard();
        let Some(entry) = self.page_application() else {
            return;
        };
        let page = &mut *self.pages.browser;
        let action = match event {
            InputEvent::Key(key) if key.phase.is_press_like() => {
                page.key(main, key, entry, &clipboard)
            }
            InputEvent::Mouse(mouse) => page.mouse(main, mouse, double_press, &clipboard),
            InputEvent::Paste(text) => {
                page.paste(main, text);
                None
            }
            _ => None,
        };
        match action {
            Some(FileAction::SystemBrowser(url)) => {
                let allowed = PermissionService::new(self.debug_policy)
                    .authorize(
                        self.auth_session(),
                        PermissionAction::OpenExternal,
                        Some(&url),
                    )
                    .allowed;
                if !allowed || platform.open_uri(&url).is_err() {
                    let page = &mut *self.pages.browser;
                    page.feedback
                        .notice(page.view.label(web::Label::ExternalFailed), true);
                }
            }
            Some(FileAction::Settings) => {
                if !self.route_window_launch(WindowLaunch::BrowserSettings) {
                    self.open_browser_settings();
                }
            }
            Some(FileAction::Pick(mode)) if page.picker.is_none() => {
                if let Some(request) = page.file_request()
                    && let Some(picker) = self.open_file_picker(platform, mode, None)
                {
                    self.pages.browser.picker = Some((picker, request));
                    return;
                } else {
                    self.pages
                        .browser
                        .feedback
                        .notice(i18n::tr!("web-picker-failed"), true);
                }
            }
            Some(FileAction::Show(path, open)) => {
                if let Some(parent) = path.parent()
                    && path.is_file()
                {
                    self.route_window_launch(WindowLaunch::ExplorerPath {
                        path: parent.as_os_str().to_owned(),
                        select: Some(path.into_os_string()),
                        diagnostics: false,
                        open,
                    });
                } else {
                    self.pages
                        .browser
                        .feedback
                        .notice(i18n::tr!("web-file-missing"), true);
                }
            }
            _ => {}
        }
        self.publish_browser_notices();
    }

    pub(in crate::session) fn finish_browser_picker(
        &mut self,
        picker: PageInstanceId,
        mut paths: Vec<PathBuf>,
    ) {
        let page = &mut *self.pages.browser;
        let Some((_, request)) = page.picker.take_if(|(id, _)| *id == picker) else {
            return;
        };
        if page.file_request() != Some(request) {
            return;
        }
        let panel = page.view.panel;
        let permission = match panel {
            Panel::Save(_) => PermissionAction::WriteFile,
            Panel::Upload => PermissionAction::ReadFile,
            _ => return,
        };
        let denied = paths.iter().any(|path| {
            !path.is_absolute()
                || !PermissionService::new(self.debug_policy)
                    .authorize(
                        self.auth_session(),
                        permission,
                        Some(&path.to_string_lossy()),
                    )
                    .allowed
        });
        if denied {
            paths.clear();
        }
        let page = &mut *self.pages.browser;
        page.answer_picker(panel, paths);
        if denied {
            page.feedback
                .notice(i18n::tr!("picker-invalid-files"), true);
        }
        self.publish_browser_notices();
    }
}

impl BrowserPageState {
    pub(in crate::session) fn stale_picker(&self) -> Option<PageInstanceId> {
        let (id, request) = self.picker.as_ref()?;
        (self.file_request().as_ref() != Some(request)).then_some(*id)
    }

    fn file_request(&self) -> Option<BrowserFileRequest> {
        match self.view.panel {
            Panel::Upload => Some(BrowserFileRequest::Upload(self.view.upload.as_ref()?.id)),
            Panel::Save(index) => Some(BrowserFileRequest::Download(
                self.view.transfers.get(index)?.info.id.clone(),
            )),
            _ => None,
        }
    }

    pub(in crate::session) fn cancel_press(&mut self) {
        self.view.hover = None;
        if self.view.pressed.take() == Some(Control::Canvas) {
            self.commands.push_back(Command::CancelPointer);
        }
    }

    fn answer_picker(&mut self, panel: Panel, paths: Vec<PathBuf>) {
        let v = &mut self.view;
        match panel {
            Panel::Upload => {
                if let Some(upload) = v.upload.take() {
                    let event = web::Event::Upload {
                        id: upload.id,
                        multiple: upload.multiple,
                        files: paths,
                    };
                    if let Some(web::Effect::Upload { id, files }) =
                        application(&mut self.app).update(event).pop()
                    {
                        self.commands
                            .push_back(Command::Upload { id, paths: files });
                    }
                }
                v.panel_to(Panel::Web, v.resume_focus());
            }
            Panel::Save(i) => {
                if let Some(t) = v.transfers.get_mut(i).filter(|t| t.can_choose_path()) {
                    let event = web::Event::Download {
                        id: t.info.id.clone(),
                        files: paths,
                    };
                    let Some(web::Effect::Download { id, destination }) =
                        application(&mut self.app).update(event).pop()
                    else {
                        return;
                    };
                    if let Some(target) = destination {
                        t.target = Some(target);
                        self.commands.push_back(Command::AcceptDownload(id));
                        v.panel_to(Panel::Downloads, Control::Row(0));
                        v.selected = v.transfers.len() - 1 - i;
                        v.focus = Control::Row(v.selected);
                    } else {
                        self.commands.push_back(Command::CancelDownload(id));
                        v.panel_to(Panel::Web, v.resume_focus());
                    }
                }
            }
            _ => {}
        }
    }
}

fn native_input(v: &mut BrowserView, c: Control) -> Option<&mut TextInput> {
    match c {
        Control::Address => Some(&mut v.address),
        Control::Field => Some(&mut v.field),
        Control::Url => Some(&mut v.url),
        _ => None,
    }
}

fn scroll_to(v: &mut BrowserView, index: usize, height: u16) {
    let offset = v.offset().clamp(
        (index + 1).saturating_sub(v.visible_rows(height).max(1)),
        index,
    );
    v.set_offset(offset, height);
}

fn field(kind: &Kind) -> bool {
    matches!(kind, Kind::Input | Kind::Textarea | Kind::Password)
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/browser.rs"]
mod tests;
