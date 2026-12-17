//! Typed intents emitted by UI routing and shortcut resolution.

use crate::UiId;

/// Focus operations that affect only the current UI session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusIntent {
    Next,
    Previous,
    Set(UiId),
    Restore,
}

/// The host resolves a page-local command ID against the current page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiIntent {
    Command(UiId),
    Focus(FocusIntent),
    OpenOverlay(UiId),
    CloseOverlay,
    Activate(UiId),
    Hit(UiId),
    LayoutChanged { width: u16, height: u16 },
    Redraw,
}
