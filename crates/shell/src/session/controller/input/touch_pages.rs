use crate::session::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TouchScroll {
    Settings,
    SettingsPicker,
    SettingsCategories,
    SettingsUpdateTree,
    Clock,
    SetupPage,
    SetupList(tundra_sdk::wizard::Id),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(screen: ShellScreen) -> ShellSession {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (30, 10),
            ShellHomeMode::User,
        );
        state.set_navigation_path(vec![screen]);
        state
    }

    fn focus_setup_theme(state: &mut ShellSession) {
        state.apply_input(InputEvent::from_key_label("F10"));
        for _ in 0..state.focus_order().len() {
            if state.focused_component() == ShellComponent::Wizard("SetupTheme") {
                return;
            }
            state.apply_input(InputEvent::from_key_label("Tab"));
        }
        panic!("theme list did not receive focus");
    }

    #[test]
    fn setup_scrollbar_drag_reaches_hidden_fields_without_activating_them() {
        let mut state = state(ShellScreen::FirstRunSetup);
        state.terminal_size.1 = 7;
        state.pages.setup.set_step("theme-frame");
        state.refresh_hit_map();
        let region = state
            .touch_regions()
            .into_iter()
            .find(|region| region.kind == TouchScroll::SetupPage)
            .unwrap();
        state.handle_touch_pages_pointer(MouseInput::new(
            region.track.x,
            region.track.y + 1,
            ui::MouseEventKind::Down(PointerButton::Left),
        ));
        state.handle_touch_pages_pointer(MouseInput::new(
            region.track.x,
            region.track.bottom() - 1,
            ui::MouseEventKind::Drag(PointerButton::Left),
        ));
        assert!(state.pages.setup.interaction.page_offset > 0);
        assert_eq!(state.pages.setup.model().step, "theme-frame");
        state.handle_touch_pages_pointer(MouseInput::new(
            0,
            0,
            ui::MouseEventKind::Up(PointerButton::Left),
        ));
        assert!(state.pages.common.page_touch.drag.is_none());
    }

    #[test]
    fn compact_page_routes_leave_the_shared_header_and_keep_setup_previous_step() {
        let mut clock = state(ShellScreen::Clock);
        let model = clock.to_clock_view_model_at(&clock.app.snapshot().clock, Instant::now());
        let main = clock.touch_main();
        let new = ui::clock_page_layout(main, &model).new_button;
        assert!(matches!(
            clock.route_touch_pages_pointer(MouseInput::new(
                new.x,
                new.y,
                ui::MouseEventKind::Down(PointerButton::Left)
            )),
            Some(ShellCommand::ClockOpenCreate)
        ));
        assert!(
            clock
                .route_touch_pages_pointer(MouseInput::new(
                    main.right() - 1,
                    main.y.saturating_sub(1),
                    ui::MouseEventKind::Down(PointerButton::Left)
                ))
                .is_none()
        );
        clock.cancel_touch_pages_pointer();
        let mut setup = state(ShellScreen::FirstRunSetup);
        setup.pages.setup.set_step("theme-frame");
        setup.pages.setup.interaction.page_offset = u16::MAX;
        setup.refresh_hit_map();
        let view = setup.to_setup_view_model();
        let previous = ui::setup_layout(setup.touch_main(), &view).field("SetupBack");
        assert!(!previous.is_empty());
        for kind in [ui::MouseEventKind::Down, ui::MouseEventKind::Up] {
            setup.apply_input(InputEvent::Mouse(MouseInput::new(
                previous.x,
                previous.y,
                kind(PointerButton::Left),
            )));
        }
        assert_eq!(setup.active_screen(), ShellScreen::FirstRunSetup);
        assert_eq!(setup.pages.setup.model().step, "language-time");

        setup.apply_input(InputEvent::from_key_label("F10"));
        for _ in 0..setup.focus_order().len() {
            if setup.focused_component() == ShellComponent::Wizard("SetupBack") {
                break;
            }
            setup.apply_input(InputEvent::from_key_label("Tab"));
        }
        assert_eq!(
            setup.focused_component(),
            ShellComponent::Wizard("SetupBack")
        );
        setup.apply_input(InputEvent::from_key_label("Enter"));
        assert_eq!(setup.pages.setup.model().step, "language-time");
    }

    #[test]
    fn releasing_an_old_setup_button_does_not_advance_the_new_step() {
        let mut state = state(ShellScreen::FirstRunSetup);
        state.terminal_size = (108, 20);
        state.refresh_hit_map();
        let model = state.to_setup_view_model();
        let layout = ui::setup_layout(state.touch_main(), &model);
        let next = layout.field("SetupNext");
        let point = (next.x, next.y);
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        state.apply_input(InputEvent::from_key_label("F10"));
        assert_eq!(state.to_setup_view_model().page.step, "theme-frame");
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert_eq!(state.to_setup_view_model().page.step, "theme-frame");
    }

    #[test]
    fn setup_selects_a_scrolled_palette_on_release() {
        let mut state = state(ShellScreen::FirstRunSetup);
        let _language = i18n::enter_snapshot(state.language.clone());
        state.terminal_size = (108, 20);
        focus_setup_theme(&mut state);
        state.apply_input(InputEvent::from_key_label("End"));
        let model = state.to_setup_view_model();
        assert_eq!(model.interaction.focused, Some("SetupTheme"));
        assert_eq!(
            model
                .page
                .field("SetupTheme")
                .unwrap()
                .selected_index()
                .unwrap(),
            ascii_assets::color_schemes().len() - 1
        );
        let layout = ui::setup_layout(state.touch_main(), &model);
        assert!(
            layout.field_layout("SetupTheme").unwrap().start > 0
                && layout.field_layout("SetupTheme").unwrap().start
                    < model
                        .page
                        .field("SetupTheme")
                        .unwrap()
                        .selected_index()
                        .unwrap()
        );
        let area = layout.options("SetupTheme")[0];
        assert!(!area.is_empty());
        let point = (area.x, area.y);
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        assert_eq!(
            state
                .to_setup_view_model()
                .page
                .field("SetupTheme")
                .unwrap()
                .selected_index()
                .unwrap(),
            model
                .page
                .field("SetupTheme")
                .unwrap()
                .selected_index()
                .unwrap()
        );
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert_eq!(
            state
                .to_setup_view_model()
                .page
                .field("SetupTheme")
                .unwrap()
                .selected_index()
                .unwrap(),
            layout.field_layout("SetupTheme").unwrap().start
        );
    }

    #[test]
    fn setup_wheel_targets_timezone_rows_and_scrollbar_without_selecting() {
        let mut state = state(ShellScreen::FirstRunSetup);
        state.platform_kind = PlatformKind::Windows;
        state.terminal_size = (108, 20);
        state.refresh_hit_map();
        let initial = state.to_setup_view_model();
        assert_eq!(initial.interaction.focused, Some("SetupLanguage"));
        let layout = ui::setup_layout(state.touch_main(), &initial);
        let row = layout.options("SetupTimezone")[0];
        let mut point = (row.x, row.y);
        for _ in 0..2 {
            let start = state
                .to_setup_view_model()
                .interaction
                .list_offset("SetupTimezone");
            state.apply_input(InputEvent::mouse_scroll(ScrollDirection::Down, point));
            let model = state.to_setup_view_model();
            assert!(model.interaction.list_offset("SetupTimezone") > start);
            assert_eq!(
                model
                    .page
                    .field("SetupTimezone")
                    .unwrap()
                    .selected_index()
                    .unwrap(),
                initial
                    .page
                    .field("SetupTimezone")
                    .unwrap()
                    .selected_index()
                    .unwrap()
            );
            assert_eq!(
                model
                    .page
                    .field("SetupLanguage")
                    .unwrap()
                    .selected_index()
                    .unwrap(),
                initial
                    .page
                    .field("SetupLanguage")
                    .unwrap()
                    .selected_index()
                    .unwrap()
            );
            let region = state
                .touch_regions()
                .into_iter()
                .find(|region| region.kind == TouchScroll::SetupList("SetupTimezone"))
                .unwrap();
            let (thumb, _) =
                ui::components::Scrollbar::new(region.content, region.viewport, region.offset)
                    .thumb_range(region.track);
            point = (region.track.x, region.track.y + thumb);
        }
        let scrolled = state
            .to_setup_view_model()
            .interaction
            .list_offset("SetupTimezone");
        state.apply_input(InputEvent::Resize {
            width: 109,
            height: 20,
        });
        assert_eq!(
            state
                .to_setup_view_model()
                .interaction
                .list_offset("SetupTimezone"),
            scrolled
        );
    }

    #[test]
    fn setup_focus_routes_wheel_in_compact_keyboard_layout_and_keeps_drag_offset() {
        let mut state = state(ShellScreen::FirstRunSetup);
        let _language = i18n::enter_snapshot(state.language.clone());
        state.terminal_size = (108, 20);
        focus_setup_theme(&mut state);
        let initial = state.to_setup_view_model();
        assert_eq!(initial.interaction.focused, Some("SetupTheme"));
        state.toggle_input_keyboard();
        state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
        state.refresh_hit_map();
        let main = state.touch_main();
        let layout = ui::setup_layout(main, &initial);
        let track = layout
            .field_layout("SetupTheme")
            .unwrap()
            .scroll
            .as_ref()
            .unwrap()
            .track;
        let blank = (main.right() - 1, main.y);
        assert_eq!(state.hit_map.target_at(blank), None);
        state.apply_input(InputEvent::mouse_scroll(ScrollDirection::Down, blank));
        let wheel_start = state
            .to_setup_view_model()
            .interaction
            .list_offset("SetupTheme");
        assert!(wheel_start > initial.interaction.list_offset("SetupTheme"));
        assert_eq!(
            state
                .to_setup_view_model()
                .page
                .field("SetupTheme")
                .unwrap()
                .selected_index()
                .unwrap(),
            initial
                .page
                .field("SetupTheme")
                .unwrap()
                .selected_index()
                .unwrap()
        );

        let point = (track.x, track.bottom() - 1);
        state.apply_input(InputEvent::mouse_down(
            PointerButton::Left,
            (track.x, track.y),
        ));
        state.apply_input(InputEvent::mouse_drag(PointerButton::Left, point));
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        let dragged = state.to_setup_view_model();
        assert!(dragged.interaction.list_offset("SetupTheme") > wheel_start);
        assert_eq!(
            dragged
                .page
                .field("SetupTheme")
                .unwrap()
                .selected_index()
                .unwrap(),
            initial
                .page
                .field("SetupTheme")
                .unwrap()
                .selected_index()
                .unwrap()
        );
        state.ensure_setup_focus_visible_in(main);
        state.refresh_hit_map();
        assert_eq!(
            state
                .to_setup_view_model()
                .interaction
                .list_offset("SetupTheme"),
            dragged.interaction.list_offset("SetupTheme")
        );

        state.apply_input(InputEvent::from_key_label("Right"));
        let selected = state.to_setup_view_model();
        assert_eq!(
            selected
                .page
                .field("SetupTheme")
                .unwrap()
                .selected_index()
                .unwrap(),
            initial
                .page
                .field("SetupTheme")
                .unwrap()
                .selected_index()
                .unwrap()
                + 1
        );
        assert!(
            selected.interaction.list_offset("SetupTheme")
                <= selected
                    .page
                    .field("SetupTheme")
                    .unwrap()
                    .selected_index()
                    .unwrap()
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TouchDrag {
    kind: TouchScroll,
    grab: u16,
    screen: ShellScreen,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(in crate::session) struct PageTouchState {
    drag: Option<TouchDrag>,
}

#[derive(Debug, Clone, Copy)]
struct TouchScrollRegion {
    kind: TouchScroll,
    track: Rect,
    content: usize,
    viewport: usize,
    offset: usize,
}

impl ShellSession {
    pub(in crate::session) fn touch_pages_pointer_drag_active(&self) -> bool {
        self.pages.common.page_touch.drag.is_some()
    }

    pub(in crate::session) fn cancel_touch_pages_pointer(&mut self) {
        self.pages.common.page_touch.drag = None;
    }

    pub(in crate::session) fn touch_main(&self) -> Rect {
        let terminal = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        match self.shell_layout_for(terminal) {
            ui::ShellLayout::Full { main, .. } | ui::ShellLayout::Compact(main) => main,
        }
    }

    fn touch_regions(&self) -> Vec<TouchScrollRegion> {
        let mut regions = Vec::new();
        let mut add = |kind, track: Option<Rect>, content, viewport, offset| {
            if let Some(track) = track {
                regions.push(TouchScrollRegion {
                    kind,
                    track,
                    content,
                    viewport,
                    offset,
                });
            }
        };
        match self.active_screen() {
            ShellScreen::Settings => {
                if let Some(model) = self.to_settings_view_model() {
                    let layout = ui::settings_layout(self.touch_main(), &model);
                    if layout.number_editor.is_some() {
                        return regions;
                    } else if layout.animation_editor.is_some() {
                        return regions;
                    } else if let Some(picker) = model.picker.as_ref() {
                        let list = layout.picker_list.unwrap_or_default();
                        add(
                            TouchScroll::SettingsPicker,
                            (picker.options.len() > usize::from(list.height) && !list.is_empty())
                                .then(|| Rect::new(list.right() - 1, list.y, 1, list.height)),
                            picker.options.len(),
                            usize::from(list.height),
                            picker.viewport_start(usize::from(list.height)),
                        );
                    } else if layout.overlay_apply.is_none() && layout.update_confirmation.is_none()
                    {
                        add(
                            TouchScroll::Settings,
                            layout.scrollbar,
                            layout.content_height,
                            usize::from(layout.detail.height),
                            usize::from(layout.scroll_offset),
                        );
                        add(
                            TouchScroll::SettingsCategories,
                            layout.category_scrollbar,
                            ui::SettingsCategory::ALL.len(),
                            layout.category_capacity,
                            layout.category_window_start,
                        );
                        if let Some(graph) = layout.update_content.and_then(|content| content.graph)
                        {
                            add(
                                TouchScroll::SettingsUpdateTree,
                                graph.scrollbar,
                                graph.total,
                                graph.capacity,
                                graph.offset,
                            );
                        }
                    }
                }
            }
            ShellScreen::Clock => {
                let model = self.to_clock_view_model_at(&self.app.snapshot().clock, Instant::now());
                let layout = ui::clock_page_layout(self.touch_main(), &model);
                if layout.create_dialog.is_none() {
                    add(
                        TouchScroll::Clock,
                        layout.scrollbar,
                        model.alarms.len() + model.countdowns.len(),
                        layout.entry_capacity,
                        layout.entry_window_start,
                    );
                }
            }
            ShellScreen::FirstRunSetup if !self.pages.setup.model().saving => {
                let model = self.to_setup_view_model();
                let layout = ui::setup_layout(self.touch_main(), &model);
                let page = layout.viewport;
                add(
                    TouchScroll::SetupPage,
                    page.scrollbar,
                    usize::from(page.content.height),
                    usize::from(page.area.height),
                    usize::from(page.offset),
                );
                for field in &layout.fields {
                    if let Some(scroll) = &field.scroll {
                        add(
                            TouchScroll::SetupList(field.id),
                            Some(scroll.track),
                            scroll.content_len,
                            scroll.viewport_len,
                            scroll.offset,
                        );
                    }
                }
            }
            _ => {}
        }
        regions
    }

    pub(in crate::session) fn touch_scrollbar_at(&self, point: CellPosition) -> bool {
        self.touch_regions()
            .iter()
            .any(|region| ScrollbarOrientation::VerticalRight.hit_test(region.track, point))
    }

    fn setup_wheel_region<'a>(
        &self,
        regions: &'a [TouchScrollRegion],
        point: CellPosition,
    ) -> Option<&'a TouchScrollRegion> {
        if !rect_contains(self.touch_main(), point) {
            return None;
        }
        if let Some(region) = regions
            .iter()
            .find(|region| rect_contains(region.track, point))
        {
            return Some(region);
        }
        let model = self.to_setup_view_model();
        let layout = ui::setup_layout(self.touch_main(), &model);
        let kind = layout
            .fields
            .iter()
            .find(|field| rect_contains(field.group, point))
            .map(|field| TouchScroll::SetupList(field.id))
            .or_else(|| model.interaction.focused.map(TouchScroll::SetupList))
            .unwrap_or(TouchScroll::SetupPage);
        regions
            .iter()
            .find(|region| region.kind == kind)
            .or_else(|| {
                regions
                    .iter()
                    .find(|region| region.kind == TouchScroll::SetupPage)
            })
    }

    pub(in crate::session) fn route_touch_pages_pointer(
        &self,
        mouse: MouseInput,
    ) -> Option<ShellCommand> {
        let point = mouse.coordinates();
        if self
            .pages
            .common
            .page_touch
            .drag
            .is_some_and(|drag| drag.screen == self.active_screen())
            && matches!(
                mouse.kind,
                ui::MouseEventKind::Drag(PointerButton::Left)
                    | ui::MouseEventKind::Up(PointerButton::Left)
            )
        {
            return Some(ShellCommand::TouchPagesPointer(mouse));
        }
        if matches!(mouse.kind, ui::MouseEventKind::Down(PointerButton::Left))
            && self.touch_scrollbar_at(point)
        {
            return Some(ShellCommand::TouchPagesPointer(mouse));
        }
        if !rect_contains(self.touch_main(), point) {
            return None;
        }
        if self.active_screen() == ShellScreen::Clock
            && matches!(mouse.kind, ui::MouseEventKind::Down(PointerButton::Left))
        {
            let model = self.to_clock_view_model_at(&self.app.snapshot().clock, Instant::now());
            let layout = ui::clock_page_layout(self.touch_main(), &model);
            if let Some(dialog) = layout.create_dialog {
                if rect_contains(dialog.cancel, point) {
                    return Some(ShellCommand::ClockCloseCreate);
                }
                if rect_contains(dialog.create_alarm, point) {
                    return Some(ShellCommand::ClockCreateAlarm);
                }
                if rect_contains(dialog.create_countdown, point) {
                    return Some(ShellCommand::ClockCreateCountdown);
                }
                for field in 0..3 {
                    if rect_contains(dialog.increments[field], point) {
                        return Some(ShellCommand::ClockCreateAdjust(field, 1));
                    }
                    if rect_contains(dialog.decrements[field], point) {
                        return Some(ShellCommand::ClockCreateAdjust(field, -1));
                    }
                    if rect_contains(dialog.values[field], point)
                        || rect_contains(dialog.labels[field], point)
                    {
                        return Some(ShellCommand::ClockCreateSelectField(field));
                    }
                }
                return Some(ShellCommand::CaptureOverlayInput);
            } else {
                if rect_contains(layout.new_button, point) {
                    return Some(ShellCommand::ClockOpenCreate);
                }
                if rect_contains(layout.manage_button, point) {
                    return self
                        .clock_selected_entry_id()
                        .map(ShellCommand::ClockManageEntry);
                }
                if let Some(row) = layout
                    .entry_rows
                    .iter()
                    .find(|row| rect_contains(row.area, point))
                {
                    return Some(ShellCommand::ClockManageEntry(row.id));
                }
            }
        }
        None
    }

    pub(in crate::session) fn handle_touch_pages_pointer(&mut self, mouse: MouseInput) {
        self.synchronize_overlay_focus();
        let point = mouse.coordinates();
        match mouse.kind {
            ui::MouseEventKind::Up(PointerButton::Left) => {
                self.pages.common.page_touch.drag = None;
                return;
            }
            ui::MouseEventKind::Drag(PointerButton::Left) => {
                if let Some(drag) = self.pages.common.page_touch.drag {
                    if drag.screen != self.active_screen() {
                        self.pages.common.page_touch.drag = None;
                        return;
                    }
                    if let Some(region) = self
                        .touch_regions()
                        .into_iter()
                        .find(|region| region.kind == drag.kind)
                    {
                        let (_, thumb) = ui::components::Scrollbar::new(
                            region.content,
                            region.viewport,
                            region.offset,
                        )
                        .thumb_range(region.track);
                        let offset = scrollbar_window_start(
                            point.1,
                            drag.grab,
                            region.track.y,
                            region.track.height,
                            thumb,
                            region.content,
                            region.viewport,
                        );
                        self.set_touch_offset(region.kind, offset);
                    }
                }
            }
            ui::MouseEventKind::Down(PointerButton::Left) => {
                if let Some(region) = self.touch_regions().into_iter().find(|region| {
                    ScrollbarOrientation::VerticalRight.hit_test(region.track, point)
                }) {
                    let (start, thumb) = ui::components::Scrollbar::new(
                        region.content,
                        region.viewport,
                        region.offset,
                    )
                    .thumb_range(region.track);
                    let thumb_y = region.track.y + start;
                    let grab = if point.1 >= thumb_y && point.1 < thumb_y + thumb {
                        point.1 - thumb_y
                    } else {
                        thumb / 2
                    };
                    self.pages.common.page_touch.drag = Some(TouchDrag {
                        kind: region.kind,
                        grab,
                        screen: self.active_screen(),
                    });
                    let offset = scrollbar_window_start(
                        point.1,
                        grab,
                        region.track.y,
                        region.track.height,
                        thumb,
                        region.content,
                        region.viewport,
                    );
                    self.set_touch_offset(region.kind, offset);
                } else {
                    self.pages.common.page_touch.drag = None;
                }
            }
            ui::MouseEventKind::Scroll(direction) => {
                let delta = match direction {
                    ScrollDirection::Up => -3isize,
                    ScrollDirection::Down => 3,
                    _ => return,
                };
                let regions = self.touch_regions();
                let region = match self.active_screen() {
                    ShellScreen::Settings => regions
                        .iter()
                        .find(|region| region.kind == TouchScroll::SettingsPicker)
                        .or_else(|| regions.first()),
                    ShellScreen::FirstRunSetup => self.setup_wheel_region(&regions, point),
                    _ => return,
                };
                if let Some(region) = region {
                    let offset = region
                        .offset
                        .saturating_add_signed(delta)
                        .min(region.content.saturating_sub(region.viewport));
                    self.set_touch_offset(region.kind, offset);
                }
            }
            _ => {}
        }
        self.refresh_hit_map();
    }

    fn set_touch_offset(&mut self, kind: TouchScroll, offset: usize) {
        match kind {
            TouchScroll::Settings => {
                if let Some(state) = self.pages.settings.settings_state.as_mut() {
                    state.scroll_offset = offset.min(usize::from(u16::MAX)) as u16;
                }
            }
            TouchScroll::SettingsUpdateTree => self.settings_update_state.git_offset = offset,
            TouchScroll::SettingsPicker => {
                if let Some(picker) = self
                    .pages
                    .settings
                    .settings_state
                    .as_mut()
                    .and_then(|state| state.picker.as_mut())
                {
                    picker.window_start = offset;
                }
            }
            TouchScroll::SettingsCategories => {
                let capacity = self
                    .touch_regions()
                    .into_iter()
                    .find(|region| region.kind == kind)
                    .map_or(1, |region| region.viewport);
                self.select_settings_category(
                    ui::SettingsCategory::ALL[(offset + capacity.saturating_sub(1))
                        .min(ui::SettingsCategory::ALL.len() - 1)],
                );
            }
            TouchScroll::Clock => self.pages.clock.clock_entry_window_start = offset,
            TouchScroll::SetupPage => self.pages.setup.interaction.scroll_to(None, offset),
            TouchScroll::SetupList(field) => {
                self.pages.setup.interaction.scroll_to(Some(field), offset)
            }
        }
    }

    pub(in crate::session) fn ensure_touch_auth_focus_visible(&mut self) {
        if self.active_screen() != ShellScreen::FirstRunSetup {
            return;
        }
        self.ensure_setup_focus_visible_in(self.touch_main());
    }

    pub(in crate::session) fn reveal_setup_focus(&mut self) {
        self.pages.setup.interaction.pointer_scrolled = false;
        self.ensure_touch_auth_focus_visible();
    }

    pub(in crate::session) fn ensure_setup_focus_visible_in(&mut self, main: Rect) {
        let _language = i18n::enter_snapshot(self.language.clone());
        let model = self.to_setup_view_model();
        let layout = ui::setup_layout(main, &model);
        layout.ensure_focus_visible(&model, &mut self.pages.setup.interaction);
    }
}
