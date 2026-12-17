mod content;
pub use content::{ContentArea, ScreenContent, WorkspaceSurface};
mod geometry;
pub use geometry::TemplateLayout;
mod guide;
pub use guide::{first_run_guide_close, render_first_run_guide};
mod layout;
mod model;
mod render;

pub use layout::{
    MIN_SHELL_TERMINAL_HEIGHT, MIN_SHELL_TERMINAL_WIDTH, ShellFrameLayout, ShellLayout,
    command_line_terminal_area, command_line_terminal_area_in, compute_shell_layout,
};
pub(crate) use layout::{centered_rect, inset_rect, line_in_rect, rect_contains, usize_to_u16};
pub use model::{
    ExitConfirmViewModel, ShellChromeViewModel, StatusViewModel, TimeSyncDialogViewModel,
};
pub(crate) use render::fit_cell;
pub use render::{render_compact_home, render_shell_chrome, render_shell_chrome_with_status_focus};
pub use render::{
    render_exit_confirmation, render_exit_confirmation_contextual, render_time_sync_failure_dialog,
    render_time_sync_failure_dialog_contextual,
};
