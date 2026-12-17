use crate::session::overlays::ShellOverlayDescriptor;
use crate::session::*;
impl ShellSession {
    pub(in crate::session) fn refresh_hit_map(&mut self) {
        let _language = i18n::enter_snapshot(self.language.clone());
        self.refresh_hit_map_with_motion(ui::MotionTransitions::default());
    }

    pub(in crate::session) fn refresh_hit_map_with_motion(
        &mut self,
        motion: ui::MotionTransitions,
    ) {
        let context = ui::RenderContext {
            transitions: motion,
            ..ui::RenderContext::default()
        };
        let bounds = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let layout =
            self.shell_frame_layout(bounds, self.status_time_button_label().as_deref(), &context);
        self.refresh_hit_map_with_frame_layout(motion, self.input_keyboard_content_layout(layout));
    }

    pub(in crate::session) fn shell_layout_for(&self, bounds: Rect) -> ui::ShellLayout {
        self.shell_frame_layout_for(bounds).shell
    }

    pub(in crate::session) fn shell_frame_layout_for(&self, bounds: Rect) -> ui::ShellFrameLayout {
        self.frame_layout
            .filter(|layout| {
                layout.bounds == bounds && layout.has_chrome() == self.shell_chrome_visible()
            })
            .unwrap_or_else(|| {
                self.input_keyboard_content_layout(self.shell_frame_layout(
                    bounds,
                    self.status_time_button_label().as_deref(),
                    &ui::RenderContext::default(),
                ))
            })
    }

    pub(in crate::session) fn refresh_hit_map_with_frame_layout(
        &mut self,
        motion: ui::MotionTransitions,
        layout: ui::ShellFrameLayout,
    ) {
        if self.pages.common.selected_id() != Some(self.active_page_id()) {
            return;
        }
        let _language = i18n::enter_snapshot(self.language.clone());
        self.frame_layout = Some(layout);
        let overlay = self.active_overlay_descriptor();
        let owner = overlay.as_ref().and_then(ShellOverlayDescriptor::component);
        // Input can also arrive between frames. Prepare only the geometry that event routing needs.
        let screen = self.content_screen();
        let needs_page = match screen {
            ShellScreen::Home if !self.managed_surface() => {
                self.load_home_order();
                true
            }
            ShellScreen::FirstRunSetup if !self.managed_surface() => {
                self.configure_setup();
                true
            }
            ShellScreen::Clock => true,
            ShellScreen::Explorer => owner.is_some(),
            ShellScreen::Launcher => owner == Some(ShellComponent::Launcher),
            ShellScreen::Editor => owner == Some(ShellComponent::Editor),
            _ => false,
        };
        // Overlays can outlive the authenticated page during navigation.
        let page: Option<Box<dyn ui::ScreenContent>> = match (screen, owner) {
            (ShellScreen::Settings, Some(ShellComponent::Settings)) => self
                .to_settings_view_model()
                .map(|model| Box::new(model) as _),
            (
                ShellScreen::Diagnostics | ShellScreen::SystemStatus,
                Some(ShellComponent::DiagnosticsRepairDialog),
            ) => Some(Box::new(self.to_diagnostics_view_model())),
            _ if needs_page => Some(bind_template(
                self,
                None,
                Instant::now(),
                Default::default(),
            )),
            _ => None,
        };
        let content = page
            .as_ref()
            .map_or(ui::ContentArea::Standard, |model| model.area());
        let explorer_overlay = match content {
            ui::ContentArea::Directory(model) => ui::explorer_layout(layout.main, model)
                .overlay
                .map(|o| o.area),
            _ => None,
        };
        let notification = self.notification_active_modal_view_model().or_else(|| {
            self.help_open.then(|| {
                ui::page_help_notification(&self.to_page_help_view_model(), self.help_scroll)
            })
        });
        self.refresh_frame_inputs(
            motion,
            layout,
            content,
            explorer_overlay,
            notification.as_ref(),
            overlay.as_ref(),
        );
    }

    pub(in crate::session) fn refresh_frame_inputs(
        &mut self,
        motion: ui::MotionTransitions,
        layout: ui::ShellFrameLayout,
        content: ui::ContentArea<'_>,
        explorer_overlay: Option<Rect>,
        notification: Option<&ui::NotificationViewModel>,
        overlay: Option<&ShellOverlayDescriptor>,
    ) {
        if self.pages.common.selected_id() != Some(self.active_page_id()) {
            return;
        }
        self.synchronize_overlay_focus();
        self.frame_layout = Some(layout);
        self.overlay_interaction_ready = overlay.is_none_or(|overlay| overlay.target.is_none())
            || ui::RenderContext {
                transitions: motion,
                ..ui::RenderContext::default()
            }
            .overlay_interaction_ready();
        self.hit_map_generation = self.hit_map_generation.saturating_add(1);
        self.hit_map = build_shell_hit_map(
            self,
            layout,
            content,
            explorer_overlay,
            notification,
            overlay,
        );
        if let ui::ContentArea::Grid(model) = content {
            self.pages.home.selected_home_entry_index = self
                .pages
                .home
                .selected_home_entry_index
                .min(model.entries().len().saturating_sub(1));
            if !layout.is_compact() {
                self.pages.home.home_viewport_offset =
                    ui::home_layout(layout.main, model).visible_start;
            }
        }
        let (focus_manager, focus_order) = Self::manager_for_order(
            self.frame_focus_order(content, overlay),
            Some(self.pages.common.focused_component),
        );
        if let Some(focused_component) =
            self.focused_component_from_manager(&focus_manager, &focus_order)
            && focused_component != self.pages.common.focused_component
        {
            self.pages.common.focused_component = focused_component;
            if let Some(field) = setup_field_for_component(self.pages.common.focused_component) {
                self.pages.setup.setup_focused_field = field;
            }
        }
    }

    pub(in crate::session) fn focus_order(&self) -> Vec<ShellComponent> {
        self.frame_focus_order(
            ui::ContentArea::Standard,
            self.active_overlay_descriptor().as_ref(),
        )
    }

    fn frame_focus_order(
        &self,
        content: ui::ContentArea<'_>,
        overlay: Option<&ShellOverlayDescriptor>,
    ) -> Vec<ShellComponent> {
        if self.overlay_interaction_ready
            && let Some(overlay) = overlay
            && overlay.target.is_some()
        {
            return overlay.focus_order();
        }
        if self.managed_surface() {
            return Vec::new();
        }
        let screen = self.content_screen();
        if screen == ShellScreen::FirstRunSetup {
            return match content {
                ui::ContentArea::Wizard(model) => SETUP_FIELDS
                    .into_iter()
                    .filter(|field| model.field_enabled(*field))
                    .map(setup_component_for_field)
                    .collect(),
                _ => self.setup_focus_order(),
            };
        }
        if screen == ShellScreen::Clock {
            let (read_only, has_entries) = match content {
                ui::ContentArea::Clock(model) => (
                    model.is_read_only(),
                    !model.alarms.is_empty() || !model.countdowns.is_empty(),
                ),
                _ => (
                    self.is_strict_guest(),
                    !self.ordered_clock_entry_ids_at(Instant::now()).is_empty(),
                ),
            };
            if read_only {
                return vec![if self
                    .frame_layout
                    .is_some_and(|layout| layout.time_button.is_some())
                {
                    ShellComponent::ClockButton
                } else {
                    ShellComponent::Clock
                }];
            }
            let mut order = vec![ShellComponent::ClockNewButton];
            if has_entries {
                order.push(ShellComponent::ClockEntryList);
            }
            return order;
        }
        if screen != ShellScreen::Home {
            return vec![crate::session::navigation::screen_focus(screen)];
        }
        if self
            .hit_map
            .regions()
            .iter()
            .any(|region| region.component == ShellComponent::CompactHome)
        {
            return vec![ShellComponent::CompactHome, ShellComponent::TopBar];
        }

        let mut order = vec![ShellComponent::Home];
        let has_entries = match content {
            ui::ContentArea::Grid(model) => !model.entries().is_empty(),
            _ => !self.user_home_entries().is_empty(),
        };
        if has_entries {
            order.push(ShellComponent::HomeEdit);
        }
        if let Some(layout) = self.frame_layout {
            order.extend(
                [
                    (layout.time_button, ShellComponent::ClockButton),
                    (layout.help_button, ShellComponent::HelpButton),
                ]
                .into_iter()
                .filter_map(|(area, component)| area.map(|_| component)),
            );
        }
        order.extend([ShellComponent::StatusBar, ShellComponent::TopBar]);
        order
    }

    pub(in crate::session) fn focus_manager(
        &self,
        preferred_focus: Option<ShellComponent>,
    ) -> (ui::FocusManager, Vec<ShellComponent>) {
        Self::manager_for_order(self.focus_order(), preferred_focus)
    }

    fn manager_for_order(
        focus_order: Vec<ShellComponent>,
        preferred_focus: Option<ShellComponent>,
    ) -> (ui::FocusManager, Vec<ShellComponent>) {
        let mut focus_manager =
            ui::FocusManager::with_order(focus_order.iter().copied().map(ShellComponent::focus_id))
                .expect("Shell focus order must contain unique component ids");

        if let Some(component) = preferred_focus {
            let _ = focus_manager.set_focus(component.focus_id());
        }

        (focus_manager, focus_order)
    }

    pub(in crate::session) fn focused_component_from_manager(
        &self,
        focus_manager: &ui::FocusManager,
        focus_order: &[ShellComponent],
    ) -> Option<ShellComponent> {
        focus_manager
            .focused()
            .and_then(|id| ShellComponent::from_focus_id(id, focus_order))
    }

    pub(in crate::session) fn move_focus(&mut self, direction: ui::FocusDirection) {
        let (mut focus_manager, focus_order) =
            self.focus_manager(Some(self.pages.common.focused_component));
        focus_manager.move_focus(direction);
        if let Some(component) = self.focused_component_from_manager(&focus_manager, &focus_order) {
            self.pages.common.focused_component = component;
        }
    }

    pub(in crate::session) fn focus_component(&mut self, component: ShellComponent) {
        let (mut focus_manager, focus_order) =
            self.focus_manager(Some(self.pages.common.focused_component));
        if focus_manager.set_focus(component.focus_id()).is_ok()
            && let Some(component) =
                self.focused_component_from_manager(&focus_manager, &focus_order)
        {
            self.pages.common.focused_component = component;
        }
    }

    pub(in crate::session) fn apply_restored_session(&mut self, session: &ShellRestoredSession) {
        self.reset_navigation(ShellScreen::Home);
        self.pages.common.active_popup = None;

        let (focus_manager, focus_order) = self.focus_manager(Some(session.focused_component));
        self.pages.common.focused_component = self
            .focused_component_from_manager(&focus_manager, &focus_order)
            .unwrap_or(ShellComponent::Home);
        self.refresh_hit_map();
    }

    pub(in crate::session) fn dismiss_power_menu(&mut self, now: Instant) {
        self.notification_dismiss_modal_by_key(EXIT_CONFIRM_NOTIFICATION_KEY);
        self.return_from_screen(ShellScreen::ExitConfirm);
        self.app.dispatch_at(app::AppCommand::CancelExit, now);
    }
}
