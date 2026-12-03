mod layout;
mod model;
mod render;

pub(crate) use layout::{diagnostic_list_layout, diagnostics_detail_inner};
pub use layout::{
    DiagnosticsContentLayout, DiagnosticsHitTarget, DiagnosticsLayout,
    DiagnosticsRepairDialogLayout, DiagnosticsRowLayout, DiagnosticsScrollbarLayout,
    DiagnosticsTabLayout, diagnostics_content_hit_test, diagnostics_content_layout,
    diagnostics_hit_test, diagnostics_layout, diagnostics_repair_dialog_hit_test,
    diagnostics_repair_dialog_layout,
};
pub use model::{
    DebugDiagnosticsViewModel, DiagnosticsCheckViewModel, DiagnosticsIncidentViewModel,
    DiagnosticsLogViewModel, DiagnosticsRepairDialogViewModel, DiagnosticsRepairItemViewModel,
    DiagnosticsStatus, DiagnosticsTab, DiagnosticsViewModel,
};
pub use render::{
    diagnostics_busy_visible, diagnostics_detail_scroll_metrics, diagnostics_toolbar_buttons,
    diagnostics_toolbar_height, render_diagnostics_overlay, render_diagnostics_page_content,
};
pub(crate) use render::{
    diagnostics_status_tone, render_diagnostics_content, render_diagnostics_footer,
    render_diagnostics_list_panels, render_diagnostics_repair_dialog,
};
