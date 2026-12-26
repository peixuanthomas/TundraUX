use super::*;
use crate::process_host::registry::Entry;
use platform::management::{ManagementAction, ManagementRow};
use tundra_sdk::{App, Effect};
use ui::MouseButton;
use ui::automation::{FrameCapture, Node, Snapshot};
use ui::list_detail::ListDetailController;

const FIRST: &str = "formula:tundra-template-fixture";
const TARGET: &str = "cask:tundra-template-fixture";

#[derive(Clone, Copy, Debug)]
enum InputMethod {
    Keyboard,
    Mouse,
    Touch,
}

fn package_snapshot() -> ManagementSnapshot {
    ManagementSnapshot {
        backend: "brew".into(),
        rows: [FIRST, TARGET]
            .into_iter()
            .map(|id| ManagementRow {
                id: id.into(),
                cells: vec!["Demo 数据e\u{301}".into()],
                identity: BTreeMap::from([("installed_version".into(), "1.0".into())]),
                detail: vec![("Target".into(), id.into())],
                actions: vec![
                    ManagementAction {
                        id: "remove".into(),
                        dangerous: true,
                        confirm: true,
                        ..Default::default()
                    },
                    ManagementAction {
                        id: "upgrade".into(),
                        disabled_reason: Some("Pinned version".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn render(
    app: &dyn App,
    controller: &mut ListDetailController,
    area: Rect,
    services: Option<&Services>,
) -> Snapshot {
    let mut terminal = Terminal::new(TestBackend::new(area.right(), area.bottom())).unwrap();
    let context = RenderContext::default();
    let capture = FrameCapture::begin(area, "Packages");
    terminal
        .draw(|frame| {
            capture.set_group(
                "package-page",
                "page",
                area,
                services.is_some_and(Services::visible),
            );
            controller.render(&app.page(), frame, area, &context);
            if let Some(services) = services {
                capture.set_group("package-confirmation", "dialog", area, false);
                services.render(frame, area, &context);
            }
        })
        .unwrap();
    capture.finish(terminal.backend().buffer())
}

fn node<'a>(snapshot: &'a Snapshot, id: &str) -> &'a Node {
    snapshot
        .nodes
        .iter()
        .find(|node| node.id.ends_with(id))
        .unwrap_or_else(|| panic!("missing control {id}"))
}

fn tap_events(node: &Node, method: InputMethod) -> impl Iterator<Item = InputEvent> {
    let point = (
        node.rect.x + node.rect.width / 2,
        node.rect.y + node.rect.height / 2,
    );
    matches!(method, InputMethod::Mouse)
        .then(|| InputEvent::mouse_moved(point))
        .into_iter()
        .chain([
            InputEvent::mouse_down(MouseButton::Left, point),
            InputEvent::mouse_up(MouseButton::Left, point),
        ])
}

fn input(
    app: &mut dyn App,
    controller: &mut ListDetailController,
    area: Rect,
    event: InputEvent,
) -> Vec<Effect> {
    let event = controller.handle_event(&app.page(), event, area);
    event.map_or_else(Vec::new, |event| app.update(event.into()))
}

fn act(
    app: &mut dyn App,
    controller: &mut ListDetailController,
    area: Rect,
    method: InputMethod,
    id: &str,
    key: Key,
) -> Vec<Effect> {
    if matches!(method, InputMethod::Keyboard) {
        return input(app, controller, area, InputEvent::key(key));
    }
    let mut snapshot = render(app, controller, area, None);
    if !snapshot.nodes.iter().any(|node| node.id.ends_with(id)) {
        for event in tap_events(node(&snapshot, "packages.more"), method) {
            assert!(input(app, controller, area, event).is_empty());
        }
        snapshot = render(app, controller, area, None);
    }
    tap_events(node(&snapshot, id), method)
        .flat_map(|event| input(app, controller, area, event))
        .collect()
}

#[test]
fn package_template_keeps_targets_and_confirmation_across_layouts_and_input() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    for language in ["en-US", "zh-CN"] {
        let prepared = crate::session::localization::PreparedLanguage::load(&root, language);
        assert_eq!(prepared.snapshot.code(), language);
        let _language = i18n::enter_snapshot(prepared.snapshot);
        for (width, height) in [
            (178, 46),
            (118, 32),
            (106, 16),
            (63, 24),
            (46, 16),
            (46, 44),
        ] {
            for method in [
                InputMethod::Keyboard,
                InputMethod::Mouse,
                InputMethod::Touch,
            ] {
                for approve in [false, true] {
                    fixture(config(AutoAdminPolicy::Automatic), |services| {
                        check_package_case(
                            Rect::new(1, 2, width, height),
                            method,
                            approve,
                            services,
                        );
                    });
                }
            }
        }
    }
}

fn check_package_case(area: Rect, method: InputMethod, approve: bool, services: &mut Services) {
    let (mut instance, start) = Entry::Packages.launch::<tundra_sdk::ListTemplate>();
    let app = &mut instance;
    let [
        Effect::Request(
            list,
            SystemRequest::List {
                scope: PackageScope::Installed,
                ..
            },
        ),
    ] = start.as_slice()
    else {
        panic!("expected the initial installed query");
    };
    let snapshot = package_snapshot();
    let records = packages::sdk_list(PackageScope::Installed, &snapshot);
    let (authorization, _) = services.authority.snapshot().unwrap();
    services.list = Some(TrustedList {
        id: *list,
        authorization,
        scope: PackageScope::Installed,
        unfiltered: true,
        installed: records.installed.clone(),
        snapshot,
    });
    assert!(
        app.update(Event::Result(*list, ServiceResult::List(records)))
            .is_empty()
    );

    let mut controller = ListDetailController::new();
    let target_row = format!("row.{TARGET}/select");
    assert!(act(app, &mut controller, area, method, &target_row, Key::Down).is_empty());
    assert_eq!(app.page().selection.current.as_deref(), Some(TARGET));
    for next in [Rect::new(1, 2, 178, 46), Rect::new(1, 2, 63, 24), area] {
        let resized = render(app, &mut controller, next, None);
        assert!(node(&resized, &target_row).selected);
    }

    let details = act(
        app,
        &mut controller,
        area,
        method,
        "packages.details.open",
        Key::F(4),
    );
    let [Effect::Request(request, SystemRequest::Details { target, .. })] = details.as_slice()
    else {
        panic!("expected package details");
    };
    assert_eq!(target, TARGET);
    let record = packages::sdk_detail(&services.list.as_ref().unwrap().snapshot, target).unwrap();
    assert!(
        app.update(Event::Result(*request, ServiceResult::Details(record)))
            .is_empty()
    );
    let snapshot = render(app, &mut controller, area, None);
    assert!(snapshot.lines.join("\n").contains(TARGET));
    assert!(
        act(
            app,
            &mut controller,
            area,
            method,
            "packages.details.back",
            Key::Escape
        )
        .is_empty()
    );
    assert!(node(&render(app, &mut controller, area, None), &target_row).focused);

    assert!(
        act(
            app,
            &mut controller,
            area,
            method,
            "packages.action.upgrade",
            Key::Char('u')
        )
        .is_empty()
    );
    if controller.modal() {
        let menu = render(app, &mut controller, area, None);
        assert!(!node(&menu, "packages.action.upgrade").enabled);
        input(app, &mut controller, area, InputEvent::key(Key::Escape));
    }
    input(app, &mut controller, area, InputEvent::key(Key::F(1)));
    assert!((0..16).any(|_| {
        let contents = render(app, &mut controller, area, None).lines.join("\n");
        if contents.contains("Pinned version") {
            true
        } else {
            input(app, &mut controller, area, InputEvent::key(Key::PageDown));
            false
        }
    }));
    input(app, &mut controller, area, InputEvent::key(Key::Escape));

    let disabled = app
        .page()
        .actions
        .into_iter()
        .find(|command| command.id == "upgrade");
    assert_eq!(
        disabled
            .and_then(|command| command.disabled)
            .unwrap()
            .render_current(),
        "Pinned version",
    );
    let effects = act(
        app,
        &mut controller,
        area,
        method,
        "packages.action.remove",
        Key::Char('x'),
    );
    let [
        Effect::Request(
            operation,
            request @ SystemRequest::Execute {
                list: requested_list,
                operation: PackageOperation::Remove,
                targets,
            },
        ),
    ] = effects.as_slice()
    else {
        panic!("expected exactly one removal request: {effects:?}");
    };
    assert_eq!(requested_list, list);
    assert_eq!(targets, &[TARGET.to_string()]);
    services.submit(*operation, request.clone());
    assert!(services.awaiting_approval());
    assert!(input(app, &mut controller, area, InputEvent::key(Key::Char('x'))).is_empty());
    controller.cancel_pointer();

    let confirmation = render(app, &mut controller, area, Some(services));
    assert!(confirmation.lines.join("\n").contains(TARGET));
    assert!(!node(&confirmation, &target_row).actionable);
    assert!(node(&confirmation, "confirmation.cancel").focused);
    let now = Instant::now();
    if approve {
        // Keep the real post-confirmation policy check while withholding native execution.
        let session = services.authority.session.clone();
        let mut snapshot = (*session.snapshot().unwrap().2).clone();
        snapshot.config = config(AutoAdminPolicy::Deny);
        session.refresh_for_test(Some(snapshot));
    }
    match method {
        InputMethod::Keyboard => {
            if approve {
                assert!(services.handle_event(&InputEvent::key(Key::Tab), area, now));
            }
            assert!(services.handle_event(&InputEvent::key(Key::Enter), area, now));
        }
        _ => {
            let id = if approve {
                "confirmation.confirm"
            } else {
                "confirmation.cancel"
            };
            for event in tap_events(node(&confirmation, id), method) {
                assert!(services.handle_event(&event, area, now));
            }
        }
    }

    let result = if approve {
        ServiceResult::Denied(i18n::msg!("aa-blocked").into())
    } else {
        ServiceResult::Cancelled
    };
    assert_eq!(
        finish(services),
        [Event::Result(*operation, result.clone())]
    );
    services.submit(*operation, request.clone());
    assert!(services.poll(Instant::now()).is_empty());
    assert_eq!(services.task_ids().len(), 1);
    app.update(Event::Result(*operation, result));
    if approve {
        assert!(services.visible());
        assert!(services.handle_event(&InputEvent::key(Key::Escape), area, Instant::now()));
    }
    assert!(!services.visible());
    assert_eq!(app.page().selection.current.as_deref(), Some(TARGET));
    let restored = render(app, &mut controller, area, Some(services));
    let target = node(&restored, &target_row);
    assert!(target.selected && target.actionable);
    assert!(
        restored
            .nodes
            .iter()
            .any(|node| node.focused && node.actionable)
    );
}
