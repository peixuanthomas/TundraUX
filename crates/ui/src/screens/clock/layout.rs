use crate::components::{ListNavigation, ListViewport};
use ratatui::layout::Rect;

use super::model::{ClockEntryViewModel, ClockViewModel};

const CLOCK_ANALOG_MIN_WIDTH: u16 = 76;
const CLOCK_ANALOG_MIN_HEIGHT: u16 = 18;
const CLOCK_PANEL_MIN_WIDTH: u16 = 28;
const CLOCK_PANEL_MAX_WIDTH: u16 = 34;
const CLOCK_COLUMN_GAP: u16 = 1;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockPageMode {
    Analog,
    DigitalOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockEntryKind {
    Alarm,
    Countdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockEntryRowLayout {
    pub id: u64,
    pub kind: ClockEntryKind,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockCreateDialogLayout {
    pub main: Rect,
    pub dialog: Rect,
    pub prompt: Rect,
    pub input: Rect,
    pub labels: [Rect; 3],
    pub increments: [Rect; 3],
    pub values: [Rect; 3],
    pub decrements: [Rect; 3],
    pub error: Rect,
    pub create_alarm: Rect,
    pub create_countdown: Rect,
    pub cancel: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockPageLayout {
    pub mode: ClockPageMode,
    /// Outer area of the clock block.
    pub clock: Rect,
    /// ASCII face canvas; absent in the narrow digital-only layout.
    pub analog: Option<Rect>,
    /// Exact date and digital-time content area.
    pub digital: Rect,
    /// Outer area of the alarms and countdowns block.
    pub panel: Rect,
    pub new_button: Rect,
    pub manage_button: Rect,
    pub help: Rect,
    pub action_bar: crate::components::PageActionBarLayout,
    pub scrollbar: Option<Rect>,
    pub alarms_heading: Rect,
    pub countdowns_heading: Rect,
    pub entry_rows: Vec<ClockEntryRowLayout>,
    /// Effective offset into alarms followed by countdowns.
    pub entry_window_start: usize,
    pub entry_capacity: usize,
    pub create_dialog: Option<ClockCreateDialogLayout>,
    pub(super) create_form: Option<Box<crate::components::FormLayout>>,
}

impl ClockPageLayout {
    pub fn entry_at(&self, point: (u16, u16), selected: Option<u64>) -> Option<u64> {
        if self.manage_button.contains(point.into()) {
            return selected;
        }
        self.entry_rows
            .iter()
            .find(|row| row.area.contains(point.into()))
            .map(|row| row.id)
    }

    /// Move in the displayed order, or reveal an ID after a service update or sort.
    pub fn navigate(
        &self,
        model: &ClockViewModel,
        selected: Option<u64>,
        movement: Option<ListNavigation>,
    ) -> Option<(u64, usize)> {
        let len = model.alarms.len() + model.countdowns.len();
        let current = flattened_clock_entries(model)
            .position(|(_, entry)| Some(entry.id) == selected)
            .unwrap_or(0);
        let index = movement.map_or(current, |nav| nav.index(current, len, self.entry_capacity));
        let (_, entry) = flattened_clock_entries(model).nth(index)?;
        let viewport = ListViewport::new(len, self.entry_capacity, self.entry_window_start);
        Some((entry.id, viewport.reveal(index).start()))
    }
}

/// Computes every interactive rectangle used by the Clock page.
///
/// Callers should pass the `main` rectangle from [`compute_shell_layout`]. The
/// renderer and input routing can then share this value without duplicating
/// geometry or visible-entry window calculations.
pub fn clock_page_layout(main: Rect, model: &ClockViewModel) -> ClockPageLayout {
    let mode = if main.width >= CLOCK_ANALOG_MIN_WIDTH && main.height >= CLOCK_ANALOG_MIN_HEIGHT {
        ClockPageMode::Analog
    } else {
        ClockPageMode::DigitalOnly
    };

    let (clock, analog, digital, panel) = match mode {
        ClockPageMode::Analog => {
            let panel_width = (main.width / 3)
                .clamp(CLOCK_PANEL_MIN_WIDTH, CLOCK_PANEL_MAX_WIDTH)
                .min(main.width.saturating_sub(CLOCK_COLUMN_GAP));
            let clock_width = main
                .width
                .saturating_sub(panel_width)
                .saturating_sub(CLOCK_COLUMN_GAP);
            let clock = Rect::new(main.x, main.y, clock_width, main.height);
            let panel = Rect::new(
                main.x
                    .saturating_add(clock_width)
                    .saturating_add(CLOCK_COLUMN_GAP),
                main.y,
                panel_width,
                main.height,
            );
            let digital_height = 2.min(clock.height);
            let digital = Rect::new(
                clock.x,
                clock
                    .y
                    .saturating_add(clock.height.saturating_sub(digital_height)),
                clock.width,
                digital_height,
            );
            let face_height = clock
                .height
                .saturating_sub(digital_height)
                .saturating_sub(1);
            let analog = (clock.width > 0 && face_height > 0).then_some(Rect::new(
                clock.x,
                clock.y,
                clock.width,
                face_height,
            ));
            (clock, analog, digital, panel)
        }
        ClockPageMode::DigitalOnly => {
            if main.width < 50 {
                let clock = Rect::new(main.x, main.y, main.width, main.height.min(3));
                let panel = Rect::new(
                    main.x,
                    clock.bottom(),
                    main.width,
                    main.height.saturating_sub(clock.height),
                );
                (clock, None, clock, panel)
            } else {
                let panel_width = (main.width / 2)
                    .clamp(CLOCK_PANEL_MIN_WIDTH, CLOCK_PANEL_MAX_WIDTH)
                    .min(main.width.saturating_sub(17));
                let clock_width = main
                    .width
                    .saturating_sub(panel_width)
                    .saturating_sub(CLOCK_COLUMN_GAP);
                let clock = Rect::new(main.x, main.y, clock_width, main.height);
                let panel = Rect::new(
                    main.x
                        .saturating_add(clock_width)
                        .saturating_add(CLOCK_COLUMN_GAP),
                    main.y,
                    panel_width,
                    main.height,
                );
                (clock, None, clock, panel)
            }
        }
    };

    let mut panel_inner = panel;
    let bar = clock_action_bar(model);
    let bar_height = bar.height(panel_inner.width).min(panel_inner.height);
    let action_bar = bar.layout(Rect::new(
        panel_inner.x,
        panel_inner.bottom().saturating_sub(bar_height),
        panel_inner.width,
        bar_height,
    ));
    let action_rect = |id: &str| {
        action_bar
            .actions
            .iter()
            .find(|action| action.id.as_str() == id)
            .map_or(Rect::default(), |action| action.area)
    };
    let new_button = action_rect("new");
    let manage_button = action_rect("manage");
    panel_inner.height = panel_inner.height.saturating_sub(bar_height);
    let entry_capacity = usize::from(panel_inner.height.saturating_sub(2));
    let scrollbar = (model.alarms.len().saturating_add(model.countdowns.len()) > entry_capacity
        && entry_capacity > 0
        && panel_inner.width > 1)
        .then(|| {
            Rect::new(
                panel_inner.right() - 1,
                panel_inner.y,
                1,
                panel_inner.height,
            )
        });
    panel_inner.width = panel_inner
        .width
        .saturating_sub(u16::from(scrollbar.is_some()) * 2);
    let help = Rect::default();
    let total_entries = model.alarms.len().saturating_add(model.countdowns.len());
    let viewport = ListViewport::new(total_entries, entry_capacity, model.entry_window_start);
    let entry_window_start = viewport.start();
    let visible = flattened_clock_entries(model)
        .skip(entry_window_start)
        .take(entry_capacity)
        .collect::<Vec<_>>();
    let visible_alarm_count = visible
        .iter()
        .filter(|(kind, _)| *kind == ClockEntryKind::Alarm)
        .count();

    let alarms_heading = line_in_rect(panel_inner, panel_inner.y);
    let alarm_rows_y = alarms_heading.y.saturating_add(alarms_heading.height);
    let countdowns_heading = line_in_rect(
        panel_inner,
        alarm_rows_y.saturating_add(usize_to_u16(visible_alarm_count)),
    );
    let countdown_rows_y = countdowns_heading
        .y
        .saturating_add(countdowns_heading.height);
    let mut alarm_row = 0_u16;
    let mut countdown_row = 0_u16;
    let entry_rows = visible
        .into_iter()
        .filter_map(|(kind, entry)| {
            let y = match kind {
                ClockEntryKind::Alarm => {
                    let y = alarm_rows_y.saturating_add(alarm_row);
                    alarm_row = alarm_row.saturating_add(1);
                    y
                }
                ClockEntryKind::Countdown => {
                    let y = countdown_rows_y.saturating_add(countdown_row);
                    countdown_row = countdown_row.saturating_add(1);
                    y
                }
            };
            let area = line_in_rect(panel_inner, y);
            (area.width > 0 && area.height > 0).then_some(ClockEntryRowLayout {
                id: entry.id,
                kind,
                area,
            })
        })
        .collect();

    let (create_dialog, create_form) = model
        .create_dialog
        .as_ref()
        .filter(|_| !model.is_read_only())
        .map(|dialog| clock_create_dialog_layout(main, dialog))
        .unzip();
    ClockPageLayout {
        mode,
        clock,
        analog,
        digital,
        panel,
        new_button,
        manage_button,
        help,
        action_bar,
        scrollbar,
        alarms_heading,
        countdowns_heading,
        entry_rows,
        entry_window_start,
        entry_capacity,
        create_dialog,
        create_form,
    }
}

fn flattened_clock_entries(
    model: &ClockViewModel,
) -> impl Iterator<Item = (ClockEntryKind, &ClockEntryViewModel)> {
    model
        .alarms
        .iter()
        .map(|entry| (ClockEntryKind::Alarm, entry))
        .chain(
            model
                .countdowns
                .iter()
                .map(|entry| (ClockEntryKind::Countdown, entry)),
        )
}

pub(super) fn clock_create_dialog_layout(
    area: Rect,
    model: &super::model::ClockCreateDialogViewModel,
) -> (ClockCreateDialogLayout, Box<crate::components::FormLayout>) {
    let form = model.dialog();
    let layout = form.layout(area);
    let values = std::array::from_fn(|index| {
        crate::management_field_input_area(&layout, index, &form.fields[index])
    });
    let labels = std::array::from_fn(|index| {
        layout
            .fields
            .iter()
            .find(|(field, _)| *field == index)
            .map_or(Rect::default(), |(_, area)| *area)
    });
    let increments = std::array::from_fn(|index| {
        crate::management_number_buttons(&layout, index, &form.fields[index])[1]
    });
    let decrements = std::array::from_fn(|index| {
        crate::management_number_buttons(&layout, index, &form.fields[index])[0]
    });
    let dialog = ClockCreateDialogLayout {
        main: area,
        dialog: layout.form,
        prompt: layout.message,
        input: layout.fields_area,
        labels,
        increments,
        values,
        decrements,
        error: layout.message,
        create_alarm: layout.submit,
        create_countdown: layout
            .form_buttons
            .iter()
            .find(|(index, _)| *index == 1)
            .map_or(Rect::default(), |(_, area)| *area),
        cancel: layout.cancel,
    };
    (dialog, Box::new(layout))
}

fn line_in_rect(area: Rect, y: u16) -> Rect {
    if area.width == 0 || area.height == 0 || y < area.y || y >= area.y.saturating_add(area.height)
    {
        return Rect::new(area.x, area.y.saturating_add(area.height), 0, 0);
    }
    Rect::new(area.x, y, area.width, 1)
}

fn usize_to_u16(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

pub(super) fn clock_action_bar(model: &ClockViewModel) -> crate::components::PageActionBar {
    use crate::components::{PageAction, PageActionBar};
    let bar = PageActionBar::new("clock");
    if model.is_read_only() {
        return bar;
    }
    bar.with_actions(vec![
        PageAction::new("new", i18n::tr!("ui-clock-touch-new")).primary(),
        PageAction::new("manage", i18n::tr!("ui-clock-touch-manage"))
            .disabled(model.selected_entry_id.is_none()),
    ])
    .with_selected(
        (model.selected_entry_id.is_none() && model.create_dialog.is_none()).then(|| "new".into()),
    )
}
