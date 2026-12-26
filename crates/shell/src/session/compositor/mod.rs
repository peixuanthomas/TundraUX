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

pub(super) struct PreparedFrame {
    layout: ui::TemplateLayout,
    page: Box<dyn ui::ScreenContent>,
    chrome: ui::ShellChromeViewModel,
    context: ui::RenderContext,
    help: Option<ui::PageHelpViewModel>,
    time_sync: Option<ui::TimeSyncDialogViewModel>,
    progress_running: bool,
}

impl PreparedFrame {
    pub(super) fn rainbow_running(&self) -> bool {
        match self.page.area() {
            ui::ContentArea::Document(model) => model.vim_mode.is_some(),
            ui::ContentArea::Script(model) => model.editor.vim_mode.is_some(),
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

    pub(super) fn take_workspace_media(&mut self) -> Option<workspace_protocol::JpegFrame> {
        self.terminal_images
            .values_mut()
            .find_map(ui::TerminalImageCache::take_workspace_media)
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

    pub(super) fn prepare<'a>(
        &mut self,
        state: &ShellSession,
        command_line: impl Into<Option<&'a CommandLineHost>>,
        now: Instant,
        aspect: ui::TerminalCellAspectRatio,
        context: ui::RenderContext,
        icons: Option<&mut LauncherIconRuntime>,
    ) -> PreparedFrame {
        let mut page = bind_template(state, command_line, now, aspect);
        let context = page.render_context(&context);
        self.synchronize_appearance(state, &context);
        let chrome = state.to_shell_chrome_view_model();
        if !state.window_owner.is_view() {
            self.synchronize_toast(&chrome, state.interaction_motion_frame(context.motion));
        }
        let progress_running = self.progress.update(page.as_mut(), context.motion);
        let layout = state.shell_frame_layout(
            Rect::new(0, 0, state.terminal_size().0, state.terminal_size().1),
            chrome.status.time_button_label.as_deref(),
            &context,
        );
        let layout = ui::TemplateLayout::new(state.input_keyboard_content_layout(layout));
        if let ui::ContentArea::Wizard(model) = page.area()
            && model.native_icon_previews_enabled()
            && state.interactive_overlays().is_empty()
            && !state.input_keyboard_open()
            && state.input_keyboard_layout().keyboard.is_empty()
            && let Some(picker) = self.terminal_image_picker.as_ref()
        {
            self.setup_icons
                .prepare(&layout, model, picker, &mut self.terminal_image_cleanup);
        } else {
            self.setup_icons.clear(&mut self.terminal_image_cleanup);
        }
        if state.graphical_icons_enabled()
            && !layout.is_compact()
            && let Some(icons) = icons
        {
            match page.area() {
                ui::ContentArea::Grid(model) => icons.sync_home(model, layout.grid(model)),
                ui::ContentArea::SearchGrid(model) => icons.sync(model, layout.search_grid(model)),
                _ => {}
            }
        }
        let time_sync = (state.content_screen() != ShellScreen::CommandLine)
            .then(|| state.to_time_sync_dialog_view_model())
            .flatten();
        PreparedFrame {
            layout,
            page,
            chrome,
            context,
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
        let mut workspace = workspace;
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
        if let Some((window, frame)) = workspace
            .as_ref()
            .and_then(|windows| windows.focused_status())
        {
            chrome.status.status.clone_from(&frame.status);
            if chrome.status.error.is_none()
                && chrome.status.toast.is_none()
                && let Some(report) = frame
                    .status_report
                    .and_then(|id| state.notification_history.window_report(window, id))
            {
                chrome.status.error = Some(state.language.render_text(&report.message));
                chrome.status.alert_tone = report.tone;
            }
        }
        // Resolve the focused window's full status before laying out the panel and its hit targets.
        let visible_toast = self.toast.as_ref().filter(|toast| {
            !state.notification_has_active_modal()
                && chrome.status.error.is_none()
                && toast.is_visible(frame_context.motion)
        });
        state.displayed_status = Some(visible_toast.map_or_else(
            || chrome.status.full_message(),
            |toast| toast.message.clone(),
        ));
        let notification = state.to_notification_view_model().or_else(|| {
            prepared
                .help
                .as_ref()
                .map(|help| ui::page_help_notification(help, state.help_scroll))
        });
        chrome.terminal_size = (bounds.width, bounds.height);
        let layout = state.shell_frame_layout(
            bounds,
            chrome.status.time_button_label.as_deref(),
            &frame_context,
        );
        let workspace_keyboard = workspace
            .as_ref()
            .is_some_and(|windows| windows.keyboard_available() && !windows.has_overlay())
            && overlays.is_empty();
        let mut layout = state
            .input_keyboard_content_layout(layout)
            .with_keyboard_launcher(workspace_keyboard)
            .with_workspace_taskbar(
                workspace
                    .as_ref()
                    .is_some_and(|windows| windows.shows_taskbar()),
            );
        if let Some(windows) = workspace.as_deref_mut() {
            windows.relayout(bounds, layout.main, !overlays.is_empty());
        }
        let workspace_content = workspace
            .as_ref()
            .is_some_and(|windows| windows.hides_home());
        let workspace_overlay = workspace
            .as_ref()
            .is_some_and(|windows| windows.has_overlay());
        if state.app.storage_config().top_bar.show_esc
            && overlays.is_empty()
            && let Some(windows) = workspace.as_ref()
        {
            let back = windows.back_action();
            if workspace_content || back.is_some() {
                layout = layout.with_back_button(true, back);
            }
        }
        let setup = (!state.managed_surface()
            && !workspace_content
            && !layout.has_chrome()
            && (resized || keyboard_moved))
            .then(|| {
                state.ensure_setup_focus_visible_in(layout.main);
                state.to_setup_view_model()
            });
        let mut capture = self.capture_enabled.then(|| {
            let page = workspace
                .as_ref()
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
        let toast_area = visible_toast
            .filter(|_| overlays.is_empty() && !workspace_overlay)
            .filter(|_| matches!(layout.shell, ui::ShellLayout::Full { bottom, .. } if !bottom.is_empty()))
            .map(|toast| toast.layout(layout.main))
            .filter(|area| !area.is_empty());
        self.toast_area = toast_area;
        if let Some(windows) = workspace.as_deref_mut() {
            windows.remember_chrome(layout, toast_area);
        }
        let workspace_chrome_point = workspace
            .as_ref()
            .filter(|_| overlays.is_empty())
            .and_then(|windows| windows.hovered_chrome_position());
        let hover_position = state
            .interaction
            .hover_position()
            .filter(|point| bounds.contains((*point).into()))
            .filter(|point| toast_area.is_none_or(|area| !area.contains((*point).into())));
        // A steady panel already has the rows and controls prepared for this frame.
        let panel_resized =
            prepared.chrome.terminal_size != (bounds.width, bounds.height) || keyboard_moved;
        let management = match prepared.page.area() {
            ui::ContentArea::Table(model)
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
        let script = match prepared.page.area() {
            ui::ContentArea::Script(model)
                if panel_resized
                    || model.detail_expansion
                        != Some(state.pages.editor.script.detail_motion.value())
                    || model.detail != state.pages.editor.script.visible_detail() =>
            {
                Some(state.to_script_view_model())
            }
            _ => None,
        };
        let content: &dyn ui::ScreenContent = if let Some(model) = &script {
            model
        } else if let Some(model) = &management {
            model
        } else if let Some(model) = &setup {
            model
        } else {
            prepared.page.as_ref()
        };
        let visible_content =
            !workspace_content && (!layout.is_compact() || content.renders_in_compact());
        let replacement;
        let template = if layout == *prepared.layout
            && setup.is_none()
            && script.is_none()
            && management.is_none()
        {
            &prepared.layout
        } else {
            replacement = ui::TemplateLayout::new(layout);
            &replacement
        };
        state.refresh_frame_inputs(
            frame_context.transitions,
            template,
            content.area(),
            notification.as_ref(),
            top_overlay,
        );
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
                    .is_none_or(|windows| !windows.owns_chrome_target(*point))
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
            match content.area() {
                ui::ContentArea::Directory(model) => {
                    let explorer_layout = template.directory(model);
                    let model = state.explorer_view_with_visible_entries(model, explorer_layout);
                    ui::render_explorer_content_with_layout(
                        frame,
                        explorer_layout,
                        &model,
                        context,
                    );
                }
                ui::ContentArea::Web(model) => ui::browser::render_browser_images_with_layout(
                    frame,
                    layout.main,
                    model,
                    context,
                    self.terminal_images.entry((page, 0)).or_default(),
                    picker,
                    template.web(model),
                ),
                ui::ContentArea::Terminal(model) => ui::render_command_line_content_with_images(
                    frame,
                    layout.main,
                    ui::command_line_terminal_area_in(&layout),
                    model,
                    context,
                    self.terminal_images.entry((page, 0)).or_default(),
                    picker,
                ),
                ui::ContentArea::Document(model) => {
                    ui::render_editor_images_with_layout(
                        frame,
                        layout.main,
                        model,
                        context,
                        self.terminal_images.entry((page, 1)).or_default(),
                        picker,
                        template.document(model),
                    );
                }
                ui::ContentArea::Script(model) => {
                    self.terminal_images.entry((page, 1)).or_default();
                    self.terminal_images.entry((page, 2)).or_default();
                    let [Some(editor), Some(output)] = self
                        .terminal_images
                        .get_disjoint_mut([&(page, 1), &(page, 2)])
                    else {
                        unreachable!()
                    };
                    ui::render_script_images_with_layout(
                        frame,
                        layout.main,
                        model,
                        context,
                        editor,
                        output,
                        picker,
                        template.script(model),
                    );
                }
                _ => content.render_content(
                    frame,
                    template,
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
            content.render_overlay_underlay(frame, template, context);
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
            content.render_overlay_top(frame, template, &page_context);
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
        if capture_after_page_overlays {
            self.motion.capture_base(frame.buffer_mut(), state);
        }
        if guide || notification.is_some() || prepared.time_sync.is_some() {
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
        } else if let Some(notification) = &notification {
            ui::render_notification_overlay_with_context(
                frame,
                layout.modal_area(),
                notification,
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
        match content.area() {
            ui::ContentArea::Terminal(_) => {
                terminal_areas.extend(ui::command_line_terminal_area_in(&layout))
            }
            ui::ContentArea::Document(model) if model.vim_terminal.is_some() => {
                terminal_areas.push(ui::editor_vim_terminal_area(layout.main));
            }
            ui::ContentArea::Script(model) => {
                let script = template.script(model);
                if model.editor.vim_terminal.is_some() {
                    terminal_areas.push(script.editor.canvas);
                }
                if model.output.is_some() {
                    terminal_areas.push(script.output_area);
                }
            }
            ui::ContentArea::Table(model) if model.terminal => {
                terminal_areas.push(template.table(model).output_text);
            }
            _ => {}
        }
        if let Some(model) = state.auto_admin_view() {
            terminal_areas
                .push(ui::auto_admin_layout_in(state.auto_admin_available_area(), &model).terminal);
        }
        // A dismissed overlay can still be fading out above an AppHost frame.
        self.motion.process_host(
            context.motion.scaled_delta(),
            frame.buffer_mut(),
            state,
            &terminal_areas,
        );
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
        if let Some(windows) = workspace.as_deref_mut() {
            windows.render_overlay(frame, context, capture.as_ref(), !overlays.is_empty());
        }
        let setup_icon_model = match content.area() {
            ui::ContentArea::Wizard(model)
                if visible_content
                    && native_images_allowed
                    && !workspace_overlay
                    && !self.motion.is_running()
                    && model.native_icon_previews_enabled() =>
            {
                Some((model, template))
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
            (overlays.is_empty() && visible_content && content.busy_visible(template))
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
            let app_window = state.window_owner.is_view();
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
                    || (workspace.as_ref().is_some_and(|windows| windows.blocked())
                        && node.id.starts_with("chrome/"))
                {
                    node.actionable = false;
                } else if let Some(id) = node.id.strip_prefix("chrome/")
                    && node.role == "button"
                    && !workspace
                        .as_ref()
                        .is_some_and(|windows| windows.owns_chrome_target(point))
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
        let context =
            if !state.managed_surface() && state.content_screen() == ShellScreen::FirstRunSetup {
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
    pub(super) fn cancel_for_resize(
        &mut self,
        workspace: Option<&mut super::workspace::Workspace>,
    ) {
        self.cancel_for_bounds_change();
        // A full-screen size notice can bypass workspace layout until the original size returns.
        if let Some(windows) = workspace {
            windows.invalidate_layout();
        }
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
