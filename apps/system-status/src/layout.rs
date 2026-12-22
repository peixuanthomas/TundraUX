use tundra_sdk::dashboard::{
    DashboardProfile, Metric, PlacementChange, SystemStatusDashboardConfig as Config,
};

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

    pub fn dirty(&self) -> bool {
        self.current != self.baseline
    }

    pub fn can_save(&self) -> bool {
        self.saving.is_none() && !self.confirm_discard && self.dirty()
    }

    pub fn arrange(&mut self, profile: DashboardProfile, metric: Metric, change: PlacementChange) {
        let Some(item) = self.current.placement(profile, metric) else {
            return;
        };
        match change {
            PlacementChange::CycleSize => {
                self.current
                    .resize_widget(profile, metric, item.size.cycle());
            }
            PlacementChange::Resize(size) => {
                if size != item.size {
                    self.current.resize_widget(profile, metric, size);
                }
            }
            PlacementChange::MoveBy { columns, rows } => {
                let column = i16::from(item.column)
                    .saturating_add(columns)
                    .clamp(0, i16::from(profile.columns() - item.size.columns()))
                    as u8;
                let row = item.row.saturating_add_signed(rows);
                if (column, row) != (item.column, item.row) {
                    self.current.move_widget(profile, metric, column, row);
                }
            }
            PlacementChange::Drag {
                mut origin,
                column,
                row,
            } => {
                // Recompute collisions from the grab point so moving back restores displaced cards.
                if origin.widgets == self.current.widgets
                    && let Some(start) = origin.placement(profile, metric)
                {
                    if (column, row) != (start.column, start.row) {
                        origin.move_widget(profile, metric, column, row);
                    }
                    self.current = origin;
                }
            }
        }
    }
}
