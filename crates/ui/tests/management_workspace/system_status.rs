use crate::composition as ui;
use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use ui::components::ComponentTone;
use ui::*;

#[test]
fn busy_state_tracks_visible_routes_and_dashboard_cards() {
    let area = Rect::new(0, 0, 120, 40);
    let mut model = model();
    let mut cpu = widget(
        SystemStatusWidgetKind::Cpu,
        SystemStatusWidgetSize::Small,
        0,
        0,
    );
    cpu.state = SystemStatusWidgetState::Loading;
    model.dashboard.wide_widgets = vec![cpu.clone()];
    model.dashboard.narrow_widgets = vec![cpu];
    assert!(system_status_busy_visible(area, &model));
    assert!(!system_status_busy_visible(Rect::default(), &model));
    model.dashboard.wide_widgets[0].row = 500;
    model.dashboard.narrow_widgets[0].row = 500;
    assert!(!system_status_busy_visible(area, &model));
    model.route = SystemStatusRoute::Detail(SystemStatusDetail::Thermal);
    assert!(!system_status_busy_visible(area, &model));
    model.route = SystemStatusRoute::Detail(SystemStatusDetail::Overview);
    model.dashboard.overview_metrics.clear();
    assert!(system_status_busy_visible(area, &model));
}

#[test]
fn process_headers_show_sort_direction_and_all_headers_are_clickable() {
    let mut m = model();
    m.route = SystemStatusRoute::Detail(SystemStatusDetail::Processes);
    m.dashboard.wide_widgets.push(widget(
        SystemStatusWidgetKind::TopProcesses,
        SystemStatusWidgetSize::Large,
        0,
        0,
    ));
    for (width, height) in [(50, 12), (100, 24), (208, 55)] {
        let layout = system_status_layout(full_main(width, height), &m);
        assert_eq!(layout.process_sort_headers.len(), 4);
        for (column, area) in &layout.process_sort_headers {
            for x in area.x..area.right() {
                assert_eq!(
                    system_status_hit_test(&layout, (x, area.y)),
                    Some(SystemStatusHitTarget::ProcessSort(*column))
                );
            }
        }
        assert_eq!(
            system_status_hit_test(&layout, (layout.rows_area.x, layout.rows_area.y)),
            Some(SystemStatusHitTarget::ProcessSort(
                SystemStatusProcessSortColumn::Pid
            ))
        );
        let text = render(width, height, &m);
        assert!(text.contains("CPU% ↓"), "{text}");
    }
    m.process_sort.toggle(SystemStatusProcessSortColumn::Memory);
    assert!(render(100, 24, &m).contains(&format!("{} ↓", i18n::tr!("ui-system-status-memory"))));
    m.process_sort.toggle(SystemStatusProcessSortColumn::Memory);
    assert!(render(100, 24, &m).contains(&format!("{} ↑", i18n::tr!("ui-system-status-memory"))));
    m.route = SystemStatusRoute::Detail(SystemStatusDetail::Storage);
    assert!(
        system_status_layout(full_main(100, 24), &m)
            .process_sort_headers
            .is_empty()
    );
}

#[test]
fn process_meter_retains_missing_and_stale_states() {
    let mut m = model();
    m.route = SystemStatusRoute::Detail(SystemStatusDetail::Processes);
    let mut processes = widget(
        SystemStatusWidgetKind::TopProcesses,
        SystemStatusWidgetSize::Large,
        0,
        0,
    );
    processes.primary = "worker".into();
    processes.state = SystemStatusWidgetState::Stale {
        message: "sample delayed".into(),
    };
    m.dashboard.wide_widgets = vec![processes];
    m.dashboard.narrow_widgets.clear();
    let output = render(100, 24, &m);
    assert!(output.contains("sample delayed"));
    assert!(output.contains(&i18n::tr!("ui-system-status-unavailable")));
    m.dashboard.wide_widgets[0].state = SystemStatusWidgetState::Unavailable {
        message: "permission denied".into(),
    };
    assert!(render(100, 24, &m).contains("permission denied"));
}

#[test]
fn three_sizes_have_expected_geometry_and_no_overlap() {
    let m = model();
    // Keep the original content height after the Spring shell's outer inset.
    let l = system_status_layout(full_main(102, 26), &m);
    let small = l
        .widgets
        .iter()
        .find(|w| w.kind == SystemStatusWidgetKind::Cpu)
        .unwrap();
    let wide = l
        .widgets
        .iter()
        .find(|w| w.kind == SystemStatusWidgetKind::Memory)
        .unwrap();
    let large = l
        .widgets
        .iter()
        .find(|w| w.kind == SystemStatusWidgetKind::SystemOverview)
        .unwrap();
    assert_eq!(small.area.height, 5);
    assert_eq!(wide.area.height, 5);
    assert_eq!(large.area.height, 11);
    for (i, a) in l.widgets.iter().enumerate() {
        for b in l.widgets.iter().skip(i + 1) {
            assert!(a.area.intersection(b.area).is_empty())
        }
    }
}
#[test]
fn logical_scroll_scrollbar_and_widget_hits() {
    let mut m = model();
    m.dashboard.wide_widgets.push(widget(
        SystemStatusWidgetKind::Temperature,
        SystemStatusWidgetSize::Wide,
        0,
        9,
    ));
    m.dashboard.scroll_row = 2;
    let l = system_status_layout(full_main(100, 20), &m);
    assert_eq!(l.visible_row_start, 2);
    let bar = l.scrollbar.unwrap();
    assert_eq!(
        system_status_hit_test(&l, (bar.x, bar.y)),
        Some(SystemStatusHitTarget::Scrollbar)
    );
    let w = &l.widgets[0];
    assert_eq!(
        system_status_hit_test(&l, (w.area.x, w.area.y)),
        Some(SystemStatusHitTarget::Widget(w.kind))
    )
}
#[test]
fn dashboard_scroll_is_clamped_after_content_shrinks() {
    let mut m = model();
    m.dashboard.scroll_row = u16::MAX;
    let l = system_status_layout(full_main(100, 20), &m);
    let extent = m
        .dashboard
        .widgets(l.profile)
        .iter()
        .map(|w| w.row + w.size.rows())
        .max()
        .unwrap();
    let capacity = l.visible_row_end - l.visible_row_start;
    assert_eq!(l.visible_row_start, extent.saturating_sub(capacity));
    assert!(!l.widgets.is_empty());
}
#[test]
fn dashboard_partial_scroll_clips_cards_without_overlap() {
    let mut m = model();
    m.dashboard.wide_widgets = vec![
        widget(
            SystemStatusWidgetKind::Cpu,
            SystemStatusWidgetSize::Wide,
            0,
            0,
        ),
        widget(
            SystemStatusWidgetKind::Memory,
            SystemStatusWidgetSize::Wide,
            0,
            2,
        ),
    ];
    m.dashboard.scroll_row = 1;
    let l = system_status_layout(Rect::new(0, 0, 120, 12), &m);
    assert_eq!(l.visible_row_start, 1);
    let upper = l
        .widgets
        .iter()
        .find(|w| w.kind == SystemStatusWidgetKind::Cpu)
        .unwrap();
    let lower = l
        .widgets
        .iter()
        .find(|w| w.kind == SystemStatusWidgetKind::Memory)
        .unwrap();
    assert_eq!(upper.area.y, l.canvas.y);
    assert_eq!(upper.area.height, LOGICAL_ROW_HEIGHT);
    assert_eq!(
        lower.area.y,
        l.canvas.y + LOGICAL_ROW_HEIGHT + LOGICAL_ROW_GAP
    );
    assert!(upper.area.intersection(lower.area).is_empty());
    assert_eq!(
        system_status_hit_test(&l, (upper.area.x, upper.area.y)),
        Some(SystemStatusHitTarget::Widget(SystemStatusWidgetKind::Cpu))
    );
    assert_eq!(
        system_status_hit_test(&l, (lower.area.x, lower.area.y)),
        Some(SystemStatusHitTarget::Widget(
            SystemStatusWidgetKind::Memory
        ))
    );
}

#[test]
fn too_short_uses_empty_state_but_keeps_footer() {
    let m = model();
    for (height, empty) in [(6, true), (7, false)] {
        let l = system_status_layout(Rect::new(0, 0, 80, height), &m);
        assert_eq!(l.empty_canvas, empty);
        assert_eq!(l.canvas.height, height - 2);
        assert!(!l.refresh_button.is_empty());
    }
}

#[test]
fn clipped_metric_card_keeps_its_name_and_value_visible() {
    for kind in [
        SystemStatusWidgetKind::Storage,
        SystemStatusWidgetKind::Network,
    ] {
        let model = widget(kind, SystemStatusWidgetSize::Small, 0, 0);
        let mut terminal = Terminal::new(TestBackend::new(24, 2)).unwrap();
        let context = RenderContext::from_theme(
            &TundraTheme::default_dark(),
            Default::default(),
            Default::default(),
        );
        terminal
            .draw(|frame| {
                ui::components::MetricCard::new(&model).render_frame(frame, frame.area(), &context);
            })
            .unwrap();
        let output: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(output.contains(&kind.label()), "{output}");
        assert!(output.contains(&model.primary), "{output}");
    }
}

#[test]
fn size_picker_renders_exact_rows_and_captures_dashboard_hits() {
    let mut m = model();
    m.dashboard.editing = true;
    let main = full_main(100, 24);
    let anchor = (main.x + 10, main.y + 4);
    m.dashboard.size_picker = Some(SystemStatusSizePickerViewModel {
        anchor: Some(anchor),
        sizes: vec![
            SystemStatusWidgetSize::Small,
            SystemStatusWidgetSize::Wide,
            SystemStatusWidgetSize::Large,
        ],
        selected: 1,
        ..Default::default()
    });
    let l = system_status_layout(main, &m);
    assert_eq!(l.size_picker_items.len(), 3);
    let chrome = ui::components::DialogLayout::new(Rect::new(anchor.0, anchor.1, 42, 10), 0, None);
    assert_eq!(l.size_picker_items[0].area.x, chrome.body.x);
    assert_eq!(l.size_picker_items[0].area.y, chrome.body.y + 2);
    for (index, row) in l.size_picker_items.iter().enumerate() {
        assert_eq!(
            system_status_hit_test(&l, (row.area.x, row.area.y)),
            Some(SystemStatusHitTarget::SizePickerItem(index))
        );
    }
    let widget = l.widgets.first().unwrap().area;
    assert_eq!(
        system_status_hit_test(&l, (widget.x, widget.y)),
        None,
        "modal captures underlying widget hits"
    );
    let out = render(100, 24, &m);
    for label in ["2x2", "2x4", "4x4"] {
        assert!(out.contains(label));
    }
}

#[test]
fn size_picker_draws_and_filters_only_the_requested_sizes_in_order() {
    let mut m = model();
    m.dashboard.editing = true;
    m.dashboard.size_picker = Some(SystemStatusSizePickerViewModel {
        sizes: vec![SystemStatusWidgetSize::Large, SystemStatusWidgetSize::Small],
        ..Default::default()
    });
    let out = render(100, 24, &m);
    assert!(out.find("4x4").unwrap() < out.find("2x2").unwrap());
    assert!(!out.contains("2x4"));
    m.dashboard.size_picker.as_mut().unwrap().query = "2x2".into();
    let layout = system_status_layout(full_main(100, 24), &m);
    let [row] = layout.size_picker_items.as_slice() else {
        panic!("only the small size should match");
    };
    assert_eq!(
        system_status_hit_test(&layout, (row.area.x, row.area.y)),
        Some(SystemStatusHitTarget::SizePickerItem(1))
    );
}

#[test]
fn add_picker_viewport_hit_rows_match_absolute_rendered_items() {
    let mut m = model();
    m.dashboard.editing = true;
    m.dashboard.picker = Some(SystemStatusPickerViewModel {
        title: "Add widget".into(),
        items: SystemStatusWidgetKind::ALL
            .into_iter()
            .map(|kind| SystemStatusPickerItemViewModel {
                kind,
                label: kind.label().into(),
                detail: String::new(),
                enabled: true,
            })
            .collect(),
        selected: 9,
        ..Default::default()
    });
    let main = full_main(100, 12);
    let l = system_status_layout(main, &m);
    let capacity = usize::from(
        ui::components::DialogLayout::new(Rect::new(0, 0, 42, main.height), 0, None)
            .body
            .height
            .saturating_sub(2),
    );
    let start = 10usize.saturating_sub(capacity);
    assert_eq!(l.picker_viewport_start, start);
    assert_eq!(
        l.picker_items
            .iter()
            .map(|row| row.index)
            .collect::<Vec<_>>(),
        (start..=9).collect::<Vec<_>>()
    );
    let selected = l.picker_items.iter().find(|row| row.index == 9).unwrap();
    assert_eq!(
        system_status_hit_test(&l, (selected.area.x, selected.area.y)),
        Some(SystemStatusHitTarget::PickerItem(9))
    );
    assert!(render(100, 12, &m).contains(&m.dashboard.picker.as_ref().unwrap().items[9].label));
    m.dashboard.picker_window_start = Some(0);
    let layout = system_status_layout(main, &m);
    let first = layout.picker_items[0].area;
    assert_eq!(
        system_status_hit_test(&layout, (first.x, first.y)),
        Some(SystemStatusHitTarget::PickerItem(0))
    );
    assert!(render(100, 12, &m).contains(&m.dashboard.picker.as_ref().unwrap().items[0].label));
}
fn widget(
    kind: SystemStatusWidgetKind,
    size: SystemStatusWidgetSize,
    column: u16,
    row: u16,
) -> SystemStatusWidgetViewModel {
    SystemStatusWidgetViewModel {
        kind,
        size,
        column,
        row,
        state: SystemStatusWidgetState::Ready,
        tone: ComponentTone::Accent,
        primary: "42%".into(),
        secondary: vec!["secondary".into()],
        trend: Some(vec![1, 3, 2, 5]),
        progress_percent: Some(42),
        display_basis_points: None,
        bars: vec![SystemStatusBarItem {
            label: "A".into(),
            value: 42,
        }],
        compact_rows: vec![vec!["process".into(), "12%".into()]],
        openable: true,
    }
}
fn model() -> SystemStatusViewModel {
    SystemStatusViewModel {
        show_title: false,
        content: SystemStatusContentViewModel::Admin(AdminSystemStatusViewModel {
            overview: SystemStatusOverviewViewModel {
                storage_status: "Healthy".into(),
                storage_tone: ComponentTone::Success,
                system_volume_usage: "42 GB / 100 GB".into(),
                system_volume_used_percentage: Some(42),
                network_status: "Connected".into(),
                network_tone: ComponentTone::Success,
                active_link_count: "1".into(),
                last_refreshed: "now".into(),
            },
            storage_state: SystemStatusSectionState::Ready,
            storage_rows: vec![StorageVolumeRowViewModel {
                volume: "disk0".into(),
                kind: "APFS".into(),
                system_volume: "Yes".into(),
                access: "Read/write".into(),
                usage: "42 GB".into(),
                used_percentage: "42%".into(),
                pressure: "Normal".into(),
                tone: ComponentTone::Success,
            }],
            network_state: SystemStatusSectionState::Ready,
            network_rows: vec![NetworkInterfaceRowViewModel {
                name: "en0".into(),
                display_name: "Wi-Fi".into(),
                kind: "Wireless".into(),
                link_state: "Up".into(),
                received_rate: "2.4 MiB/s".into(),
                transmitted_rate: "0.6 MiB/s".into(),
                addresses: "192.0.2.1".into(),
                tone: ComponentTone::Success,
            }],
        }),
        diagnostics: diagnostics(),
        route: SystemStatusRoute::Dashboard,
        dashboard: SystemStatusDashboardViewModel {
            wide_widgets: vec![
                widget(
                    SystemStatusWidgetKind::SystemOverview,
                    SystemStatusWidgetSize::Large,
                    0,
                    0,
                ),
                widget(
                    SystemStatusWidgetKind::Cpu,
                    SystemStatusWidgetSize::Small,
                    4,
                    0,
                ),
                widget(
                    SystemStatusWidgetKind::Memory,
                    SystemStatusWidgetSize::Wide,
                    4,
                    2,
                ),
            ],
            narrow_widgets: vec![
                widget(
                    SystemStatusWidgetKind::Cpu,
                    SystemStatusWidgetSize::Small,
                    0,
                    0,
                ),
                widget(
                    SystemStatusWidgetKind::Memory,
                    SystemStatusWidgetSize::Small,
                    2,
                    0,
                ),
            ],
            selected: Some(SystemStatusWidgetKind::Cpu),
            updated: "now".into(),
            ..Default::default()
        },
        table_sort: None,
        process_sort: SystemStatusProcessSort::default(),
        selected_row: 0,
        scroll_offset: 0,
        refreshing: false,
    }
}
fn diagnostics() -> DiagnosticsViewModel {
    DiagnosticsViewModel {
        sort: None,
        table_columns: vec![],
        table_rows: vec![],
        tab: DiagnosticsTab::Health,
        checks: vec![],
        incidents: vec![],
        logs: vec![],
        selected_check: 0,
        selected_incident: 0,
        selected_log: 0,
        list_window_start: 0,
        list_window_is_explicit: false,
        detail_scroll: 0,
        scanning: false,
        can_view_details: true,
        can_repair: true,
        restart_required: false,
        repair_dialog: None,
        repair_progress: None,
        scanned_at: Some("now".into()),
    }
}
fn chrome(w: u16, h: u16) -> ShellChromeViewModel {
    ShellChromeViewModel {
        build_mode: "test".into(),
        display_mode: HomeDisplayMode::Auth,
        terminal_size: (w, h),
        back_button_hovered: false,
        help_available: false,
        title_focused: false,
        help_button_hovered: false,
        help_button_focused: false,
        status: StatusViewModel {
            status: "Ready".into(),
            toast: None,
            error: None,
            alert_tone: NotificationTone::Info,
            time_button_label: None,
            time_button_selected: false,
        },
    }
}
fn render(w: u16, h: u16, m: &SystemStatusViewModel) -> String {
    render_terminal(w, h, m)
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}
fn render_terminal(w: u16, h: u16, m: &SystemStatusViewModel) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    let c = chrome(w, h);
    let theme = TundraTheme::default_dark();
    terminal
        .draw(|f| render_system_status(f, f.area(), &c, m, &theme))
        .unwrap();
    terminal
}
fn full_main(w: u16, h: u16) -> Rect {
    match compute_shell_layout(Rect::new(0, 0, w, h)) {
        ShellLayout::Full { main, .. } => main,
        _ => panic!(),
    }
}

#[test]
fn overview_shows_usage_graphs_and_preserves_missing_and_stale_states() {
    let mut m = model();
    m.route = SystemStatusRoute::Detail(SystemStatusDetail::Overview);
    let kinds = [
        SystemStatusWidgetKind::Cpu,
        SystemStatusWidgetKind::Memory,
        SystemStatusWidgetKind::Storage,
        SystemStatusWidgetKind::Network,
        SystemStatusWidgetKind::Temperature,
        SystemStatusWidgetKind::Battery,
        SystemStatusWidgetKind::UptimeLoad,
        SystemStatusWidgetKind::TopProcesses,
    ];
    m.dashboard.overview_metrics = kinds
        .into_iter()
        .map(|kind| widget(kind, SystemStatusWidgetSize::Small, 0, 0))
        .collect();
    m.dashboard.overview_metrics[1].state = SystemStatusWidgetState::Stale {
        message: "Old sample".into(),
    };
    m.dashboard.overview_metrics[4].state = SystemStatusWidgetState::Unavailable {
        message: "No sensor".into(),
    };
    m.dashboard.overview_metrics[5].state = SystemStatusWidgetState::Loading;
    let accent = TundraTheme::default_dark().tokens().accent;
    for (w, h) in [(80, 24), (100, 24), (120, 40)] {
        let terminal = render_terminal(w, h, &m);
        let buffer = terminal.backend().buffer();
        let output: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
        for kind in kinds {
            assert!(
                output.contains(&kind.label()),
                "missing {kind:?} at {w}x{h}"
            );
        }
        assert!(output.contains("Stale"));
        assert!(output.contains("Unavailable"));
        assert!(output.contains("Loading..."));
        let layout = system_status_layout(full_main(w, h), &m);
        assert!(
            layout.canvas.positions().any(|position| {
                let cell = &buffer[position];
                cell.bg == accent && cell.symbol() == " "
            }),
            "missing usage graph at {w}x{h}"
        );
        assert!(layout.widgets.is_empty());
        assert!(layout.rows.is_empty());
        assert_eq!(
            system_status_hit_test(&layout, (layout.canvas.x, layout.canvas.y)),
            None
        );
    }
}

#[test]
fn dashboard_exposes_diagnostics_and_cancel_with_matching_hits() {
    let mut model = model();
    let layout = system_status_layout(Rect::new(0, 0, 100, 30), &model);
    assert_eq!(
        system_status_hit_test(
            &layout,
            (layout.diagnostics_button.x, layout.diagnostics_button.y)
        ),
        Some(SystemStatusHitTarget::OpenDiagnostics)
    );
    assert_eq!(layout.edit_button.right(), layout.footer.right());
    model.dashboard.editing = true;
    let layout = system_status_layout(Rect::new(0, 0, 50, 24), &model);
    assert_eq!(
        system_status_hit_test(&layout, (layout.cancel_button.x, layout.cancel_button.y)),
        Some(SystemStatusHitTarget::CancelEdit)
    );
    assert!(
        layout
            .action_bar
            .actions
            .iter()
            .any(|action| action.emphasis == ui::components::ButtonEmphasis::Danger)
    );
}

#[test]
fn picker_search_preserves_original_row_ids_and_empty_results_block_the_dashboard() {
    let mut model = model();
    model.dashboard.size_picker = Some(SystemStatusSizePickerViewModel {
        query: "4x4".into(),
        sizes: vec![
            SystemStatusWidgetSize::Small,
            SystemStatusWidgetSize::Wide,
            SystemStatusWidgetSize::Large,
        ],
        selected: 2,
        ..Default::default()
    });
    let main = full_main(108, 24);
    let layout = system_status_layout(main, &model);
    assert_eq!(layout.size_picker_items.len(), 1);
    let row = &layout.size_picker_items[0];
    assert_eq!(row.index, 2);
    assert_eq!(
        system_status_hit_test(&layout, (row.area.x, row.area.y)),
        Some(SystemStatusHitTarget::SizePickerItem(2))
    );
    model.dashboard.size_picker.as_mut().unwrap().query = "missing".into();
    let layout = system_status_layout(main, &model);
    assert!(layout.size_picker_items.is_empty());
    assert_eq!(
        system_status_hit_test(&layout, (layout.add_button.x, layout.add_button.y)),
        None
    );
}
#[test]
fn dashboard_focus_and_drag_follow_the_measured_profile() {
    let m = model();
    let area = Rect::new(0, 0, 180, 45);
    let layout = system_status_layout(area, &m);
    let cpu = SystemStatusWidgetKind::Cpu;
    let memory = SystemStatusWidgetKind::Memory;
    assert_eq!(layout.widget_neighbor(&m, Some(cpu), 0, 1), Some(memory));
    let card = layout.widgets.iter().find(|card| card.kind == cpu).unwrap();
    let point = (card.area.x, card.area.y);
    assert_eq!(
        system_status_hit_test(&layout, point),
        Some(SystemStatusHitTarget::Widget(cpu))
    );
    let grab = layout.grab_widget(cpu, point).unwrap();
    assert_eq!(
        layout.widget_drop(grab, point),
        Some((card.logical_column as u8, card.logical_row))
    );
    let narrow = system_status_layout(Rect::new(0, 0, 64, 18), &m);
    assert_ne!(layout.profile, narrow.profile);
    assert_eq!(narrow.widget_drop(grab, point), None);
    assert_eq!(
        layout.widget_drop(grab, (layout.canvas.right(), point.1)),
        None
    );
    assert_eq!(narrow.widget_neighbor(&m, Some(cpu), 1, 0), Some(memory));
}

#[test]
fn detail_navigation_and_scrollbar_use_the_rendered_row_capacity() {
    use ui::components::ListNavigation;
    let mut m = model();
    m.route = SystemStatusRoute::Detail(SystemStatusDetail::Processes);
    let mut processes = widget(
        SystemStatusWidgetKind::TopProcesses,
        SystemStatusWidgetSize::Large,
        0,
        0,
    );
    processes.compact_rows = (0..60)
        .map(|row| {
            vec![
                row.to_string(),
                format!("任务e\u{301} {row}"),
                "1%".into(),
                "20 B".into(),
            ]
        })
        .collect();
    m.dashboard.wide_widgets.push(processes);
    for (width, height) in [(108, 20), (120, 36), (180, 50)] {
        let layout = system_status_layout(full_main(width, height), &m);
        let capacity = layout.visible_capacity;
        let bar = layout.scrollbar_layout(&m).unwrap();
        assert_eq!(layout.rows.len(), capacity);
        assert_eq!(
            layout.navigate_detail(&m, ListNavigation::PageDown),
            capacity
        );
        assert_eq!(bar.viewport_len, capacity);
        let bottom = (bar.track.x, bar.track.bottom() - 1);
        let offset = bar.offset_at(bottom, bar.thumb.height - 1);
        assert_eq!(
            layout.scroll_position(&m, offset),
            SystemStatusScrollPosition::Detail {
                offset: 60 - capacity,
                focused: 60 - capacity,
            }
        );
    }
}
