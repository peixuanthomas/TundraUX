//! Normalized, framework-level input events.
//!
//! This is the single input model shared by UI routing and reusable components.

use std::fmt;

pub use terminal_types::{
    InputEvent, InputPhase, Key, KeyCode, KeyEvent, KeyEventState, KeyInput, KeyModifiers,
    KeyStroke, MediaKey, ModifierKey, MouseAction, MouseButton, MouseEvent, MouseEventKind,
    MouseInput, MouseKind, Point, ScrollDirection,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UiId(String);

impl UiId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl From<&str> for UiId {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for UiId {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl fmt::Display for UiId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoutedTarget {
    Global,
    Focused(UiId),
    Hit(UiId),
    ModalBackdrop { modal: UiId },
    Unmatched,
}

pub type RouteTarget = RoutedTarget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutedEvent {
    pub event: InputEvent,
    pub target: RoutedTarget,
}

impl RoutedEvent {
    pub fn new(event: InputEvent, target: RoutedTarget) -> Self {
        Self { event, target }
    }

    pub fn global(event: InputEvent) -> Self {
        Self::new(event, RoutedTarget::Global)
    }

    pub fn focused(event: InputEvent, target: impl Into<UiId>) -> Self {
        Self::new(event, RoutedTarget::Focused(target.into()))
    }

    pub fn hit(event: InputEvent, target: impl Into<UiId>) -> Self {
        Self::new(event, RoutedTarget::Hit(target.into()))
    }

    pub fn modal_backdrop(event: InputEvent, modal: impl Into<UiId>) -> Self {
        Self::new(
            event,
            RoutedTarget::ModalBackdrop {
                modal: modal.into(),
            },
        )
    }

    pub fn unmatched(event: InputEvent) -> Self {
        Self::new(event, RoutedTarget::Unmatched)
    }
}
