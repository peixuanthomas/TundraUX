//! Reusable component primitives.
//!
//! Interaction contracts shared by all components:
//! - The app/router owns focus order, global shortcuts, and shortcut conflict detection.
//! - Crossterm events are normalized into [`InputEvent`] before components see them.
//! - Component ids are stable across frames and are used by the router for focus and actions.
//! - Hit testing always receives the current render area, so resize handling stays external.

mod big_text;
mod busy_indicator;
mod button;
mod command_palette;
mod command_status;
mod context_menu;
mod data_table;
mod dialog;
mod empty_state;
mod form_dialog;
mod foundation;
mod grid;
mod grid_reorder;
mod list;
mod metric_card;
mod nav_rail;
mod page_action_bar;
mod picker;
mod progress_gauge;
mod rainbow_text;
mod roll_text;
mod scrollbar;
mod selection_list;
pub use selection_list::{
    SelectionList, SelectionListItem, selection_matches, selection_search_areas,
};
mod shortcuts;
mod sidebar_workspace;
mod skeleton;
mod surface;
mod tabs;
mod text_clipboard;
mod text_input;
mod toast;
mod update_activity;

pub use busy_indicator::BusyIndicator;
pub use button::{Button, ButtonEmphasis, ButtonFrame, ButtonRegion, fill_button_gaps};
pub use command_palette::{CommandPalette, CommandPaletteCommand};
pub use command_status::{CommandStatus, CommandStatusSpan};
pub use context_menu::{ContextMenu, ContextMenuItem};
pub use data_table::DataTable;
pub use dialog::{Dialog, DialogAction, DialogLayout};
pub use empty_state::EmptyState;
pub use form_dialog::{
    FormAction, FormButton, FormChoices, FormControl, FormDialog, FormEvent, FormField,
    FormInteraction, FormLayout, FormScrollTarget, form_choice_id, form_control_id, form_field_id,
    form_field_input_area, form_number_buttons, form_permission_cells, form_permission_id,
};
pub use foundation::{
    ComponentEvent, ComponentId, ComponentState, ComponentTone, InputEvent, Key, KeyInput,
    KeyModifiers, MouseButton, MouseInput, MouseKind, contains_point,
};
pub(crate) use grid::GridDensity;
pub use grid::{GridItemLayout, GridLayout};
pub use grid_reorder::{GridDrag, GridDropSide, GridDropTarget};
pub(crate) use grid_reorder::{grid_drag_label, grid_drop_target, render_grid_drop_indicator};
pub use list::{
    List, ListItem, ListNavigation, ListPointerSelection, ListRangeAnchor, ListViewport,
};
pub use metric_card::MetricCard;
pub use nav_rail::{NavRail, NavRailItem};
pub use page_action_bar::{
    PageAction, PageActionBar, PageActionBarLayout, PageActionHit, PageActionLayout,
    PageActionStatus,
};
pub use picker::Picker;
pub use progress_gauge::ProgressGauge;
pub(crate) use progress_gauge::{render_media_slider, seek_position, slider_ratio, timeline};
pub use rainbow_text::RainbowText;
pub use roll_text::RollText;
pub use scrollbar::{Scrollbar, ScrollbarLayout, ScrollbarOrientation};
pub use shortcuts::AppShortcut;
pub use sidebar_workspace::{DetailPane, SidebarWorkspaceLayout, WorkspaceFocus};
pub use skeleton::Skeleton;
pub use surface::{Panel, Surface};
pub use tabs::{TabItem, Tabs};
pub use text_clipboard::{
    TextClipboard, TextClipboardAction, read_text_clipboard, with_text_clipboard,
};
pub use text_input::{TextEditState, TextInput};
pub use update_activity::{UpdateActivity, UpdateActivityViewModel, UpdateMeterViewModel};
/// Glacier name for the established editable text component.
pub type TextField = TextInput;
pub use toast::{Toast, ToastTone};

pub(crate) use big_text::{BigText, heading_size_ratio};
pub use big_text::{WorkspaceHeadingCapture, render_workspace_headings};
pub use foundation::wrapped_lines;
pub(crate) use foundation::{
    byte_index_for_char, char_count, clamp_index, clipped_line, inner_area, right_track, row_style,
    terminal_width, text_area_with_scrollbar, tone_color, truncate_to_terminal_width,
    visible_scrolled_rect,
};
