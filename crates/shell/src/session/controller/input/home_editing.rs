use crate::session::*;
use tundra_sdk::{
    App as _,
    grid::{Effect, Event},
};
use ui::components::{ComponentEvent, ContextMenu, ContextMenuItem};

impl ShellSession {
    pub(in crate::session) fn load_home_order(&mut self) {
        if !self.owns_home() {
            return;
        }
        let Some(session) = self.app.auth_session() else {
            return;
        };
        if self.storage_manager.is_some()
            && self.pages.home.order_user_id.as_ref() != Some(&session.user_id)
        {
            self.refresh_home_preferences();
        }
    }

    pub(in crate::session) fn refresh_home_preferences(&mut self) {
        if self.window_owner
            == window_launch::WindowOwner::App(window_launch::WindowApplication::Launcher)
        {
            if self.app.launcher_state().is_some() {
                self.load_launcher_shortcuts();
            }
            return;
        }
        if !self.owns_home() {
            return;
        }
        let Some(session) = self.app.auth_session() else {
            return;
        };
        let user_id = session.user_id.clone();
        let changed_user = self.pages.home.order_user_id.as_ref() != Some(&user_id);
        if changed_user {
            self.pages.home.app = None;
            self.pages.home.order_user_id = None;
            self.pages.home.revision = 0;
        }
        let Ok((revision, order, shortcuts)) = self.read_home_preferences() else {
            return;
        };
        if !changed_user
            && revision < self.pages.home.revision
            && self.window_owner != window_launch::WindowOwner::Local
        {
            return;
        }
        if changed_user || revision != self.pages.home.revision {
            self.interaction.button_capture = None;
        }
        self.pages.home.order_user_id = Some(user_id);
        self.pages.home.revision = revision;
        self.pages.home.drag = None;
        self.home_action(Event::Preferences { order, shortcuts });
        self.sync_home_viewport();
    }

    pub(in crate::session) fn home_requests_power_menu(&self) -> bool {
        self.home_grid()
            .update(Event::Back)
            .contains(&Effect::PowerMenu)
    }

    pub(in crate::session) fn toggle_home_editing(&mut self) {
        self.home_action(Event::Organize(!self.pages.home.editing()));
        self.pages.home.drag = None;
        self.interaction.button_capture = None;
    }

    pub(in crate::session) fn move_home_entry(&mut self, delta: isize) {
        let source = self.selected_home_entry_index();
        let destination = source
            .saturating_add_signed(delta)
            .min(self.user_home_entries().len().saturating_sub(1));
        let entries = self.user_home_entries();
        if let (Some(item), Some(neighbor)) = (entries.get(source), entries.get(destination)) {
            self.reorder_home_entry(Event::Move {
                id: item.icon_identity().into(),
                target: tundra_sdk::grid::Placement {
                    neighbor: neighbor.icon_identity().into(),
                    after: source < destination,
                },
            });
        }
    }

    fn reorder_home_entry(&mut self, event: Event) {
        let Event::Move { id, .. } = &event else {
            return;
        };
        let id = id.clone();
        let Some(Effect::SaveOrder(order)) = self.home_action(event) else {
            return;
        };
        if self.save_home_preference("order", &order) {
            self.home_action(Event::OrderSaved(order));
            if let Some(Effect::Notice(message)) = self.home_action(Event::Select(id)) {
                self.notify_status(message);
            }
            self.sync_home_viewport();
        }
    }

    fn save_home_preference(&mut self, name: &str, entries: &[String]) -> bool {
        match self.write_home_preference(self.pages.home.revision, name, entries) {
            Ok(revision) => {
                self.pages.home.revision = revision;
                true
            }
            Err(error) => {
                self.notify_alert_with_tone(
                    i18n::msg!(
                        "shell-could-not-save-arg1-error",
                        arg1 = self.home_grid().page().title,
                        error = error.to_string()
                    ),
                    ui::NotificationTone::Error,
                );
                false
            }
        }
    }

    pub(in crate::session) fn set_home_shortcut(&mut self, key: String, show: bool) {
        self.load_home_order();
        let Some(Effect::SaveShortcuts(shortcuts)) = self.home_action(Event::Pin { id: key, show })
        else {
            return;
        };
        if self.save_home_preference("shortcuts", &shortcuts) {
            self.home_action(Event::ShortcutsSaved(shortcuts));
            self.sync_home_viewport();
            self.refresh_hit_map();
        }
    }

    pub(in crate::session) fn open_home_context_menu(&mut self, anchor: CellPosition) {
        let Some(key) = self.home_entry_index_at(anchor).and_then(|index| {
            self.user_home_entries()
                .get(index)
                .map(|entry| entry.icon_identity().to_owned())
        }) else {
            return;
        };
        let grid = self.home_grid();
        if !grid
            .page()
            .item(&key)
            .is_some_and(|entry| entry.actions.remove)
        {
            return;
        }
        let mut menu = ContextMenu::new(
            "home.menu",
            vec![ContextMenuItem::new(
                "remove",
                grid.page().remove.render_current(),
            )],
        );
        menu.open();
        self.pages.home.context_menu = Some((key, menu));
        self.pages.common.active_popup = Some(ShellPopup {
            owner: Some(ShellComponent::Home),
            anchor,
        });
        self.refresh_hit_map();
    }

    pub(in crate::session) fn home_context_menu(
        &self,
        bounds: Rect,
    ) -> Option<(&ContextMenu, Rect)> {
        let popup = self
            .active_popup()
            .filter(|popup| popup.owner == Some(ShellComponent::Home))?;
        let (_, menu) = self.pages.home.context_menu.as_ref()?;
        Some((
            menu,
            menu.preferred_area(popup.anchor.0, popup.anchor.1, bounds),
        ))
    }

    pub(in crate::session) fn handle_home_context_input(&mut self, input: InputEvent) {
        let Some((_, area)) = self.home_context_menu(self.touch_main()) else {
            return;
        };
        let (key, menu) = self
            .pages
            .home
            .context_menu
            .as_mut()
            .expect("open Home menu");
        let event = menu.handle_event(input, area);
        let remove = matches!(event, ComponentEvent::Activated(_)).then(|| key.clone());
        if !menu.open {
            self.pages.home.context_menu = None;
            self.pages.common.active_popup = None;
            self.refresh_hit_map();
        }
        if let Some(key) = remove {
            self.set_home_shortcut(key, false);
        }
    }

    pub(in crate::session) fn begin_home_drag(&mut self, index: usize) {
        if let Some(capture) = &mut self.interaction.button_capture {
            capture.activate_on_release = false;
        }
        let entries = self.user_home_entries();
        if entries.len() > 1 {
            self.pages.home.drag = entries
                .get(index)
                .map(|entry| ui::components::GridDrag::new(entry.icon_identity().into()));
        }
    }

    pub(in crate::session) fn update_home_drag(&mut self, coordinates: CellPosition) {
        let target = self
            .home_content_layout()
            .and_then(|layout| layout.drop_target(coordinates));
        let entries = self.user_home_entries();
        if let Some(drag) = self.pages.home.drag.as_mut() {
            drag.update(target, |index| {
                entries.get(index).map(|entry| entry.icon_identity().into())
            });
        }
    }

    pub(in crate::session) fn drop_home_drag(&mut self, coordinates: CellPosition) {
        let Some(drag) = self.pages.home.drag.take() else {
            return;
        };
        if !self.pages.home.editing() {
            return;
        }
        let target = self
            .home_content_layout()
            .and_then(|layout| layout.drop_target(coordinates));
        let entries = self.user_home_entries();
        if let Some(event) = drag.finish(target, |index| {
            entries.get(index).map(|entry| entry.icon_identity().into())
        }) {
            self.reorder_home_entry(event);
        }
    }
}
