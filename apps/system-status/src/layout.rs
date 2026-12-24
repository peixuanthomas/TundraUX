use tundra_sdk::dashboard::{
    DashboardProfile, Metric, PlacementChange, SystemStatusDashboardConfig as Config,
    SystemStatusWidgetSize as Size,
};
use tundra_sdk::{Text, msg};

pub(super) const SIZES: &[Size] = &[Size::Small, Size::Wide, Size::Large];

pub fn detail_denied(metric: Metric) -> Text {
    match metric {
        Metric::Storage | Metric::Network | Metric::TopProcesses => {
            msg!("app-system-status-permission").into()
        }
        _ => msg!("app-system-status-details-unavailable").into(),
    }
}

pub fn disabled_reason(
    dashboard: &Config,
    metric: Metric,
    authorized: bool,
    thermal: Option<&str>,
    batteries: Option<&str>,
) -> Option<Text> {
    if dashboard.widgets.contains(&metric) {
        return Some(msg!("app-system-status-already-added").into());
    }
    if !authorized {
        return Some(msg!("app-system-status-permission").into());
    }
    match metric {
        Metric::Temperature => thermal,
        Metric::Battery => batteries,
        _ => None,
    }
    .map(|reason| reason.to_owned().into())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Draft {
    pub baseline: Config,
    pub current: Config,
    pub revision: Option<u64>,
    pub confirm_discard: bool,
    pub saving: Option<Config>,
}

impl Draft {
    pub fn new(revision: Option<u64>, dashboard: Config) -> Self {
        Self {
            baseline: dashboard.clone(),
            current: dashboard,
            revision,
            confirm_discard: false,
            saving: None,
        }
    }

    pub fn arrange(&mut self, profile: DashboardProfile, metric: Metric, change: PlacementChange) {
        let config = &mut self.current;
        let Some(item) = config.placement(profile, metric) else {
            return;
        };
        match change {
            PlacementChange::CycleSize => {
                let next = SIZES
                    .iter()
                    .position(|&size| size == item.size)
                    .map_or(0, |index| (index + 1) % SIZES.len());
                config.resize_widget(profile, metric, SIZES[next]);
            }
            PlacementChange::Resize(size) => {
                if SIZES.contains(&size) {
                    config.resize_widget(profile, metric, size);
                }
            }
            PlacementChange::MoveBy { columns, rows } => {
                let column = i16::from(item.column)
                    .saturating_add(columns)
                    .clamp(0, i16::from(profile.columns())) as u8;
                let row = item.row.saturating_add_signed(rows);
                config.move_widget(profile, metric, column, row);
            }
            PlacementChange::Drag {
                mut origin,
                column,
                row,
            } => {
                // Starting from the grab point restores displaced cards when the drag reverses.
                if origin.widgets == config.widgets
                    && origin.move_widget(profile, metric, column, row)
                {
                    *config = origin;
                }
            }
        }
    }

    pub fn dirty(&self) -> bool {
        self.current != self.baseline
    }

    pub fn can_save(&self) -> bool {
        self.saving.is_none() && !self.confirm_discard && self.dirty()
    }
}

pub const RULES: tundra_sdk::dashboard::LayoutRules = tundra_sdk::dashboard::LayoutRules {
    discard_confirmation: || {
        (
            msg!("app-system-status-discard-changes").into(),
            msg!("app-system-status-discard-message").into(),
        )
    },
    detail_denied,
    disabled_reason,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_explains_duplicates_and_only_blocks_the_missing_sensor() {
        crate::RESOURCES
            .with_language("en-US", || {
                let dashboard = Config::default();
                let disabled =
                    |metric| disabled_reason(&dashboard, metric, true, Some("No sensor"), None);
                assert_eq!(
                    disabled(Metric::Cpu).unwrap().render_current(),
                    "Already added"
                );
                assert_eq!(
                    disabled(Metric::Temperature).unwrap().render_current(),
                    "No sensor"
                );
                assert!(disabled(Metric::Battery).is_none());
                assert!(disabled_reason(&dashboard, Metric::Battery, false, None, None).is_some());
            })
            .unwrap();
    }
}
