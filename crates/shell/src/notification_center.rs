use crate::{InputKey, InputModifiers, InputPhase, KeyInput, ShellComponent};
use i18n::LocalizedText;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tundra_sdk::{Command, Role, Shortcut};

pub trait NotificationTarget {
    fn destructive(&self) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationButton<C> {
    pub command: Command,
    pub shortcut: Option<InputKey>,
    pub cancel: bool,
    follow_up: Option<C>,
}

impl<C> NotificationButton<C> {
    pub fn new(id: impl Into<String>, label: impl Into<LocalizedText>) -> Self {
        Self {
            command: Command::new(id, label),
            shortcut: None,
            cancel: false,
            follow_up: None,
        }
    }

    pub fn bind(command: Command, reply: C) -> Self {
        let shortcut = command.shortcut.map(|key| match key {
            Shortcut::Letter(key) => InputKey::Char(key),
            Shortcut::Function(key) => InputKey::F(key),
        });
        Self {
            command,
            shortcut,
            cancel: false,
            follow_up: Some(reply),
        }
    }

    pub fn with_shortcut(mut self, shortcut: InputKey) -> Self {
        self.command.shortcut = match shortcut {
            InputKey::Char(key) => Some(Shortcut::Letter(key)),
            InputKey::F(key) => Some(Shortcut::Function(key)),
            _ => None,
        };
        self.shortcut = Some(shortcut);
        self
    }

    pub fn cancel(mut self) -> Self {
        self.cancel = true;
        self
    }

    pub fn with_follow_up(mut self, command: C) -> Self
    where
        C: NotificationTarget,
    {
        self.command.role = if command.destructive() {
            Role::Danger
        } else {
            Role::Normal
        };
        self.follow_up = Some(command);
        self
    }

    fn shortcut_label(&self) -> Option<String> {
        self.shortcut.as_ref().map(InputKey::label)
    }

    fn matches_shortcut(&self, input: &KeyInput) -> bool {
        if input.phase != InputPhase::Press || input.has_non_shift_modifier() {
            return false;
        }
        if input.modifiers.shift
            && !matches!(
                input.key,
                InputKey::Char(character) if character.is_ascii_alphabetic()
            )
        {
            return false;
        }
        match (&self.shortcut, &input.key) {
            (Some(InputKey::Char(expected)), InputKey::Char(actual)) => {
                expected.eq_ignore_ascii_case(actual)
            }
            (Some(expected), actual) => expected == actual,
            _ => false,
        }
    }

    fn to_app_action(&self, selected: bool) -> session_core::NotificationAction {
        session_core::NotificationAction::new(&self.command.id, self.command.label.clone())
            .selected(selected)
            .with_cancel(self.cancel)
    }
}

trait AppNotificationActionExt {
    fn with_cancel(self, cancel: bool) -> Self;
}

impl AppNotificationActionExt for session_core::NotificationAction {
    fn with_cancel(self, cancel: bool) -> Self {
        if cancel { self.cancel() } else { self }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModalNotification<C> {
    pub id: u64,
    pub key: Option<String>,
    pub level: ui::NotificationLevel,
    pub tone: ui::NotificationTone,
    pub component: ShellComponent,
    pub title: LocalizedText,
    pub message: LocalizedText,
    pub actions: Vec<NotificationButton<C>>,
    selected_action: usize,
    pub(crate) session_scope: bool,
    reports_problem: bool,
}

impl<C> ModalNotification<C> {
    pub fn modal(
        title: impl Into<LocalizedText>,
        message: impl Into<LocalizedText>,
        tone: ui::NotificationTone,
        mut actions: Vec<NotificationButton<C>>,
    ) -> Self {
        actions.retain(|button| button.command.disabled.is_none());
        if actions.is_empty() {
            actions.push(
                NotificationButton::new("ok", i18n::msg!("notifications-action-ok")).cancel(),
            );
        }
        let selected_action = if actions
            .first()
            .is_some_and(|button| button.command.role == Role::Danger)
        {
            actions
                .iter()
                .position(|button| button.cancel && button.command.role != Role::Danger)
                .or_else(|| {
                    actions
                        .iter()
                        .position(|button| button.command.role != Role::Danger)
                })
                .unwrap_or_else(|| {
                    let mut id = String::from("cancel");
                    while actions.iter().any(|button| button.command.id == id) {
                        id.push('_');
                    }
                    actions.push(NotificationButton::new(id, i18n::msg!("shell-cancel")).cancel());
                    actions.len() - 1
                })
        } else {
            0
        };
        Self {
            id: 0,
            key: None,
            level: ui::NotificationLevel::Modal,
            tone,
            component: ShellComponent::NotificationDialog,
            title: title.into(),
            message: message.into(),
            actions,
            selected_action,
            session_scope: false,
            reports_problem: false,
        }
    }

    pub(crate) fn map_replies(&mut self, map: impl Fn(C) -> C) {
        for action in &mut self.actions {
            action.follow_up = action.follow_up.take().map(&map);
        }
    }

    pub fn reporting_problem(mut self) -> Self {
        self.reports_problem = true;
        self
    }

    pub fn for_session(mut self) -> Self {
        self.session_scope = true;
        self
    }

    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn with_component(mut self, component: ShellComponent) -> Self {
        self.component = component;
        self
    }

    pub fn with_cancel_default(mut self) -> Self {
        if let Some(index) = self
            .actions
            .iter()
            .position(|action| action.cancel && action.command.role != Role::Danger)
        {
            self.selected_action = index;
        }
        self
    }

    #[cfg(test)]
    pub(crate) fn with_selected_action(mut self, index: usize) -> Self {
        self.selected_action = index.min(self.actions.len().saturating_sub(1));
        self
    }

    pub(crate) fn to_app_notification(&self) -> session_core::Notification {
        let mut notification = session_core::Notification::modal(
            self.title.clone(),
            self.message.clone(),
            self.tone,
            self.actions
                .iter()
                .enumerate()
                .map(|(index, action)| action.to_app_action(index == self.selected_action))
                .collect(),
        );
        notification.reports_problem = self.reports_problem;
        match &self.key {
            Some(key) => notification.with_key(key),
            None => notification,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellNotificationResponse {
    pub notification_id: u64,
    pub action_id: String,
}

impl From<session_core::NotificationResponse> for ShellNotificationResponse {
    fn from(response: session_core::NotificationResponse) -> Self {
        Self {
            notification_id: response.notification_id,
            action_id: response.action_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NotificationBinding<C> {
    component: ShellComponent,
    actions: Vec<NotificationButton<C>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModalBindings<C> {
    modals: HashMap<u64, NotificationBinding<C>>,
}

impl<C> Default for ModalBindings<C> {
    fn default() -> Self {
        Self {
            modals: HashMap::new(),
        }
    }
}

impl<C> ModalBindings<C> {
    pub(crate) fn bind(&mut self, id: u64, notification: &ModalNotification<C>)
    where
        C: Clone,
    {
        self.modals.insert(
            id,
            NotificationBinding {
                component: notification.component,
                actions: notification.actions.clone(),
            },
        );
    }

    pub(crate) fn prune(&mut self, center: &session_core::NotificationCenter) {
        self.modals.retain(|id, _| center.contains_modal_id(*id));
    }

    pub(crate) fn active_component(
        &self,
        center: &session_core::NotificationCenter,
    ) -> Option<ShellComponent> {
        let id = center.active_modal_id()?;
        Some(
            self.modals
                .get(&id)
                .map(|binding| binding.component)
                .unwrap_or(ShellComponent::NotificationDialog),
        )
    }

    pub(crate) fn active_view_model(
        &self,
        center: &session_core::NotificationCenter,
    ) -> Option<ui::NotificationViewModel> {
        let modal = center.active_modal()?;
        let binding = self.modals.get(&modal.id);
        Some(ui::NotificationViewModel::new(
            modal.id.to_string(),
            modal.level,
            modal.tone,
            modal.title.render_current(),
            modal.message.render_current(),
            modal
                .actions
                .iter()
                .map(|action| {
                    let mut view = ui::NotificationActionViewModel::new(
                        &action.id,
                        action.label.render_current(),
                    );
                    if let Some(bound) = binding.and_then(|binding| {
                        binding
                            .actions
                            .iter()
                            .find(|bound| bound.command.id == action.id)
                    }) {
                        view.shortcut = bound.shortcut_label();
                        view.danger = bound.command.role == Role::Danger;
                    }
                    view.selected(action.selected).cancel(action.cancel)
                })
                .collect(),
        ))
    }

    pub(crate) fn action_index_for_input(
        &self,
        center: &session_core::NotificationCenter,
        input: &KeyInput,
    ) -> Option<usize> {
        let modal = center.active_modal()?;
        let binding = self.modals.get(&modal.id)?;
        modal.actions.iter().position(|action| {
            binding
                .actions
                .iter()
                .find(|bound| bound.command.id == action.id)
                .is_some_and(|bound| bound.matches_shortcut(input))
        })
    }

    pub(crate) fn take_follow_up(
        &mut self,
        response: &session_core::NotificationResponse,
    ) -> Option<C> {
        let binding = self.modals.get_mut(&response.notification_id)?;
        let index = binding
            .actions
            .iter()
            .position(|button| button.command.id == response.action_id)?;
        let follow_up = binding.actions.swap_remove(index).follow_up;
        self.modals.remove(&response.notification_id);
        follow_up
    }
}

/// A standalone center uses the same typed bindings as the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundNotificationCenter<C> {
    core: session_core::NotificationCenter,
    bindings: ModalBindings<C>,
}

impl<C: Clone> BoundNotificationCenter<C> {
    pub fn new(status: impl Into<LocalizedText>) -> Self {
        Self {
            core: session_core::NotificationCenter::new(status),
            bindings: ModalBindings::default(),
        }
    }

    pub fn notify_status(&mut self, message: impl Into<LocalizedText>) {
        self.core.notify_status(message);
    }
    pub fn notify_toast(&mut self, message: impl Into<LocalizedText>) {
        self.core.notify_toast(message);
    }
    #[cfg(test)]
    pub(crate) fn notify_toast_at(&mut self, message: impl Into<LocalizedText>, now: Instant) {
        self.core.notify_toast_at(message, now);
    }
    pub fn notify_alert(&mut self, message: impl Into<LocalizedText>, tone: ui::NotificationTone) {
        self.core.notify_alert(message, tone);
    }
    pub fn notify_alert_with_key(
        &mut self,
        key: impl Into<String>,
        message: impl Into<LocalizedText>,
        tone: ui::NotificationTone,
    ) {
        self.core.notify_alert_with_key(key, message, tone);
    }
    pub fn resolve_alert(&mut self, key: &str) {
        self.core.resolve_alert(key);
    }
    pub fn clear_alert(&mut self) {
        self.core.clear_alerts();
    }
    pub fn clear_toast(&mut self) {
        self.core.clear_toast();
    }
    pub fn tick(&mut self) {
        self.core.tick();
    }
    pub fn expire(&mut self, now: Instant) {
        self.core.expire(now);
    }
    pub fn poll_timeout(&self, now: Instant, maximum: Duration) -> Duration {
        self.core.poll_timeout(now, maximum)
    }
    pub fn push_modal(&mut self, notification: ModalNotification<C>) -> u64 {
        let id = self.core.push_modal(notification.to_app_notification());
        self.bindings.bind(id, &notification);
        id
    }
    pub fn push_critical_modal(&mut self, notification: ModalNotification<C>) -> u64 {
        let id = self
            .core
            .push_critical_modal(notification.to_app_notification());
        self.bindings.bind(id, &notification);
        id
    }
    pub fn dismiss_modal_by_key(&mut self, key: &str) {
        self.core.dismiss_modal_by_key(key);
        self.bindings.prune(&self.core);
    }
    pub fn has_active_modal(&self) -> bool {
        self.core.active_modal().is_some()
    }
    pub fn active_modal_component(&self) -> Option<ShellComponent> {
        self.bindings.active_component(&self.core)
    }
    pub fn active_modal_view_model(&self) -> Option<ui::NotificationViewModel> {
        self.bindings.active_view_model(&self.core)
    }
    pub fn active_modal_action_count(&self) -> usize {
        self.core.active_modal_action_count()
    }
    pub fn select_next_action(&mut self) {
        self.core.select_next_action();
    }
    pub fn select_previous_action(&mut self) {
        self.core.select_previous_action();
    }
    pub fn action_index_for_key(&self, key: &InputKey) -> Option<usize> {
        let input = KeyInput::with_phase(key.clone(), InputModifiers::none(), InputPhase::Press);
        self.action_index_for_input(&input)
    }
    pub fn action_index_for_input(&self, input: &KeyInput) -> Option<usize> {
        self.bindings.action_index_for_input(&self.core, input)
    }
    pub fn select_action(&mut self, index: usize) {
        self.core.select_action(index);
    }
    pub fn active_modal_id(&self) -> Option<u64> {
        self.core.active_modal_id()
    }
    pub fn cancel_action_index(&self) -> Option<usize> {
        self.core.cancel_action_index()
    }
    pub fn explicit_cancel_action_index(&self) -> Option<usize> {
        self.core.explicit_cancel_action_index()
    }
    pub fn dismiss_active_modal_without_response(&mut self) -> bool {
        let dismissed = self.core.dismiss_active_modal_without_response();
        self.bindings.prune(&self.core);
        dismissed
    }
    pub fn activate_selected_action(&mut self) -> Option<C> {
        let response = self.core.activate_selected_action()?;
        self.bindings.take_follow_up(&response)
    }
    pub fn activate_action(&mut self, index: usize) -> Option<C> {
        let response = self.core.activate_action(index)?;
        self.bindings.take_follow_up(&response)
    }
    pub fn take_response(&mut self) -> Option<ShellNotificationResponse> {
        self.core.take_response().map(Into::into)
    }
    pub fn response_count(&self) -> usize {
        self.core.response_count()
    }
    pub fn status_text(&self) -> &LocalizedText {
        self.core.status()
    }
    /// Render on demand using the current presentation's scoped locale snapshot.
    pub fn status(&self) -> String {
        self.status_text().render_current()
    }
    pub fn toast_text(&self) -> Option<&LocalizedText> {
        self.core.toast()
    }
    pub fn toast(&self) -> Option<String> {
        self.toast_text().map(LocalizedText::render_current)
    }
    pub fn alert_text(&self) -> Option<&LocalizedText> {
        self.core.alert()
    }
    pub fn alert(&self) -> Option<String> {
        self.alert_text().map(LocalizedText::render_current)
    }
    pub fn alert_tone(&self) -> Option<ui::NotificationTone> {
        self.core.alert_tone()
    }
}

#[cfg(test)]
#[path = "../tests/unit/notification_center/tests.rs"]
mod tests;
