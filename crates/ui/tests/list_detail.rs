use std::collections::BTreeSet;
use std::sync::Arc;

use i18n::{LanguageSnapshot, LanguageSnapshotData, msg, with_snapshot};
use ratatui::{Terminal, backend::TestBackend, layout::Rect, style::Color};
use tundra_sdk::{Choice, Command, ListDetail, Record, Role, Selection, Shortcut, list::Event};
use ui::automation::{FrameCapture, Node, Snapshot};
use ui::list_detail::ListDetailController;
use ui::{
    ColorCapability, InputEvent, Key, KeyModifiers, MotionFrame, MouseButton, MouseEvent,
    RenderCapabilities, RenderContext, ScrollDirection, TundraTheme,
};

struct Logs {
    rows: Vec<Record>,
    columns: Vec<String>,
    selection: Selection,
    active: &'static str,
    filter: String,
    revision: u64,
    choice: Option<Choice>,
    multi: bool,
    loading: bool,
    extra_actions: Vec<Command>,
}

impl Logs {
    fn new(count: usize) -> Self {
        Self {
            rows: (0..count)
                .map(|index| Record {
                    id: format!("event-{index}"),
                    cells: vec![
                        format!("cafe\u{301} 日志 {index}"),
                        format!("{}%", (index * 7 + 2) % 100),
                    ],
                    summary: format!("Résumé cafe\u{301} 日志 {index}"),
                    details: (0..36)
                        .map(|line| (format!("Line {line}"), format!("event-{index} /测试/file")))
                        .collect(),
                })
                .collect(),
            columns: vec![
                i18n::tr!("table-column-message"),
                i18n::tr!("table-column-status"),
            ],
            selection: Selection {
                current: (count > 0).then(|| "event-0".into()),
                ..Selection::default()
            },
            active: "recent",
            filter: String::new(),
            revision: 0,
            choice: None,
            multi: true,
            loading: false,
            extra_actions: Vec::new(),
        }
    }

    fn page(&self) -> ListDetail<'_> {
        let mut recent = Command::new("recent", msg!("ui-logs-ux-log"));
        recent.shortcut = Some(Shortcut::Function(7));
        let mut archive = Command::new("archive", msg!("ui-logs-open-folder"));
        archive.shortcut = Some(Shortcut::Function(6));
        let mut refresh = Command::new("rescan", msg!("ui-logs-refresh"));
        refresh.shortcut = Some(Shortcut::Function(5));
        let mut export = Command::new("export", "Export record");
        export.shortcut = Some(Shortcut::Letter('e'));
        export.role = Role::Primary;
        let mut erase = Command::new("erase", "Erase record");
        erase.shortcut = Some(Shortcut::Function(9));
        erase.role = Role::Danger;
        erase.disabled = Some("Record is read-only".into());
        ListDetail {
            id: "log-example",
            categories: vec![recent, archive],
            active: self.active,
            columns: &self.columns,
            rows: &self.rows,
            revision: self.revision,
            selection: self.selection.clone(),
            multi: self.multi,
            filter: &self.filter,
            focus_search: self.active == "archive",
            refresh: Some(refresh),
            actions: [export, erase]
                .into_iter()
                .chain(self.extra_actions.iter().cloned())
                .collect(),
            choice: self.choice.as_ref(),
            status: Some("Reading log files".into()),
            loading: self.loading,
            ..Default::default()
        }
    }

    fn event(
        &mut self,
        controller: &mut ListDetailController,
        event: InputEvent,
        area: Rect,
    ) -> Option<Event> {
        let result = controller.handle_event(&self.page(), event, area);
        if let Some(Event::Selection(selection)) = &result {
            self.selection.clone_from(selection);
        }
        controller.sync(&self.page());
        result
    }

    fn key(
        &mut self,
        controller: &mut ListDetailController,
        key: Key,
        area: Rect,
    ) -> Option<Event> {
        self.event(controller, InputEvent::key(key), area)
    }

    fn tap(
        &mut self,
        controller: &mut ListDetailController,
        point: (u16, u16),
        modifiers: KeyModifiers,
        area: Rect,
    ) -> Option<Event> {
        let down = MouseEvent::down(point.0, point.1, MouseButton::Left).with_modifiers(modifiers);
        let up = MouseEvent::up(point.0, point.1, MouseButton::Left).with_modifiers(modifiers);
        assert_eq!(self.event(controller, InputEvent::mouse(down), area), None);
        self.event(controller, InputEvent::mouse(up), area)
    }
}

fn render(
    controller: &mut ListDetailController,
    logs: &Logs,
    area: Rect,
    color: ColorCapability,
) -> (Snapshot, Terminal<TestBackend>) {
    let mut terminal =
        Terminal::new(TestBackend::new(area.right() + 1, area.bottom() + 2)).unwrap();
    let context = RenderContext::from_theme(
        &TundraTheme::default_dark(),
        Default::default(),
        RenderCapabilities {
            color,
            ..Default::default()
        },
    );
    let capture = FrameCapture::begin(area, "Logs");
    capture.set_group("page", "page", area, false);
    terminal
        .draw(|frame| {
            frame.buffer_mut()[(0, 0)].set_symbol("X");
            controller.render(&logs.page(), frame, area, &context);
        })
        .unwrap();
    assert_eq!(terminal.backend().buffer()[(0, 0)].symbol(), "X");
    (capture.finish(terminal.backend().buffer()), terminal)
}

fn node<'a>(snapshot: &'a Snapshot, suffix: &str) -> &'a Node {
    snapshot
        .nodes
        .iter()
        .find(|node| node.id.ends_with(suffix))
        .unwrap_or_else(|| panic!("missing control {suffix}"))
}

fn point(node: &Node) -> (u16, u16) {
    (
        node.rect.x + node.rect.width / 2,
        node.rect.y + node.rect.height / 2,
    )
}

fn row_ids(snapshot: &Snapshot) -> Vec<&str> {
    snapshot
        .nodes
        .iter()
        .filter(|node| node.role == "listitem")
        .filter_map(|node| node.id.split_once("/row."))
        .filter_map(|(_, id)| id.strip_suffix("/select"))
        .collect()
}

#[test]
fn log_layout_uses_host_content_in_both_languages_and_color_modes() {
    let english = Arc::new(LanguageSnapshot::embedded(1));
    let chinese = Arc::new(
        LanguageSnapshotData {
            code: "zh-CN".into(),
            generation: 1,
            english: english.export().english,
            current: [
                include_str!("../../ascii-assets/assets/locales/zh-CN/modules/sdk-ui.ftl"),
                include_str!("../../ascii-assets/assets/locales/zh-CN/modules/ui-logs.ftl"),
                include_str!(
                    "../../ascii-assets/assets/locales/zh-CN/modules/management-common.ftl"
                ),
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        }
        .restore_validated()
        .unwrap(),
    );
    for (language, search) in [(&english, "Search"), (&chinese, "搜索")] {
        with_snapshot(language, || {
            let logs = Logs::new(1_000);
            for (terminal_width, terminal_height) in
                [(108, 20), (120, 36), (180, 50), (48, 20), (48, 48)]
            {
                let area = Rect::new(1, 2, terminal_width - 2, terminal_height - 4);
                for color in [ColorCapability::TrueColor, ColorCapability::Ansi] {
                    let (snapshot, terminal) =
                        render(&mut ListDetailController::new(), &logs, area, color);
                    let category = node(&snapshot, "log-example.category.recent");
                    let primary = node(&snapshot, "log-example.action.export");
                    let filter = node(&snapshot, "log-example.filter");
                    let table = node(&snapshot, "log-example.list");
                    let details = node(&snapshot, "log-example.details");
                    assert_eq!(filter.name, search);
                    assert_eq!(category.rect.x, area.x);
                    if terminal_width == 48 {
                        assert!(filter.rect.y > category.rect.y);
                    } else {
                        assert_eq!(filter.rect.y, area.y);
                    }
                    assert_eq!(primary.rect.x + primary.rect.width, area.right());
                    assert_eq!(primary.rect.y + primary.rect.height, area.bottom());
                    if terminal_width <= 108 {
                        assert!(details.rect.y > table.rect.y);
                        assert_eq!(details.rect.x, table.rect.x);
                    } else {
                        assert_eq!(details.rect.y + 1, table.rect.y);
                        assert!(details.rect.x >= table.rect.x + table.rect.width);
                    }
                    let visible = row_ids(&snapshot);
                    assert_eq!(visible.len(), usize::from(table.rect.height));
                    assert_eq!(visible.first(), Some(&"event-0"));
                    assert!(visible.len() < logs.rows.len());
                    assert!(snapshot.lines.join("\n").contains("cafe\u{301} 日志"));
                    assert_eq!(
                        snapshot
                            .nodes
                            .iter()
                            .filter(|node| node.role == "columnheader")
                            .count(),
                        2
                    );

                    let buffer = terminal.backend().buffer();
                    let uses_rgb = area.positions().any(|pos| {
                        matches!(buffer[pos].fg, Color::Rgb(..))
                            || matches!(buffer[pos].bg, Color::Rgb(..))
                    });
                    assert_eq!(uses_rgb, color == ColorCapability::TrueColor);
                }
            }
        });
    }
}

#[test]
fn keyboard_search_details_and_return_keep_the_previous_list_viewport() {
    let area = Rect::new(1, 2, 106, 16);
    let mut logs = Logs::new(40);
    let mut controller = ListDetailController::new();
    assert_eq!(
        logs.key(&mut controller, Key::F(6), area),
        Some(Event::Command("archive".into()))
    );
    logs.active = "archive";
    controller.sync(&logs.page());
    assert!(controller.accepts_text_input());
    logs.event(&mut controller, InputEvent::paste("cafe\u{301}中"), area);
    assert_eq!(
        logs.key(&mut controller, Key::Enter, area),
        Some(Event::Filter("cafe\u{301}中".into()))
    );
    logs.filter = "cafe\u{301}中".into();
    logs.revision += 1;
    assert!(!controller.accepts_text_input());
    assert!(matches!(
        logs.key(&mut controller, Key::PageDown, area),
        Some(Event::Selection(_))
    ));
    let (before, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    let current = logs.selection.current.clone().unwrap();
    assert_eq!(
        logs.key(&mut controller, Key::Enter, area),
        Some(Event::Details(current.clone()))
    );
    let (detail, terminal) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    assert!(row_ids(&detail).is_empty());
    assert_eq!(
        detail
            .nodes
            .iter()
            .find(|node| node.id.ends_with("details.heading"))
            .unwrap()
            .rect
            .y,
        area.y
    );
    assert!(node(&detail, "details/text").focused);
    let mut app_frame = ui::capture_workspace_frame(
        workspace_protocol::LayoutGeneration(1),
        terminal.backend().buffer(),
        area,
        None,
    );
    ui::capture_workspace_controls(&mut app_frame, area, &detail.nodes, &[]);
    let document = app_frame
        .controls
        .iter()
        .find(|node| node.id == "page/log-example.details/text")
        .unwrap();
    assert_eq!(document.role, "document");
    assert_eq!(document.actions, ["click", "scroll"]);
    assert!(document.focused && document.actionable);
    logs.key(&mut controller, Key::End, area);
    let (detail, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    assert!(detail.lines.join("\n").contains("Line 35"));
    assert!(controller.can_go_back());
    assert_eq!(logs.key(&mut controller, Key::Escape, area), None);
    let (after, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    assert_eq!(row_ids(&before), row_ids(&after));
    assert!(node(&after, &format!("row.{current}/select")).focused);
    assert_eq!(
        logs.key(&mut controller, Key::Escape, area),
        Some(Event::Filter(String::new()))
    );
}

#[test]
fn detail_buttons_keep_the_previously_focused_control() {
    let area = Rect::new(1, 2, 106, 16);
    let mut logs = Logs::new(8);
    let mut controller = ListDetailController::new();
    logs.key(&mut controller, Key::Down, area);
    let current = logs.selection.current.clone().unwrap();
    let row = format!("row.{current}/select");
    let open = "log-example.details.open";
    for origin in [row.as_str(), open] {
        let (mut before, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
        if origin == open {
            for _ in 0..before.nodes.len() {
                if node(&before, origin).focused {
                    break;
                }
                logs.key(&mut controller, Key::Tab, area);
                before = render(&mut controller, &logs, area, ColorCapability::TrueColor).0;
            }
        }
        assert!(node(&before, origin).focused);
        let button = point(node(&before, open));
        assert_eq!(
            logs.tap(&mut controller, button, KeyModifiers::NONE, area),
            Some(Event::Details(current.clone()))
        );
        let (full, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
        let back = point(node(&full, "log-example.details.back"));
        assert_eq!(
            logs.tap(&mut controller, back, KeyModifiers::NONE, area),
            None
        );
        let (after, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
        assert!(node(&after, origin).focused, "{origin}");
    }
}

#[test]
fn sorting_display_cells_keeps_the_selected_record_even_with_duplicate_labels() {
    use ui::TableSort;

    assert_eq!(TableSort::next_column(None, 0, false), None);
    assert_eq!(TableSort::next_column(Some(1), 2, false), Some(0));
    assert_eq!(TableSort::next_column(Some(1), 2, true), Some(1));
    assert_eq!(TableSort::next_column(Some(1), 1, true), Some(0));

    let mut rows = vec!["first", "second", "last"];
    let cells = vec![vec!["B".into()], vec!["B".into()], vec!["A".into()]];
    let mut selected = 1;
    TableSort::default().reorder(&mut rows, &cells, &mut selected);
    assert_eq!(rows, ["last", "first", "second"]);
    assert_eq!(rows[selected], "second");
}

#[test]
fn a_focused_row_outside_the_batch_stays_unselected_on_screen_and_in_automation() {
    let area = Rect::new(1, 1, 140, 40);
    let mut logs = Logs::new(3);
    logs.selection.current = Some("event-1".into());
    let mut controller = ListDetailController::new();
    let highlight = TundraTheme::default_dark()
        .tokens()
        .selected_row_background();
    for batch in [
        None,
        Some(BTreeSet::from(["event-0".into()])),
        Some(BTreeSet::new()),
    ] {
        logs.selection.batch = batch;
        let (snapshot, screen) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
        for row in &logs.rows {
            let item = node(&snapshot, &format!("row.{}/select", row.id));
            let selected = logs.selection.contains(&row.id);
            assert_eq!(item.focused, row.id == "event-1");
            assert_eq!(item.selected, selected);
            assert_eq!(
                screen.backend().buffer()[point(item)].bg == highlight,
                selected
            );
        }
    }
}

#[test]
fn sorting_preserves_selection_and_the_shift_range_anchor() {
    let area = Rect::new(1, 2, 118, 32);
    let mut logs = Logs::new(5);
    logs.rows[0].cells[1] = "20%".into();
    logs.rows[1].cells[1] = "3%".into();
    logs.rows[2].cells[1] = "11%".into();
    let mut controller = ListDetailController::new();
    let (first, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    logs.tap(
        &mut controller,
        point(node(&first, "row.event-1/select")),
        KeyModifiers::CTRL,
        area,
    );
    assert_eq!(
        logs.selection.batch,
        Some(BTreeSet::from(["event-0".into(), "event-1".into()]))
    );
    let sort = point(node(&first, "log-example.sort.1"));
    assert_eq!(
        logs.tap(&mut controller, sort, KeyModifiers::NONE, area),
        None
    );
    let (ordered, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    assert_eq!(row_ids(&ordered)[..3], ["event-1", "event-2", "event-0"]);
    logs.tap(
        &mut controller,
        point(node(&ordered, "row.event-0/select")),
        KeyModifiers::SHIFT,
        area,
    );
    assert_eq!(
        logs.selection.batch,
        Some(BTreeSet::from([
            "event-0".into(),
            "event-1".into(),
            "event-2".into()
        ]))
    );
    let selection = logs.selection.clone();
    logs.event(
        &mut controller,
        InputEvent::key_with_modifiers(Key::F(6), KeyModifiers::CTRL_SHIFT),
        area,
    );
    logs.rows.rotate_left(3);
    logs.revision += 1;
    let (refreshed, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    assert!(node(&refreshed, "log-example.sort.1").text.contains("▼"));
    assert_eq!(row_ids(&refreshed)[2..], ["event-0", "event-2", "event-1"]);
    assert_eq!(logs.selection, selection);
    logs.event(
        &mut controller,
        InputEvent::key_with_modifiers(Key::F(6), KeyModifiers::CTRL),
        area,
    );
    let (next, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    assert!(node(&next, "log-example.sort.0").text.contains("▲"));
}

#[test]
fn a_released_action_cannot_use_a_different_selection() {
    let area = Rect::new(1, 2, 178, 46);
    let mut logs = Logs::new(3);
    let mut controller = ListDetailController::new();
    let (snapshot, _) = render(&mut controller, &logs, area, ColorCapability::Ansi);
    let export = point(node(&snapshot, "log-example.action.export"));
    for selection in [
        Selection {
            current: Some("event-1".into()),
            ..Default::default()
        },
        Selection {
            current: Some("event-1".into()),
            batch: Some(BTreeSet::from(["event-1".into(), "event-2".into()])),
            ..Default::default()
        },
    ] {
        assert_eq!(
            logs.event(
                &mut controller,
                InputEvent::mouse_down(MouseButton::Left, export),
                area
            ),
            None
        );
        logs.selection = selection;
        let (snapshot, _) = render(&mut controller, &logs, area, ColorCapability::Ansi);
        assert_eq!(point(node(&snapshot, "log-example.action.export")), export);
        assert_eq!(
            logs.event(
                &mut controller,
                InputEvent::mouse_up(MouseButton::Left, export),
                area
            ),
            None
        );
    }
    assert_eq!(
        logs.tap(&mut controller, export, KeyModifiers::NONE, area),
        Some(Event::Command("export".into()))
    );
    assert_eq!(
        logs.event(
            &mut controller,
            InputEvent::mouse_up(MouseButton::Left, export),
            area
        ),
        None
    );
}

#[test]
fn double_click_opens_the_same_record_only_if_focus_was_retained() {
    let area = Rect::new(1, 2, 106, 16);
    for keep_focus in [false, true] {
        let mut logs = Logs::new(3);
        let mut controller = ListDetailController::new();
        let (snapshot, _) = render(&mut controller, &logs, area, ColorCapability::Ansi);
        let row = point(node(&snapshot, "row.event-1/select"));
        assert!(matches!(
            logs.tap(&mut controller, row, KeyModifiers::NONE, area),
            Some(Event::Selection(_))
        ));
        if !keep_focus {
            logs.event(&mut controller, InputEvent::FocusLost, area);
            logs.event(&mut controller, InputEvent::FocusGained, area);
        }
        assert_eq!(
            logs.tap(&mut controller, row, KeyModifiers::NONE, area),
            keep_focus.then(|| Event::Details("event-1".into()))
        );
    }
}

#[test]
fn pointer_releases_validate_targets_and_touch_can_toggle_and_scroll() {
    let area = Rect::new(1, 2, 106, 16);
    let mut logs = Logs::new(80);
    let mut controller = ListDetailController::new();
    let (snapshot, _) = render(&mut controller, &logs, area, ColorCapability::Ansi);
    let refresh = point(node(&snapshot, "log-example.action.rescan"));
    for interruption in [
        InputEvent::mouse_drag(MouseButton::Left, (area.x, area.y + 1)),
        InputEvent::resize(area.width, area.height),
        InputEvent::FocusLost,
        InputEvent::mouse_scroll(ScrollDirection::Down, refresh),
    ] {
        logs.event(
            &mut controller,
            InputEvent::mouse_down(MouseButton::Left, refresh),
            area,
        );
        logs.event(&mut controller, interruption, area);
        logs.event(&mut controller, InputEvent::FocusGained, area);
        assert_eq!(
            logs.event(
                &mut controller,
                InputEvent::mouse_up(MouseButton::Left, refresh),
                area
            ),
            None
        );
    }
    assert_eq!(
        logs.tap(&mut controller, refresh, KeyModifiers::NONE, area),
        Some(Event::Command("rescan".into()))
    );
    assert!(!controller.keyboard_focus_visible());
    logs.key(&mut controller, Key::Tab, area);
    assert!(controller.keyboard_focus_visible());
    logs.event(&mut controller, InputEvent::mouse_moved(refresh), area);
    assert!(controller.keyboard_focus_visible());

    let select = point(node(&snapshot, "log-example.selection"));
    assert!(matches!(
        logs.tap(&mut controller, select, KeyModifiers::NONE, area),
        Some(Event::Selection(_))
    ));
    let (snapshot, _) = render(&mut controller, &logs, area, ColorCapability::Ansi);
    let row = point(node(&snapshot, "row.event-1/select"));
    logs.tap(&mut controller, row, KeyModifiers::NONE, area);
    assert_eq!(
        logs.selection.batch,
        Some(BTreeSet::from(["event-1".into()]))
    );
    logs.event(
        &mut controller,
        InputEvent::key_with_modifiers(Key::Enter, KeyModifiers::SHIFT),
        area,
    );
    assert_eq!(logs.selection.batch, Some(BTreeSet::new()));
    let (before, _) = render(&mut controller, &logs, area, ColorCapability::Ansi);
    let thumb = point(node(
        &before,
        "log-example.list-scroll/scrollbar.vertical/thumb",
    ));
    let track = node(&before, "log-example.list-scroll/scrollbar.vertical/track");
    let end = (thumb.0, track.rect.y + track.rect.height - 1);
    logs.event(
        &mut controller,
        InputEvent::mouse_down(MouseButton::Left, thumb),
        area,
    );
    logs.event(
        &mut controller,
        InputEvent::mouse_drag(MouseButton::Left, end),
        area,
    );
    assert_eq!(
        logs.event(
            &mut controller,
            InputEvent::mouse_up(MouseButton::Left, end),
            area
        ),
        None
    );
    let (after, _) = render(&mut controller, &logs, area, ColorCapability::Ansi);
    assert_eq!(row_ids(&after).last(), Some(&"event-79"));
    assert_eq!(logs.selection.current.as_deref(), Some("event-1"));
    assert!(logs.selection.mode);
    let finish = point(node(&after, "log-example.selection"));
    logs.tap(&mut controller, finish, KeyModifiers::NONE, area);
    assert_eq!(logs.selection.batch, None);
    assert!(!logs.selection.mode);
}

#[test]
fn menu_help_and_searchable_choice_keep_covered_controls_inactive() {
    let area = Rect::new(1, 2, 178, 46);
    let mut logs = Logs::new(5);
    let mut controller = ListDetailController::new();
    let (main, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    let export = node(&main, "log-example.action.export");
    assert!(export.actionable);
    assert!(!node(&main, "log-example.action.erase").actionable);
    assert_eq!(logs.key(&mut controller, Key::F(9), area), None);
    assert!(
        !main
            .nodes
            .iter()
            .any(|node| node.id.ends_with("log-example.more"))
    );
    assert_eq!(
        logs.event(
            &mut controller,
            InputEvent::key_with_modifiers(Key::F(10), KeyModifiers::SHIFT),
            area
        ),
        None
    );
    assert!(controller.modal());
    let (menu, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    let menu_action = menu
        .nodes
        .iter()
        .find(|node| node.role == "listitem" && node.id.ends_with("log-example.action.export"))
        .unwrap();
    assert!(menu_action.actionable);
    assert_eq!(menu_action.name, export.name);
    assert!(!node(&menu, "/log-example.action.export").actionable);
    assert!(menu.lines.join("\n").contains("Record is read-only"));
    assert_eq!(
        logs.tap(
            &mut controller,
            point(menu_action),
            KeyModifiers::NONE,
            area
        ),
        Some(Event::Command("export".into()))
    );

    logs.key(&mut controller, Key::F(1), area);
    let (help, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    assert!(help.lines.join("\n").contains("Export record"));
    assert!(help.lines.join("\n").contains("Ctrl+F6"));
    assert!(!node(&help, "log-example.action.export").actionable);
    logs.key(&mut controller, Key::Escape, area);
    assert!(!controller.modal());

    logs.choice = Some(Choice {
        title: "Choose log file".into(),
        items: vec![
            ("service-file".into(), "Service 日志".into()),
            ("other-file".into(), "Other log file".into()),
        ],
    });
    controller.sync(&logs.page());
    assert!(controller.accepts_text_input());
    let (choice, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    assert!(!node(&choice, "log-example.action.export").actionable);
    assert!(node(&choice, "log-example.choice.query").focused);
    logs.event(&mut controller, InputEvent::paste("no entries"), area);
    assert_eq!(logs.key(&mut controller, Key::Enter, area), None);
    assert_eq!(
        logs.key(&mut controller, Key::Escape, area),
        Some(Event::Choice(None))
    );
    assert!(!controller.modal());

    logs.choice = None;
    controller.sync(&logs.page());
    logs.choice = Some(Choice {
        title: "Choose log file".into(),
        items: vec![
            ("service-file".into(), "Service 日志".into()),
            ("other-file".into(), "Other log file".into()),
        ],
    });
    logs.event(&mut controller, InputEvent::paste("日志"), area);
    assert_eq!(
        logs.key(&mut controller, Key::Enter, area),
        Some(Event::Choice(Some("service-file".into())))
    );
}

#[test]
fn compact_summary_deduplicates_fields_and_overflow_keeps_primary_controls() {
    let area = Rect::new(1, 2, 106, 16);
    let mut logs = Logs::new(1);
    let summary = logs.rows[0].summary.clone();
    logs.rows[0].cells.push(summary.clone());
    logs.rows[0].details.extend([
        ("Description".into(), summary),
        ("Empty field".into(), String::new()),
    ]);
    logs.extra_actions = [
        "Inspect log file properties",
        "Show the full path of the current folder",
        "Copy the selected log file to a report",
    ]
    .into_iter()
    .enumerate()
    .map(|(index, label)| Command::new(format!("secondary-{index}"), label))
    .collect();
    let mut controller = ListDetailController::new();
    let (compact, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    let summary = node(&compact, "log-example.details.heading");
    assert!(summary.name.contains("cafe\u{301} 日志 0 · 2%"));
    assert!(!summary.name.contains("Résumé"));
    let toolbar = [
        "log-example.selection",
        "log-example.details.open",
        "log-example.more",
        "log-example.action.erase",
        "log-example.action.export",
    ];
    let toolbar = toolbar.map(|id| node(&compact, id).rect.x);
    assert!(
        toolbar.windows(2).all(|pair| pair[0] < pair[1]),
        "{toolbar:?}"
    );
    let overflow = point(node(&compact, "log-example.more"));
    assert_eq!(
        logs.tap(&mut controller, overflow, KeyModifiers::NONE, area),
        None
    );
    let (menu, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    assert!(
        menu.nodes
            .iter()
            .any(|node| node.role == "listitem" && node.id.ends_with("secondary-2"))
    );
    logs.key(&mut controller, Key::Escape, area);
    logs.key(&mut controller, Key::F(4), area);
    let (detail, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    let text = detail.lines.join("\n");
    assert_eq!(text.matches("Résumé").count(), 1);
    assert!(!text.contains("Description") && !text.contains("Empty field"));
}

#[test]
fn loading_uses_the_color_and_motion_specific_redraw_interval() {
    let area = Rect::new(1, 2, 106, 16);
    let mut logs = Logs::new(0);
    let mut controller = ListDetailController::new();
    let motion = MotionFrame {
        animation_speed_percent: 100,
        ..Default::default()
    };
    assert_eq!(
        controller.redraw_interval(&logs.page(), motion, ColorCapability::TrueColor),
        None
    );
    logs.loading = true;
    assert_eq!(
        controller
            .redraw_interval(&logs.page(), motion, ColorCapability::TrueColor)
            .unwrap()
            .as_millis(),
        50
    );
    assert_eq!(
        controller
            .redraw_interval(&logs.page(), motion, ColorCapability::Ansi)
            .unwrap()
            .as_millis(),
        80
    );
    let reduced = MotionFrame {
        reduced_motion: true,
        ..motion
    };
    assert_eq!(
        controller.redraw_interval(&logs.page(), reduced, ColorCapability::TrueColor),
        None
    );
    let (frame, _) = render(&mut controller, &logs, area, ColorCapability::TrueColor);
    assert_eq!(node(&frame, "log-example.status").role, "progressbar");
}
