use ratatui::layout::Rect;
use std::time::Duration;
use ui::{MotionFrame, MotionTimings, PanelMotion};

#[test]
fn phase_times_change_the_curve_and_duration_while_speed_scales_all_stages() {
    let long_start = ui::MotionPhases::from_millis([80, 40, 80]);
    let short_start = ui::MotionPhases::from_millis([20, 160, 20]);
    assert_eq!(long_start.duration(), short_start.duration());
    assert!(long_start.progress(250) < short_start.progress(250));
    for phases in [
        long_start,
        short_start,
        ui::MotionPhases::from_millis([100, 30, 70]),
    ] {
        assert_eq!((phases.progress(0), phases.progress(1_000)), (0, 1_000));
        assert!((0..1_000).all(|time| phases.progress(time) <= phases.progress(time + 1)));
        for speed in [50, 100, 200] {
            let frame = |now| MotionFrame {
                now: Duration::from_millis(now),
                animation_speed_percent: speed,
                ..Default::default()
            };
            let mut panel = PanelMotion::default();
            panel.update_with_phases(1_000, frame(0), phases);
            let total = 200 * 100 / u64::from(speed);
            assert!(panel.update_with_phases(1_000, frame(total / 4), phases));
            assert_eq!(panel.value(), phases.progress(250));
            assert!(!panel.update_with_phases(1_000, frame(total), phases));
            assert_eq!(panel.value(), 1_000);
        }
    }
}

#[test]
fn motion_accelerates_cruises_and_decelerates_without_overshoot() {
    let curve = ui::ease_in_out_cruise;
    assert_eq!((curve(0), curve(500), curve(1_000)), (0, 500, 1_000));
    assert_eq!(curve(u16::MAX), 1_000);
    let speeds: Vec<_> = (0..1_000)
        .step_by(50)
        .map(|time| curve(time + 50) - curve(time))
        .collect();
    assert!(speeds[..5].windows(2).all(|pair| pair[0] < pair[1]));
    assert!(speeds[5..15].iter().all(|speed| (66..=67).contains(speed)));
    assert!(speeds[15..].windows(2).all(|pair| pair[0] > pair[1]));
    for time in 0..1_000 {
        assert!((0..=2).contains(&(curve(time + 1) - curve(time))));
        assert_eq!(curve(time), 1_000 - curve(1_000 - time));
    }
}

#[test]
fn shared_panel_and_scheduled_motion_use_the_same_curve_in_both_directions() {
    let frame = |now| MotionFrame {
        now: Duration::from_millis(now),
        ..Default::default()
    };
    for (start, target) in [(0, 1_000), (1_000, 0)] {
        let mut panel = PanelMotion::new(start);
        panel.update(target, frame(0), MotionTimings::DIALOG);
        for time in [18, 45, 90, 135, 162, 180] {
            panel.update(target, frame(time), MotionTimings::DIALOG);
            let scheduled = ui::schedule_motion_range(
                ui::MotionTransitionKind::Dialog,
                if target == 0 {
                    ui::MotionDirection::Exiting
                } else {
                    ui::MotionDirection::Entering
                },
                start,
                target,
                Duration::ZERO,
                frame(time),
            );
            assert_eq!(panel.value(), scheduled.progress);
        }
    }
}

#[test]
fn panel_reverses_from_visible_position_and_reduced_motion_finishes_immediately() {
    let frame = |now, reduced_motion| MotionFrame {
        now: Duration::from_millis(now),
        reduced_motion,
        ..Default::default()
    };
    let mut motion = PanelMotion::default();
    assert!(motion.update(1_000, frame(0, false), MotionTimings::DIALOG));
    motion.update(1_000, frame(60, false), MotionTimings::DIALOG);
    let middle = motion.value();
    assert!((1..1_000).contains(&middle));
    assert!(motion.update(0, frame(60, false), MotionTimings::DIALOG));
    assert_eq!(motion.value(), middle);
    motion.update(0, frame(120, false), MotionTimings::DIALOG);
    assert!(motion.value() < middle);
    assert!(!motion.update(1_000, frame(121, true), MotionTimings::DIALOG));
    assert_eq!(motion.value(), 1_000);
}

#[test]
fn details_fold_the_list_into_the_shared_edge_on_wide_and_narrow_pages() {
    for width in [60, 120] {
        let area = Rect::new(2, 3, width, 25);
        let mut model = ui::ManagementViewModel::default();
        model.columns = vec!["Name".into()];
        model.rows = vec![vec!["Item".into()]];
        let start = ui::management_layout(area, &model);
        model.details_only = true;
        let end = ui::management_layout(area, &model);
        model.details_expansion = Some(500);
        let mid = ui::management_layout(area, &model);
        if width >= 90 {
            assert!(start.list.width > mid.list.width && mid.list.width > end.list.width);
            let gap = start.details.x - start.list.right();
            assert_eq!(gap, 2);
            assert_eq!(mid.list.right() + gap, mid.details.x);
            assert!(start.details.x > mid.details.x && mid.details.x > end.details.x);
            assert_eq!(start.details.right(), mid.details.right());
        } else {
            assert!(start.list.height > mid.list.height && mid.list.height > end.list.height);
            let gap = start.details.y - start.list.bottom();
            assert_eq!(gap, 1);
            assert_eq!(mid.list.bottom() + gap, mid.details.y);
            assert!(start.details.y > mid.details.y && mid.details.y > end.details.y);
        }
        model.details_expansion = Some(1_000);
        assert_eq!(ui::management_layout(area, &model).details, end.details);
    }
}

#[test]
fn light_surface_keeps_complete_text_and_fades_into_live_underlay() {
    use ratatui::{buffer::Buffer, style::Color};
    let area = Rect::new(2, 3, 8, 1);
    let mut source = Buffer::empty(area);
    source.set_string(
        2,
        3,
        "正文text",
        ratatui::style::Style::default()
            .fg(Color::Rgb(230, 230, 230))
            .bg(Color::Rgb(30, 30, 30)),
    );
    let underlay = Buffer::filled(
        area,
        ratatui::buffer::Cell::new(" ")
            .set_bg(Color::Rgb(10, 10, 10))
            .clone(),
    );
    for amount in [0, 250, 500, 750, 1_000] {
        let entering = ui::light_surface(&source, amount);
        let exiting = ui::fade_surface(&source, &underlay, amount);
        for position in area.positions() {
            assert_eq!(entering[position].symbol(), source[position].symbol());
            assert_eq!(exiting[position].symbol(), source[position].symbol());
            assert_eq!(entering[position].fg, source[position].fg);
        }
    }
    assert_ne!(ui::light_surface(&source, 0), source);
    assert_eq!(ui::light_surface(&source, 1_000), source);
    assert_eq!(
        ui::fade_surface(&source, &underlay, 500)[(2, 3)].fg,
        Color::Rgb(120, 120, 120)
    );
}

#[test]
fn expanding_details_absorbs_workspace_gaps_at_the_endpoint() {
    for (list, details) in [
        (Rect::new(0, 0, 30, 20), Rect::new(32, 0, 40, 20)),
        (Rect::new(0, 0, 40, 10), Rect::new(0, 11, 40, 12)),
    ] {
        assert_eq!(ui::expand_trailing_pane(list, details, 0), (list, details));
        let (hidden, full) = ui::expand_trailing_pane(list, details, 1_000);
        assert!(hidden.is_empty());
        assert_eq!(full, list.union(details));
        let (mid_list, mid_details) = ui::expand_trailing_pane(list, details, 500);
        assert!(!mid_list.is_empty());
        assert_eq!(mid_list.union(mid_details), full);
    }
}

#[test]
fn panel_requests_exact_end_deadline_and_reduced_motion_never_schedules() {
    let frame = |now| MotionFrame {
        now: Duration::from_millis(now),
        ..Default::default()
    };
    let mut panel = PanelMotion::default();
    panel.update(1_000, frame(0), MotionTimings::DIALOG);
    assert_eq!(
        panel.next_redraw_in(frame(179)),
        Some(Duration::from_millis(1))
    );
    assert_eq!(panel.next_redraw_in(frame(180)), None);
    assert_eq!(
        panel.next_redraw_in(MotionFrame::reduced(Duration::from_millis(100))),
        None
    );
}
