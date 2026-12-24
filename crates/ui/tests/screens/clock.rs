use crate::composition as ui;

use crate::support::terminal_output;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::style::Color;

use ui::{
    ClockCreateDialogFocus, ClockCreateDialogViewModel, ClockEntryKind, ClockEntryViewModel,
    ClockPageMode, ClockViewModel, HomeDisplayMode, NotificationTone, RuntimeAsciiAssets,
    ShellChromeViewModel, ShellLayout, StatusViewModel, TundraTheme, clock_page_layout,
    compute_shell_layout, render_clock,
};

#[test]
fn narrow_clock_create_shows_both_direct_shortcuts_and_cancel() {
    let mut model = clock_model();
    model.create_dialog = Some(ClockCreateDialogViewModel::default());
    let chrome = chrome(30, 10);
    let mut terminal = Terminal::new(TestBackend::new(30, 10)).unwrap();
    terminal
        .draw(|frame| {
            render_clock(
                frame,
                frame.area(),
                &chrome,
                &model,
                &TundraTheme::default_dark(),
            )
        })
        .unwrap();
    let output = terminal_output(&terminal);
    assert!(output.contains("F3 Set alarm"));
    assert!(output.contains("F4 Set timer"));
    assert!(output.contains("Esc Cancel"));
}

#[test]
fn wide_layout_exposes_analog_panel_rows_and_dialog_hit_areas() {
    let mut model = clock_model();
    model.create_dialog = Some(ClockCreateDialogViewModel::default());
    let main = Rect::new(3, 5, 100, 24);

    let layout = clock_page_layout(main, &model);

    assert_eq!(layout.mode, ClockPageMode::Analog);
    assert!(layout.analog.is_some());
    assert_eq!(layout.clock.x, main.x);
    assert_eq!(layout.panel.right(), main.right());
    assert_eq!(layout.entry_rows.len(), 3);
    assert_eq!(layout.entry_rows[0].id, 10);
    assert_eq!(layout.entry_rows[0].kind, ClockEntryKind::Alarm);
    assert_eq!(layout.entry_rows[2].id, 30);
    assert_eq!(layout.entry_rows[2].kind, ClockEntryKind::Countdown);

    let dialog = layout.create_dialog.expect("dialog layout");
    for control in [dialog.input, dialog.create_alarm, dialog.create_countdown] {
        assert!(rect_contains(dialog.dialog, control));
        assert!(control.width > 0);
        assert!(control.height > 0);
    }
    assert!(!dialog.create_alarm.intersects(dialog.create_countdown));
}

#[test]
fn entry_window_slices_alarms_then_countdowns_and_preserves_ids() {
    let mut model = ClockViewModel::at("2026-07-10", "14:32:08", 14, 32, 8);
    model.alarms = (1..=10)
        .map(|id| ClockEntryViewModel::new(id, format!("Alarm {id}"), false))
        .collect();
    model.countdowns = (11..=20)
        .map(|id| ClockEntryViewModel::new(id, format!("Timer {id}"), false))
        .collect();
    model.entry_window_start = 7;

    let layout = clock_page_layout(Rect::new(0, 0, 80, 18), &model);
    let ids = layout
        .entry_rows
        .iter()
        .map(|row| row.id)
        .collect::<Vec<_>>();

    assert_eq!(layout.entry_capacity, 15);
    assert_eq!(layout.entry_window_start, 5);
    assert_eq!(ids, (6..=20).collect::<Vec<_>>());
    assert_eq!(layout.entry_rows[0].kind, ClockEntryKind::Alarm);
    assert_eq!(layout.entry_rows[5].kind, ClockEntryKind::Countdown);
    assert!(layout.alarms_heading.y < layout.countdowns_heading.y);
}

#[test]
fn navigation_and_hits_follow_sorted_alarm_and_countdown_ids_on_resize() {
    use ui::components::ListNavigation::{First, Last, PageDown, Previous};
    let mut model = ClockViewModel::new("14:32:08");
    model.alarms = (1..=10)
        .map(|id| ClockEntryViewModel::new(id, format!("Alarm {id:02}"), false))
        .collect();
    model.countdowns = (11..=20)
        .map(|id| ClockEntryViewModel::new(id, format!("Timer {id:02}"), false))
        .collect();
    model.alarm_sort = Some(ui::TableSort {
        column: 0,
        descending: true,
    });
    model.sort_entries();
    let area = Rect::new(0, 0, 80, 18);
    let layout = clock_page_layout(area, &model);
    assert_eq!(layout.navigate(&model, Some(1), Some(First)), Some((10, 0)));
    assert_eq!(
        layout.navigate(&model, Some(11), Some(Previous)),
        Some((1, 0))
    );
    let (id, offset) = layout.navigate(&model, Some(10), Some(PageDown)).unwrap();
    assert_eq!((id, offset), (16, 1));
    model.entry_window_start = offset;
    let compact = Rect::new(0, 0, 40, 12);
    let resized = clock_page_layout(compact, &model);
    let (same, new_offset) = resized.navigate(&model, Some(id), None).unwrap();
    assert_eq!(id, same);
    model.entry_window_start = new_offset;
    let layout = clock_page_layout(compact, &model);
    let row = layout.entry_rows.last().unwrap();
    assert_eq!(row.id, id);
    assert_eq!(
        layout.entry_at((row.area.x, row.area.y), Some(10)),
        Some(id)
    );
    assert_eq!(layout.navigate(&model, Some(id), Some(Last)).unwrap().0, 20);
}

#[test]
fn create_dialog_renders_time_fields_error_and_both_focusable_actions() {
    let mut model = clock_model();
    model.create_dialog = Some(ClockCreateDialogViewModel {
        error: Some("Use hh mm ss".to_string().into()),
        focus: ClockCreateDialogFocus::CreateCountdown,
        ..Default::default()
    });

    let (terminal, main) = render(100, 30, &model);
    let output = terminal_output(&terminal);
    let dialog = clock_page_layout(main, &model)
        .create_dialog
        .expect("dialog layout");

    assert!(output.contains("New Alarm or Countdown"));
    assert!(!output.contains("↑↓/click: adjust"));
    for area in dialog.values {
        assert!(region_text(&terminal, area).contains("00"));
    }
    assert!(output.contains("Use hh mm ss"));
    assert!(output.contains("F3 Set alarm"));
    assert!(output.contains("F4 Set timer"));
    assert!(output.contains("Esc Cancel"));
    assert!(region_has_fg(
        &terminal,
        dialog.create_countdown,
        TundraTheme::default_dark().accent_color,
    ));
}

#[test]
fn narrow_layout_keeps_digital_time_and_operable_panel_without_panicking() {
    let model = clock_model();
    let (terminal, main) = render(60, 24, &model);
    let layout = clock_page_layout(main, &model);
    let output = terminal_output(&terminal);

    assert_eq!(layout.mode, ClockPageMode::DigitalOnly);
    assert!(layout.analog.is_none());
    assert!(layout.digital.height > 0);
    assert!(layout.new_button.height > 0);
    assert!(output.contains("14:32:08"));
    assert!(output.contains("N New"));
    assert!(output.contains("[A] 07:30:00 Daily"));
}

#[test]
fn small_fallback_keeps_entries_and_compacts_dialog_controls() {
    let mut model = clock_model();
    let mut dialog = ClockCreateDialogViewModel {
        error: Some("Example error".to_string().into()),
        ..Default::default()
    };
    dialog.input.values = [1, 2, 3];
    model.create_dialog = Some(dialog);

    let (terminal, main) = render(50, 12, &model);
    let layout = clock_page_layout(main, &model);
    let dialog = layout.create_dialog.expect("dialog layout");

    assert_eq!(layout.mode, ClockPageMode::DigitalOnly);
    assert!(layout.new_button.width > 0);
    assert!(layout.new_button.height > 0);
    assert_eq!(layout.entry_capacity, 7);
    assert_eq!(
        layout
            .entry_rows
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>(),
        [10, 20, 30]
    );
    assert!(dialog.error.bottom() <= dialog.input.y);
    assert!(dialog.input.bottom() <= dialog.create_alarm.y);
    assert_eq!(dialog.create_alarm.y, dialog.create_countdown.y);
    assert!(terminal_output(&terminal).contains("Example error"));
    for index in 0..3 {
        assert!(region_text(&terminal, dialog.increments[index]).contains('+'));
        assert!(region_text(&terminal, dialog.decrements[index]).contains('−'));
        assert!(region_text(&terminal, dialog.values[index]).contains(&format!("0{}", index + 1)));
        assert!(dialog.decrements[index].bottom() <= dialog.create_alarm.y);
    }
}

#[test]
fn read_only_clock_hides_new_control_and_ignores_create_dialog_model() {
    let mut model = clock_model().with_read_only(true);
    model.create_dialog = Some(ClockCreateDialogViewModel::default());

    let (terminal, main) = render(80, 24, &model);
    let layout = clock_page_layout(main, &model);
    let output = terminal_output(&terminal);

    assert!(model.is_read_only());
    assert_eq!(layout.new_button.width, 0);
    assert_eq!(layout.new_button.height, 0);
    assert!(layout.create_dialog.is_none());
    assert!(!output.contains("N New"));
    assert!(!output.contains("New Alarm or Countdown"));
    assert!(output.contains("ALARMS"));
    assert!(output.contains("COUNTDOWNS"));
    assert!(layout.entry_capacity > 0);
}

fn clock_model() -> ClockViewModel {
    let mut model = ClockViewModel::at("2026-07-10", "14:32:08", 14, 32, 8)
        .with_ascii_assets(RuntimeAsciiAssets::load_default().expect("default ASCII assets"));
    model.alarms = vec![
        ClockEntryViewModel::new(10, "07:30:00 Daily", false),
        ClockEntryViewModel::new(20, "18:15:45 Daily", true),
    ];
    model.countdowns = vec![ClockEntryViewModel::new(30, "00:04:12 left", true)];
    model.selected_entry_id = Some(20);
    model
}

fn render(width: u16, height: u16, model: &ClockViewModel) -> (Terminal<TestBackend>, Rect) {
    let chrome = chrome(width, height);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
    terminal
        .draw(|frame| {
            render_clock(
                frame,
                frame.area(),
                &chrome,
                model,
                &TundraTheme::default_dark(),
            );
        })
        .expect("render clock");
    let main = match compute_shell_layout(Rect::new(0, 0, width, height)) {
        ShellLayout::Full { main, .. } => main,
        ShellLayout::Compact(_) => panic!("test dimensions should produce a full shell"),
    };
    (terminal, main)
}

fn chrome(width: u16, height: u16) -> ShellChromeViewModel {
    ShellChromeViewModel {
        build_mode: "debug".to_string(),
        display_mode: HomeDisplayMode::User,
        terminal_size: (width, height),
        back_button_hovered: false,
        help_available: false,
        title_focused: false,
        help_button_hovered: false,
        help_button_focused: false,
        status: StatusViewModel {
            status: "Ready".to_string(),
            toast: None,
            error: None,
            alert_tone: NotificationTone::Info,
            time_button_label: None,
            time_button_selected: false,
        },
    }
}

fn region_text(terminal: &Terminal<TestBackend>, area: Rect) -> String {
    let buffer = terminal.backend().buffer();
    (area.y..area.bottom())
        .flat_map(|y| (area.x..area.right()).map(move |x| (x, y)))
        .filter_map(|position| buffer.cell(position))
        .map(|cell| cell.symbol())
        .collect()
}

fn region_has_fg(terminal: &Terminal<TestBackend>, area: Rect, fg: Color) -> bool {
    let buffer = terminal.backend().buffer();
    (area.y..area.bottom()).any(|y| {
        (area.x..area.right()).any(|x| {
            buffer
                .cell((x, y))
                .is_some_and(|cell| cell.fg == fg && cell.symbol() != " ")
        })
    })
}

fn rect_contains(outer: Rect, inner: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.right() <= outer.right()
        && inner.bottom() <= outer.bottom()
}
