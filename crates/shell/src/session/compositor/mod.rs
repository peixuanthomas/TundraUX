//! The only normal Shell frame assembler. Pages paint content, never shell chrome.
use super::spring_progress::SpringProgress;
use super::*;
use ratatui::Frame;
use std::borrow::Cow;

mod screen_keyboard;
mod setup_icons;

fn button_hover_context(
    context: &ui::RenderContext,
    point: Option<CellPosition>,
) -> Cow<'_, ui::RenderContext> {
    if point.is_none() {
        return Cow::Borrowed(context);
    }
    let mut context = context.clone();
    if let Some(buttons) = &mut context.buttons {
        buttons.set_surface_hover_position(point);
    }
    Cow::Owned(context)
}

pub(super) enum ScreenViewModel {
    Home(Box<ui::HomeViewModel>),
    Setup(Box<ui::SetupViewModel>),
    Explorer(Box<ui::ExplorerViewModel>),
    Launcher(Box<ui::LauncherViewModel>),
    CommandLine(Box<ui::CommandLineViewModel>),
    Editor(Box<ui::EditorViewModel>),
    Script(Box<ui::ScriptViewModel>),
    Settings(Box<ui::SettingsViewModel>),
    Logs(Box<ui::LogsViewModel>),
    Management(Box<ui::ManagementViewModel>),
    Diagnostics(Box<ui::DiagnosticsViewModel>),
    SystemStatus(Box<ui::SystemStatusViewModel>),
    Music(Box<ui::music::MusicView>),
    Browser(Box<ui::browser::BrowserView>),
    Clock(Box<ui::ClockViewModel>),
}
impl ScreenViewModel {
    fn from_session(
        state: &ShellSession,
        command_line: &CommandLineHost,
        now: Instant,
        aspect: ui::TerminalCellAspectRatio,
    ) -> Self {
        match state.content_screen() {
            ShellScreen::Home | ShellScreen::ExitConfirm => {
                Self::Home(Box::new(state.to_home_view_model()))
            }
            ShellScreen::FirstRunSetup => Self::Setup(Box::new(state.to_setup_view_model())),
            ShellScreen::Explorer => {
                Self::Explorer(Box::new(state.to_explorer_layout_view_model()))
            }
            ShellScreen::Launcher => Self::Launcher(Box::new(state.to_launcher_view_model())),
            ShellScreen::CommandLine => Self::CommandLine(Box::new(command_line.view_model())),
            ShellScreen::Editor if state.pages.editor.script.enabled => {
                Self::Script(Box::new(state.to_script_view_model()))
            }
            ShellScreen::Editor => Self::Editor(Box::new(state.to_editor_view_model())),
            ShellScreen::Settings => Self::Settings(Box::new(
                state
                    .to_settings_view_model()
                    .expect("Settings requires an authenticated session"),
            )),
            ShellScreen::Logs => Self::Logs(Box::new(state.to_logs_display_model())),
            ShellScreen::Management => Self::Management(Box::new(state.to_management_view_model())),
            ShellScreen::Diagnostics => {
                Self::Diagnostics(Box::new(state.to_diagnostics_view_model()))
            }
            ShellScreen::SystemStatus => Self::SystemStatus(Box::new(
                state
                    .to_system_status_view_model()
                    .expect("System Status requires an authenticated session"),
            )),
            ShellScreen::Music => Self::Music(Box::new(state.pages.music.view.clone())),
            ShellScreen::Browser => Self::Browser(Box::new(state.pages.browser.view.clone())),
            ShellScreen::Clock => Self::Clock(Box::new(
                state
                    .to_clock_view_model_at(&state.app.snapshot().clock, now)
                    .with_terminal_cell_aspect_ratio(aspect),
            )),
        }
    }
    fn content(&self) -> ui::ScreenContent<'_> {
        match self {
            Self::Home(model) => ui::ScreenContent::Home(model),
            Self::Setup(model) => ui::ScreenContent::Setup(model),
            Self::Explorer(model) => ui::ScreenContent::Explorer(model),
            Self::Launcher(model) => ui::ScreenContent::Launcher(model),
            Self::CommandLine(model) => ui::ScreenContent::CommandLine(model),
            Self::Editor(model) => ui::ScreenContent::Editor(model),
            Self::Script(model) => ui::ScreenContent::Script(model),
            Self::Settings(model) => ui::ScreenContent::Settings(model),
            Self::Logs(model) => ui::ScreenContent::Logs(model),
            Self::Management(model) => ui::ScreenContent::Management(model),
            Self::Diagnostics(model) => ui::ScreenContent::Diagnostics(model),
            Self::SystemStatus(model) => ui::ScreenContent::SystemStatus(model),
            Self::Music(model) => ui::ScreenContent::Music(model),
            Self::Browser(model) => ui::ScreenContent::Browser(model),
            Self::Clock(model) => ui::ScreenContent::Clock(model),
        }
    }
}

pub(super) struct PreparedFrame {
    page: ScreenViewModel,
    chrome: ui::ShellChromeViewModel,
    context: ui::RenderContext,
    notification: Option<ui::NotificationViewModel>,
    help: Option<ui::PageHelpViewModel>,
    time_sync: Option<ui::TimeSyncDialogViewModel>,
    progress_running: bool,
}

impl PreparedFrame {
    pub(super) fn rainbow_running(&self) -> bool {
        match &self.page {
            ScreenViewModel::Editor(model) => model.vim_mode.is_some(),
            ScreenViewModel::Script(model) => model.editor.vim_mode.is_some(),
            _ => false,
        }
    }
}

#[derive(Default)]
pub(crate) struct ScreenCompositor {
    motion: ShellMotionEffects,
    progress: SpringProgress,
    toast: Option<ui::components::Toast>,
    toast_area: Option<Rect>,
    toast_pressed_buttons: HashSet<PointerButton>,
    appearance: Option<(ui::ThemeTokens, u64)>,
    keyboard_open: bool,
    terminal_image_picker: Option<ui::EditorImagePicker>,
    setup_icons: setup_icons::SetupIcons,
    terminal_images: std::collections::HashMap<(PageInstanceId, u8), ui::TerminalImageCache>,
    workspace_images:
        std::collections::HashMap<workspace_protocol::SessionId, workspace::PaneImages>,
    terminal_image_cleanup: Vec<u8>,
    pub(super) capture_enabled: bool,
    pub(super) capture_workspace_images: bool,
    pub(super) snapshot: Option<shell_control::Snapshot>,
    pub(super) workspace_masks: Vec<Rect>,
    sensitive_frame: bool,
    next_redraw_in: Option<Duration>,
}

impl ScreenCompositor {
    pub(super) fn workspace_image_ready(&self) -> bool {
        self.workspace_images
            .values()
            .any(workspace::PaneImages::ready)
    }

    pub(super) fn toast_visible(&self) -> bool {
        self.toast_area.is_some()
    }

    pub(super) fn set_terminal_image_picker(&mut self, picker: Option<ui::EditorImagePicker>) {
        self.setup_icons.clear(&mut self.terminal_image_cleanup);
        for cache in self.terminal_images.values_mut() {
            cache.clear();
            self.terminal_image_cleanup.extend(cache.take_cleanup());
        }
        self.terminal_images.clear();
        self.clear_workspace_images();
        self.terminal_image_picker = picker;
    }

    pub(super) fn drain_kitty_uploads(&mut self) -> impl Iterator<Item = String> {
        self.workspace_images
            .values_mut()
            .flat_map(|pane| pane.kitty_uploads.drain(..))
    }

    pub(super) fn take_terminal_image_cleanup(&mut self) -> Vec<u8> {
        for cache in self.terminal_images.values_mut() {
            self.terminal_image_cleanup.extend(cache.take_cleanup());
        }
        for images in self.workspace_images.values_mut() {
            self.terminal_image_cleanup
                .extend(images.cache.take_cleanup());
        }
        std::mem::take(&mut self.terminal_image_cleanup)
    }

    fn clear_workspace_images(&mut self) {
        for (_, mut images) in self.workspace_images.drain() {
            images.cache.clear();
            self.terminal_image_cleanup
                .extend(images.cache.take_cleanup());
        }
    }

    pub(super) fn take_workspace_images(&mut self) -> Vec<workspace_protocol::Image> {
        self.terminal_images
            .values_mut()
            .flat_map(ui::TerminalImageCache::take_workspace_images)
            .collect()
    }

    pub(super) fn take_image_scroll(
        &mut self,
        content: Rect,
    ) -> Option<workspace_protocol::ImageScroll> {
        let mut scroll = self
            .terminal_images
            .values_mut()
            .find_map(ui::TerminalImageCache::take_image_scroll)?;
        scroll.top = scroll.top.checked_sub(content.y)?;
        (scroll.top.checked_add(scroll.height)? <= content.height).then_some(scroll)
    }

    pub(super) fn render_screen_saver(
        &mut self,
        frame: &mut Frame<'_>,
        display: &mut weathr::EmbeddedDisplay,
    ) -> io::Result<()> {
        self.toast_area = None;
        self.setup_icons.clear(&mut self.terminal_image_cleanup);
        self.clear_workspace_images();
        let bounds = frame.area();
        let buffer = display.render((bounds.width, bounds.height))?;
        frame.buffer_mut().merge(buffer);
        self.setup_icons.repaint(frame);
        self.snapshot = self.capture_enabled.then(|| {
            let capture = ui::automation::FrameCapture::begin(bounds, "screen_saver");
            let mut snapshot = capture.finish(frame.buffer_mut());
            let mut resume = shell_control::Node::new(
                "screen_saver/resume",
                "button",
                i18n::tr!("weathr-resume-prompt"),
                shell_control::Rect {
                    x: bounds.x,
                    y: bounds.y,
                    width: bounds.width,
                    height: bounds.height,
                },
            );
            resume.actions = vec!["click".into(), "key".into()];
            resume.parent = Some("screen".into());
            snapshot.nodes.push(resume);
            snapshot
        });
        Ok(())
    }

    pub(super) fn prepare(
        &mut self,
        state: &ShellSession,
        command_line: &CommandLineHost,
        now: Instant,
        aspect: ui::TerminalCellAspectRatio,
        context: ui::RenderContext,
        icons: Option<&mut LauncherIconRuntime>,
    ) -> PreparedFrame {
        let mut page = ScreenViewModel::from_session(state, command_line, now, aspect);
        let context = page.content().render_context(&context);
        self.synchronize_appearance(state, &context);
        let chrome = state.to_shell_chrome_view_model();
        if !state.window_owner.is_app() {
            self.synchronize_toast(&chrome, state.interaction_motion_frame(context.motion));
        }
        let progress_running = match &mut page {
            ScreenViewModel::Settings(model) => {
                self.progress.update(Some(model), None, context.motion)
            }
            ScreenViewModel::SystemStatus(model) => {
                self.progress.update(None, Some(model), context.motion)
            }
            _ => self.progress.update(None, None, context.motion),
        };
        let layout = state.shell_frame_layout(
            Rect::new(0, 0, state.terminal_size().0, state.terminal_size().1),
            chrome.status.time_button_label.as_deref(),
            &context,
        );
        let layout = state.input_keyboard_content_layout(layout);
        if let ScreenViewModel::Setup(model) = &page
            && model.native_icon_previews_enabled()
            && state.interactive_overlays().is_empty()
            && !state.input_keyboard_open()
            && state.input_keyboard_layout().keyboard.is_empty()
            && let Some(picker) = self.terminal_image_picker.as_ref()
        {
            self.setup_icons
                .prepare(layout.main, model, picker, &mut self.terminal_image_cleanup);
        } else {
            self.setup_icons.clear(&mut self.terminal_image_cleanup);
        }
        if state.graphical_icons_enabled()
            && !layout.is_compact()
            && let Some(icons) = icons
        {
            match &page {
                ScreenViewModel::Home(model) => icons.sync_home(model, layout.main),
                ScreenViewModel::Launcher(model) => icons.sync(model, layout.main),
                _ => {}
            }
        }
        let notification = state.to_notification_view_model();
        let time_sync = (state.content_screen() != ShellScreen::CommandLine)
            .then(|| state.to_time_sync_dialog_view_model())
            .flatten();
        PreparedFrame {
            page,
            chrome,
            context,
            notification,
            help: state.help_open.then(|| state.to_page_help_view_model()),
            time_sync,
            progress_running,
        }
    }

    pub(super) fn render_size_notice(
        &mut self,
        frame: &mut Frame<'_>,
        error: crate::startup::terminal_size::ShellTerminalSizeError,
        theme: &ui::TundraTheme,
    ) {
        self.toast_area = None;
        self.setup_icons.clear(&mut self.terminal_image_cleanup);
        self.clear_workspace_images();
        for cache in self.terminal_images.values_mut() {
            cache.clear();
            self.terminal_image_cleanup.extend(cache.take_cleanup());
        }
        let capture = self
            .capture_enabled
            .then(|| ui::automation::FrameCapture::begin(frame.area(), "terminal_size"));
        super::runtime::render_terminal_size_notice(frame, error, theme);
        self.setup_icons.repaint(frame);
        self.snapshot = capture.map(|capture| capture.finish(frame.buffer_mut()));
    }

    /// Returns animation demand; the runtime retains ownership of scheduling and I/O.
    pub(super) fn render(
        &mut self,
        frame: &mut Frame<'_>,
        state: &mut ShellSession,
        prepared: &PreparedFrame,
        icons: Option<&LauncherIconRuntime>,
        workspace: Option<&mut super::workspace::Workspace>,
    ) -> bool {
        let mut workspace = workspace.filter(|_| state.shell_chrome_visible());
        let live = state.live_page_ids();
        self.terminal_images.retain(|(id, _), cache| {
            if live.contains(id) {
                true
            } else {
                cache.clear();
                self.terminal_image_cleanup.extend(cache.take_cleanup());
                false
            }
        });
        let bounds = frame.area();
        let overlays = state.interactive_overlays();
        let top_overlay = overlays.last();
        let modal = top_overlay.is_some_and(|overlay| {
            overlay.category == super::overlays::ShellOverlayCategory::ShellModal
        });
        let guide = top_overlay.and_then(|overlay| overlay.component())
            == Some(ShellComponent::FirstRunGuide);
        let page_overlay = top_overlay.is_some_and(|overlay| {
            overlay.category != super::overlays::ShellOverlayCategory::ShellModal
        });
        let page_dialogs = overlays
            .iter()
            .filter(|overlay| overlay.category == super::overlays::ShellOverlayCategory::PageDialog)
            .count();
        let resized = state.terminal_size != (bounds.width, bounds.height);
        if resized {
            state.details_motion = None;
            state.screen_keyboard.pressed = None;
            state.screen_keyboard.physical.clear();
        }
        state.terminal_size = (bounds.width, bounds.height);
        state.sync_input_keyboard();
        let previous_keyboard = state.input_keyboard_layout().keyboard;
        let keyboard_animating = state.advance_input_keyboard(prepared.context.motion);
        let details_animating = state.advance_management_details(prepared.context.motion);
        let script_animating = state.advance_script_details(prepared.context.motion);
        if self.keyboard_open != state.input_keyboard_open() {
            self.keyboard_open = state.input_keyboard_open();
            self.motion.cancel_for_bounds_change();
        }
        let keyboard = state.input_keyboard_layout().keyboard;
        let keyboard_moved = previous_keyboard != keyboard;
        if keyboard_moved {
            self.motion.cancel_for_bounds_change();
        }
        let mut frame_context = prepared.context.clone();
        frame_context.motion = state.interaction_motion_frame(frame_context.motion);
        let mut chrome = prepared.chrome.clone();
        let launcher_visible = state.content_screen() == ShellScreen::Launcher;
        let mut displayed_report = state
            .app
            .notification_center()
            .active_report_id()
            .and_then(|id| state.notification_history.find_report(None, id))
            .map(|(id, _)| id);
        if !launcher_visible
            && let Some((window, frame)) = workspace
                .as_ref()
                .and_then(|windows| windows.focused_status())
        {
            chrome.status.status.clone_from(&frame.status);
            if chrome.status.error.is_none()
                && chrome.status.toast.is_none()
                && let Some((id, report)) = frame
                    .status_report
                    .and_then(|id| state.notification_history.find_report(Some(window), id))
            {
                chrome.status.error = Some(state.language.render_text(&report.message));
                chrome.status.alert_tone = report.tone;
                displayed_report = Some(id);
            }
        }
        chrome.terminal_size = (bounds.width, bounds.height);
        let layout = state.shell_frame_layout(
            bounds,
            chrome.status.time_button_label.as_deref(),
            &frame_context,
        );
        let workspace_keyboard = !launcher_visible
            && workspace
                .as_ref()
                .is_some_and(|windows| windows.keyboard_available() && !windows.has_overlay())
            && overlays.is_empty();
        let mut layout = state
            .input_keyboard_content_layout(layout)
            .with_keyboard_launcher(workspace_keyboard)
            .with_workspace_taskbar(
                !launcher_visible && workspace.as_ref().is_some_and(|windows| windows.active()),
            );
        if let Some(windows) = workspace.as_deref_mut() {
            windows.launcher_visible = launcher_visible;
            windows.relayout(
                bounds,
                layout.main,
                launcher_visible || !overlays.is_empty(),
            );
        }
        let workspace_content = !launcher_visible
            && workspace
                .as_ref()
                .is_some_and(|windows| windows.hides_home());
        let workspace_overlay = !launcher_visible
            && workspace
                .as_ref()
                .is_some_and(|windows| windows.has_overlay());
        if state.app.storage_config().top_bar.show_esc
            && let Some(windows) = workspace.as_ref()
        {
            if !launcher_visible && overlays.is_empty() {
                let back = windows.back_action();
                if workspace_content || back.is_some() {
                    layout = layout.with_back_button(true, back);
                }
            } else if launcher_visible
                && windows.hides_home()
                && layout.back_action == Some(workspace_protocol::BackAction::Home)
            {
                layout = layout
                    .with_back_button(true, Some(workspace_protocol::BackAction::PreviousPage));
            }
        }
        let setup = (!layout.has_chrome() && (resized || keyboard_moved)).then(|| {
            state.ensure_setup_focus_visible_in(layout.main);
            state.to_setup_view_model()
        });
        let mut capture = self.capture_enabled.then(|| {
            let page = workspace
                .as_ref()
                .filter(|_| !launcher_visible)
                .and_then(|windows| windows.focused_page())
                .map_or_else(|| format!("{:?}", state.content_screen()), str::to_owned);
            ui::automation::FrameCapture::begin(bounds, page)
        });
        if let Some(capture) = &mut capture
            && !workspace_content
        {
            capture.set_group(
                "page",
                "page",
                bounds,
                modal || page_overlay || workspace_overlay,
            );
        }
        let toast_area = self
            .toast
            .as_ref()
            .filter(|toast| {
                overlays.is_empty() && !workspace_overlay && toast.is_visible(frame_context.motion)
            })
            .filter(|_| prepared.notification.is_none() && chrome.status.error.is_none())
            .filter(|_| matches!(layout.shell, ui::ShellLayout::Full { bottom, .. } if !bottom.is_empty()))
            .map(|toast| toast.layout(layout.main))
            .filter(|area| !area.is_empty());
        self.toast_area = toast_area;
        if let Some(windows) = workspace.as_deref_mut() {
            windows.remember_chrome(layout, toast_area);
        }
        let workspace_chrome_point = workspace
            .as_ref()
            .filter(|_| !launcher_visible && overlays.is_empty())
            .and_then(|windows| windows.hovered_chrome_position());
        let hover_position = state
            .interaction
            .hover_position()
            .filter(|point| bounds.contains((*point).into()))
            .filter(|point| toast_area.is_none_or(|area| !area.contains((*point).into())));
        state.refresh_hit_map_with_frame_layout(frame_context.transitions, layout);
        // The rendering pass already has button geometry. Keep the separate
        // hit test for pages with scrollable or overlapping custom controls.
        let direct_hover = modal
            || matches!(
                state.content_screen(),
                ShellScreen::Home | ShellScreen::Explorer | ShellScreen::Launcher
            )
            || (page_overlay
                && matches!(
                    state.content_screen(),
                    ShellScreen::Settings | ShellScreen::Management | ShellScreen::Clock
                ));
        let hovered = hover_position
            .filter(|_| !direct_hover)
            .and_then(|point| state.button_at(point));
        let button_point = hover_position.filter(|_| direct_hover);
        let keyboard_point = button_point.filter(|point| {
            keyboard.contains((*point).into())
                || state
                    .keyboard_launcher_area()
                    .or(layout.keyboard_launcher.filter(|_| workspace_keyboard))
                    .is_some_and(|area| area.contains((*point).into()))
        });
        let button_point = button_point.filter(|_| keyboard_point.is_none());
        let chrome_point = button_point.filter(|point| {
            !workspace_overlay
                && workspace
                    .as_ref()
                    .is_none_or(|windows| launcher_visible || !windows.owns_chrome_target(*point))
                && if guide {
                    state.hit_map.layer_at(*point) == Some(ShellHitLayer::ShellChrome)
                } else if modal {
                    matches!(
                        state.hit_map.target_at(*point),
                        Some(ShellComponent::BackButton | ShellComponent::TopBar)
                    )
                } else {
                    !layout.main.contains((*point).into())
                }
        });
        let content_point = button_point.filter(|point| {
            chrome_point.is_none() && !workspace_overlay && layout.main.contains((*point).into())
        });
        let pressed = if let Some((region, _)) = &state.screen_keyboard.pressed {
            Some(region.clone())
        } else if state.auto_admin_visible() {
            state.auto_admin_pressed_button()
        } else {
            state
                .interaction
                .button_capture
                .as_ref()
                .map(|capture| capture.region.clone())
        };
        let mut buttons = ui::components::ButtonFrame::new(
            hovered,
            pressed,
            &frame_context.compatibility_theme(),
        );
        buttons.keyboard_focus_visible = state.interaction.keyboard_focus_visible();
        if overlays.is_empty() && !workspace_overlay {
            buttons.hover_position = hover_position;
        }
        frame_context.buttons = Some(buttons.clone());
        let context = &frame_context;
        let content_context =
            button_hover_context(context, content_point.filter(|_| overlays.is_empty()));
        self.motion
            .update_layout(state, &layout, context.theme, context.motion.reduced_motion);
        ui::components::Surface::new().render_frame(frame, bounds, context);
        // A steady panel already has the rows and controls prepared for this frame.
        let panel_resized =
            prepared.chrome.terminal_size != (bounds.width, bounds.height) || keyboard_moved;
        let management = match &prepared.page {
            ScreenViewModel::Management(model)
                if panel_resized
                    || model.details_expansion
                        != state
                            .details_motion
                            .as_ref()
                            .map(|(_, motion)| motion.value()) =>
            {
                Some(state.to_management_view_model())
            }
            _ => None,
        };
        let script = match &prepared.page {
            ScreenViewModel::Script(model)
                if panel_resized
                    || model.detail_expansion
                        != Some(state.pages.editor.script.detail_motion.value())
                    || model.detail != state.pages.editor.script.visible_detail() =>
            {
                Some(state.to_script_view_model())
            }
            _ => None,
        };
        let content = script
            .as_ref()
            .map(ui::ScreenContent::Script)
            .or_else(|| management.as_ref().map(ui::ScreenContent::Management))
            .or_else(|| setup.as_ref().map(ui::ScreenContent::Setup))
            .unwrap_or_else(|| prepared.page.content());
        let visible_content =
            !workspace_content && (!layout.is_compact() || content.renders_in_compact());
        let icons = icons.filter(|_| state.graphical_icons_enabled());
        let native_images_allowed = overlays.is_empty()
            && !keyboard_animating
            && !details_animating
            && !script_animating
            && layout.main.intersection(keyboard).is_empty()
            && toast_area.is_none();
        if self.capture_workspace_images && native_images_allowed && visible_content {
            let page = state.content_page_id();
            let pane = Rect::new(0, 1, bounds.width, bounds.height.saturating_sub(2));
            for slot in 0..=2 {
                self.terminal_images
                    .entry((page, slot))
                    .or_default()
                    .capture_workspace(pane);
            }
        }
        if let Some(windows) = workspace.as_deref_mut()
            && workspace_content
        {
            let picker = (native_images_allowed && !workspace_overlay)
                .then_some(self.terminal_image_picker.as_ref())
                .flatten();
            windows.render_panes(
                frame,
                layout,
                context,
                capture.as_ref(),
                !overlays.is_empty(),
                picker,
                &mut self.workspace_images,
                &mut self.terminal_image_cleanup,
                native_images_allowed && !workspace_overlay && windows.text_sizing(),
            );
        } else if visible_content {
            let context = &content_context;
            self.clear_workspace_images();
            // Raster cells compose safely while modal surfaces or layouts move.
            let picker = (overlays.is_empty() && !keyboard_animating && toast_area.is_none())
                .then_some(self.terminal_image_picker.as_ref())
                .flatten();
            let page = state.content_page_id();
            match content {
                ui::ScreenContent::Explorer(model) => {
                    let explorer_layout = ui::explorer_layout(layout.main, model);
                    let model = state.explorer_view_with_visible_entries(model, &explorer_layout);
                    ui::render_explorer_content_with_layout(
                        frame,
                        &explorer_layout,
                        &model,
                        context,
                    );
                }
                ui::ScreenContent::Browser(model) => ui::browser::render_browser_images(
                    frame,
                    layout.main,
                    model,
                    context,
                    self.terminal_images.entry((page, 0)).or_default(),
                    picker,
                ),
                ui::ScreenContent::CommandLine(model) => {
                    ui::render_command_line_content_with_images(
                        frame,
                        layout.main,
                        ui::command_line_terminal_area_in(&layout),
                        model,
                        context,
                        self.terminal_images.entry((page, 0)).or_default(),
                        picker,
                    )
                }
                ui::ScreenContent::Editor(model) => {
                    ui::render_editor_contextual_with_terminal_images(
                        frame,
                        layout.main,
                        model,
                        context,
                        self.terminal_images.entry((page, 1)).or_default(),
                        picker,
                    );
                }
                ui::ScreenContent::Script(model) => {
                    self.terminal_images.entry((page, 1)).or_default();
                    self.terminal_images.entry((page, 2)).or_default();
                    let [Some(editor), Some(output)] = self
                        .terminal_images
                        .get_disjoint_mut([&(page, 1), &(page, 2)])
                    else {
                        unreachable!()
                    };
                    ui::render_script_contextual_with_terminal_images(
                        frame,
                        layout.main,
                        model,
                        context,
                        editor,
                        output,
                        picker,
                    );
                }
                _ => content.render_content(
                    frame,
                    &layout,
                    context,
                    icons.map(|v| v as &dyn ui::HomeIconRenderer),
                    icons.map(|v| v as &dyn ui::LauncherIconRenderer),
                ),
            }
        } else {
            self.clear_workspace_images();
            ui::render_compact_home(frame, layout.main, &chrome, &context.compatibility_theme());
        }
        if visible_content {
            if page_dialogs > 0 {
                ui::dim_modal_backdrop(frame.buffer_mut(), layout.main, context);
            }
            content.render_overlay_underlay(frame, &layout, context);
            if page_dialogs > 1 {
                ui::dim_modal_backdrop(frame.buffer_mut(), layout.main, context);
            }
        }
        let capture_after_page_overlays =
            self.motion.needs_shell_modal_base() || self.motion.needs_page_overlay_base();
        if !capture_after_page_overlays {
            self.motion.capture_base(frame.buffer_mut(), state);
        }
        if let Some(capture) = &mut capture
            && overlays.iter().any(|overlay| {
                overlay.category != super::overlays::ShellOverlayCategory::ShellModal
            })
        {
            capture.set_group("page-overlay", "dialog", layout.main, modal);
        }
        if visible_content {
            let page_context =
                button_hover_context(context, content_point.filter(|_| page_overlay));
            content.render_overlay_top(frame, &layout, &page_context);
            if let Some((menu, area)) = state.home_context_menu(layout.main) {
                menu.render_frame(frame, area, &page_context.compatibility_theme());
            }
        }
        if layout.has_chrome()
            && let Some(capture) = &mut capture
        {
            capture.set_group(
                "chrome",
                "toolbar",
                bounds,
                workspace_overlay || (modal && !guide),
            );
        }
        let chrome_context = button_hover_context(context, workspace_chrome_point.or(chrome_point));
        ui::render_shell_chrome_with_status_focus(
            frame,
            &layout,
            &chrome,
            &chrome_context,
            state.pages.common.focused_component == ShellComponent::StatusBar,
        );
        if let Some(windows) = workspace.as_deref_mut() {
            windows.render_taskbar(
                frame,
                layout.workspace_taskbar,
                context,
                capture.as_ref(),
                !overlays.is_empty() || workspace_overlay,
            );
        }
        if workspace_keyboard && let Some(area) = layout.keyboard_launcher {
            if let Some(capture) = &mut capture {
                capture.set_group("keyboard", "keyboard", area, workspace_overlay || modal);
            }
            let keyboard_context =
                button_hover_context(context, workspace_chrome_point.or(keyboard_point));
            screen_keyboard::render_keyboard_launcher(frame, area, false, false, &keyboard_context);
        }
        let mut displayed_status = chrome.status.clone();
        if prepared.notification.is_none()
            && chrome.status.error.is_none()
            && let Some(toast) = self.toast.as_ref()
        {
            if toast.is_visible(context.motion) {
                displayed_status.toast = Some(toast.message.clone());
                displayed_report = None;
            }
        }
        state.displayed_status = Some(displayed_status.full_message());
        state.notification_history.displayed_report = displayed_report;
        let refreshed_header = state.notification_history.refresh_header;
        if refreshed_header {
            state.notification_history.header_override = state.displayed_status.clone();
            state.notification_history.header_report = displayed_report;
            state.notification_history.refresh_header = false;
        }
        if capture_after_page_overlays {
            self.motion.capture_base(frame.buffer_mut(), state);
        }
        if guide
            || prepared.notification.is_some()
            || prepared.help.is_some()
            || prepared.time_sync.is_some()
        {
            let backdrop = if guide {
                Rect {
                    height: bounds.bottom() - layout.main.y,
                    ..layout.main
                }
            } else {
                bounds
            };
            ui::dim_modal_backdrop(frame.buffer_mut(), backdrop, context);
            if let Some(capture) = &mut capture {
                capture.set_group(
                    "modal",
                    "dialog",
                    layout.modal_area(),
                    state.auto_admin_visible(),
                );
            }
        }
        let modal_point = button_point.filter(|_| modal && chrome_point.is_none());
        let auto_admin = state.auto_admin_view();
        let modal_context =
            button_hover_context(context, modal_point.filter(|_| auto_admin.is_none()));
        if guide {
            ui::render_first_run_guide(frame, &layout, &modal_context);
        } else if let Some(notification) = &prepared.notification {
            let refreshed = refreshed_header
                .then(|| state.to_notification_view_model())
                .flatten();
            let notification = refreshed.as_ref().unwrap_or(notification);
            ui::render_notification_overlay_with_context(
                frame,
                layout.modal_area(),
                notification,
                &modal_context,
            );
        } else if let Some(help) = &prepared.help {
            ui::render_page_help_overlay(
                frame,
                layout.modal_area(),
                help,
                state.help_scroll,
                &modal_context,
            );
        } else if let Some(dialog) = &prepared.time_sync {
            ui::render_time_sync_failure_dialog_with_context(
                frame,
                layout.modal_area(),
                dialog,
                &modal_context,
            );
        }
        if let Some(auto_admin) = auto_admin {
            ui::dim_modal_backdrop(frame.buffer_mut(), bounds, context);
            if let Some(capture) = &mut capture {
                capture.set_group(
                    "authorization",
                    "dialog",
                    state.auto_admin_available_area(),
                    false,
                );
            }
            let admin_context = button_hover_context(context, modal_point);
            ui::render_auto_admin_in(
                frame,
                bounds,
                state.auto_admin_available_area(),
                &auto_admin,
                &admin_context,
            );
            if !auto_admin.confirming && auto_admin.stop != ui::AutoAdminStopState::Warning {
                let terminal_area =
                    ui::auto_admin_layout_in(state.auto_admin_available_area(), &auto_admin)
                        .terminal;
                self.terminal_images
                    .entry((state.content_page_id(), 3))
                    .or_default()
                    .render(
                        frame,
                        terminal_area,
                        &auto_admin.terminal,
                        (!keyboard_animating)
                            .then_some(self.terminal_image_picker.as_ref())
                            .flatten(),
                    );
            } else if let Some(images) = self.terminal_images.get_mut(&(state.content_page_id(), 3))
            {
                images.clear();
            }
        } else if let Some(images) = self.terminal_images.get_mut(&(state.content_page_id(), 3)) {
            images.clear();
        }
        self.motion.capture_overlay(frame.buffer_mut(), state);
        let mut terminal_areas = Vec::new();
        match content {
            ui::ScreenContent::CommandLine(_) => {
                terminal_areas.extend(ui::command_line_terminal_area_in(&layout))
            }
            ui::ScreenContent::Editor(model) if model.vim_terminal.is_some() => {
                terminal_areas.push(ui::editor_vim_terminal_area(layout.main));
            }
            ui::ScreenContent::Script(model) => {
                let script = ui::script_layout(layout.main, model);
                if model.editor.vim_terminal.is_some() {
                    terminal_areas.push(script.editor.canvas);
                }
                if model.output.is_some() {
                    terminal_areas.push(script.output_area);
                }
            }
            ui::ScreenContent::Management(model) if model.terminal => {
                terminal_areas.push(ui::management_layout(layout.main, model).output_text);
            }
            _ => {}
        }
        if let Some(model) = state.auto_admin_view() {
            terminal_areas
                .push(ui::auto_admin_layout_in(state.auto_admin_available_area(), &model).terminal);
        }
        if !workspace_content || modal {
            self.motion.process_host(
                context.motion.scaled_delta(),
                frame.buffer_mut(),
                state,
                &terminal_areas,
            );
        }
        if let (Some(toast), Some(area)) = (&self.toast, toast_area) {
            if let Some(capture) = &mut capture {
                capture.set_group("toast", "status", area, false);
            }
            toast.render_frame(frame, area, context);
        }
        if let Some(capture) = &mut capture
            && let Some(launcher) = state.keyboard_launcher_area()
        {
            let keyboard = state.input_keyboard_layout().keyboard;
            let area = if keyboard.is_empty() {
                launcher
            } else {
                keyboard.union(launcher)
            };
            capture.set_group("keyboard", "keyboard", area, false);
        }
        let keyboard_context = button_hover_context(context, keyboard_point);
        self.render_input_keyboard(frame, state, &keyboard_context);
        if let Some(windows) = workspace.as_deref_mut()
            && !launcher_visible
        {
            windows.render_overlay(frame, context, capture.as_ref(), !overlays.is_empty());
        }
        let setup_icon_model = match content {
            ui::ScreenContent::Setup(model)
                if visible_content
                    && native_images_allowed
                    && !workspace_overlay
                    && !self.motion.is_running()
                    && model.native_icon_previews_enabled() =>
            {
                Some((model, layout.main))
            }
            _ => None,
        };
        self.setup_icons.render(
            frame,
            setup_icon_model,
            context.theme.surface,
            &mut self.terminal_image_cleanup,
        );
        state.button_regions = buttons.regions();
        self.next_redraw_in = [
            prepared
                .progress_running
                .then(|| self.progress.next_redraw_in(context.motion))
                .flatten(),
            keyboard_animating
                .then(|| state.screen_keyboard.motion.next_redraw_in(context.motion))
                .flatten(),
            state
                .details_motion
                .as_ref()
                .and_then(|(_, motion)| motion.next_redraw_in(context.motion)),
            script_animating.then_some(ui::ANIMATION_FRAME_INTERVAL),
            self.motion.next_redraw_in(context.motion),
            (overlays.is_empty() && visible_content && content.busy_visible(layout.main))
                .then(|| {
                    ui::BusyIndicator::redraw_interval(context.motion, context.capabilities.color)
                })
                .flatten(),
            self.toast
                .as_ref()
                .filter(|_| toast_area.is_some())
                .filter(|toast| toast.requests_redraw(context.motion))
                .map(|_| ui::ANIMATION_FRAME_INTERVAL),
        ]
        .into_iter()
        .flatten()
        .min();
        let animation_running = self.next_redraw_in.is_some() || prepared.rainbow_running();
        self.snapshot = capture.map(|capture| {
            let has_masks = capture.has_sensitive_regions();
            let app_window = state.window_owner.is_app();
            let mut snapshot = if app_window {
                self.workspace_masks = capture.take_masks();
                capture.finish_controls()
            } else {
                capture.finish(frame.buffer_mut())
            };
            snapshot.animation_running = animation_running
                || workspace
                    .as_ref()
                    .is_some_and(|windows| windows.animating());
            snapshot.background_tasks_running = state.tasks.has_running()
                || state.auto_admin_running()
                || workspace.as_ref().is_some_and(|windows| windows.busy());
            for node in snapshot.nodes.iter_mut().filter(|node| node.actionable) {
                let point = (
                    node.rect.x + node.rect.width / 2,
                    node.rect.y + node.rect.height / 2,
                );
                if toast_area.is_some_and(|area| area.contains(point.into()))
                    || (!launcher_visible
                        && workspace.as_ref().is_some_and(|windows| windows.blocked())
                        && node.id.starts_with("chrome/"))
                {
                    node.actionable = false;
                } else if let Some(id) = node.id.strip_prefix("chrome/")
                    && node.role == "button"
                    && (launcher_visible
                        || !workspace
                            .as_ref()
                            .is_some_and(|windows| windows.owns_chrome_target(point)))
                {
                    node.actionable = state
                        .button_at(point)
                        .is_some_and(|button| id == button.id.as_str() && !button.disabled);
                }
                if !node.actionable {
                    node.actions.clear();
                }
            }
            let layout_animating = keyboard_animating || details_animating || script_animating;
            let sensitive = has_masks || snapshot.nodes.iter().any(|node| node.sensitive);
            if layout_animating {
                for node in &mut snapshot.nodes {
                    node.actionable = false;
                    node.actions.clear();
                }
                if sensitive || self.sensitive_frame {
                    if app_window {
                        // During a transition, sensitive cells may still be painted at their old position.
                        self.workspace_masks.clear();
                        self.workspace_masks.push(bounds);
                    }
                    snapshot.lines.iter_mut().for_each(String::clear);
                    for node in &mut snapshot.nodes {
                        node.text.clear();
                        if node.role == "text" {
                            node.name.clear();
                        }
                    }
                }
            }
            self.sensitive_frame = sensitive || (self.sensitive_frame && layout_animating);
            snapshot
        });
        animation_running
    }

    pub(super) fn next_redraw_in(&self) -> Option<Duration> {
        self.next_redraw_in
    }

    fn synchronize_toast(&mut self, chrome: &ui::ShellChromeViewModel, motion: ui::MotionFrame) {
        if chrome.status.error.is_some() {
            // A disappearing toast must not paint over a higher-priority alert.
            self.toast = None;
        } else {
            sync_shell_toast(&mut self.toast, chrome.status.toast.as_deref(), motion);
        }
        if self
            .toast
            .as_ref()
            .is_some_and(|toast| !toast.is_visible(motion))
        {
            self.toast = None;
        }
    }

    fn synchronize_appearance(&mut self, state: &ShellSession, context: &ui::RenderContext) {
        let identity = (context.theme, state.language.generation());
        if self
            .appearance
            .as_ref()
            .is_some_and(|previous| previous != &identity)
        {
            self.motion.cancel_for_bounds_change();
        }
        self.appearance = Some(identity);
    }

    pub(super) fn synchronize_after_input(
        &mut self,
        state: &ShellSession,
        context: &ui::RenderContext,
    ) {
        let context = if state.content_screen() == ShellScreen::FirstRunSetup {
            ui::setup_render_context(&state.to_setup_view_model(), context)
        } else {
            context.clone()
        };
        self.synchronize_appearance(state, &context);
        let chrome = state.to_shell_chrome_view_model();
        let layout = state.shell_frame_layout(
            Rect::new(0, 0, state.terminal_size().0, state.terminal_size().1),
            chrome.status.time_button_label.as_deref(),
            &context,
        );
        self.motion.update_layout(
            state,
            &state.input_keyboard_content_layout(layout),
            context.theme,
            state
                .interaction_motion_frame(context.motion)
                .reduced_motion,
        );
    }
    pub(super) fn cancel_for_suspend(&mut self, state: &ShellSession) -> Option<RoutedEvent> {
        self.motion.cancel_for_suspend(state)
    }
    pub(super) fn cancel_for_bounds_change(&mut self) {
        self.toast_area = None;
        self.motion.cancel_for_bounds_change();
    }
    pub(super) fn take_deferred_close(&mut self, state: &ShellSession) -> Option<RoutedEvent> {
        self.motion.take_deferred_close(state)
    }
    pub(super) fn prepare_input(
        &mut self,
        state: &mut ShellSession,
        input: InputEvent,
        platform: &dyn Platform,
        received_at: Instant,
    ) -> Option<InputEvent> {
        if matches!(input, InputEvent::FocusLost) || state.screen_saver.active {
            self.toast_pressed_buttons.clear();
        }
        if state.screen_saver.active {
            return state.prepare_input(input, platform, received_at);
        }
        if let InputEvent::Mouse(mouse) = &input {
            let covered = self
                .toast_area
                .is_some_and(|area| area.contains(mouse.coordinates().into()));
            let blocked_gesture = match mouse.kind {
                ui::MouseEventKind::Down(button) => {
                    if covered {
                        self.toast_pressed_buttons.insert(button);
                    } else {
                        self.toast_pressed_buttons.remove(&button);
                    }
                    covered
                }
                ui::MouseEventKind::Up(button) => self.toast_pressed_buttons.remove(&button),
                ui::MouseEventKind::Drag(button) => {
                    if covered {
                        self.toast_pressed_buttons.insert(button);
                    }
                    self.toast_pressed_buttons.contains(&button)
                }
                _ => false,
            };
            if covered || blocked_gesture {
                state.consume_screen_saver_input(&input, received_at);
                state.interaction.pointer_position = None;
                state.hovered_component = None;
                if mouse.kind != ui::MouseEventKind::Moved {
                    state.cancel_pointer_gestures_for_modal();
                    state.pages.editor.editor_drag_anchor = None;
                    state.pages.system_status.system_status_widget_drag = None;
                    state.last_click = None;
                }
                return None;
            }
        }
        if matches!(input, InputEvent::FocusLost | InputEvent::Resize { .. }) {
            if let Some(close) = self.motion.cancel_for_suspend(state) {
                state.apply_routed_event(close, platform, received_at);
            }
        } else {
            self.motion.finish_before_input(&input);
            if let Some(close) = self.motion.take_deferred_close(state) {
                state.apply_routed_event(close, platform, received_at);
                if input.is_mouse()
                    || matches!(&input, InputEvent::Key(key) if key.label() == "Esc")
                {
                    return None;
                }
            }
        }
        if self.motion.blocks_before_route(&input) {
            return None;
        }
        state.prepare_input(input, platform, received_at)
    }
    pub(super) fn dispatch_input(
        &mut self,
        state: &mut ShellSession,
        input: InputEvent,
        platform: &dyn Platform,
        received_at: Instant,
    ) -> (ShellAction, bool) {
        dispatch_motion_aware_input(state, &mut self.motion, input, platform, received_at)
    }
}

pub(super) fn sync_shell_toast(
    toast: &mut Option<ui::components::Toast>,
    visible_message: Option<&str>,
    frame: ui::MotionFrame,
) {
    match visible_message {
        Some(message) => match toast.as_mut() {
            Some(toast) if toast.message == message => {
                if toast.dismiss_at.is_some() {
                    toast.resume(frame);
                }
            }
            _ => {
                *toast = Some(ui::components::Toast::new(
                    message,
                    ui::components::ToastTone::Info,
                    frame,
                ));
            }
        },
        None => {
            if let Some(toast) = toast.as_mut()
                && toast.dismiss_at.is_none()
            {
                toast.dismiss(frame);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/session/compositor.rs"]
mod tests;
