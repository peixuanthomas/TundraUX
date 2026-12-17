use tundra_sdk::{
    App, Capability, Command, Effect, Event, Launch, ListDetail, Notification, PackageList,
    PackageOperation, PackageScope, Record, RequestId, Selection, ServiceResult, SystemRequest,
};

#[derive(Debug, PartialEq, Eq)]
struct TextPage {
    lines: Vec<String>,
    commands: Vec<Command>,
}

impl TextPage {
    fn draw(page: ListDetail<'_>, stacked: bool) -> Self {
        let mut lines = Vec::new();
        let mut details = Vec::new();
        for row in page.rows {
            let selected = page.selection.current.as_ref() == Some(&row.id);
            let marker = if selected { ">" } else { " " };
            lines.push(format!("{marker} {}", row.cells.join(" ")));
            if selected {
                details.extend(
                    row.details
                        .iter()
                        .map(|(key, value)| format!("{key} {value}")),
                );
            }
        }
        let mut commands = page.actions;
        if stacked {
            lines.extend(details);
            commands.reverse();
        } else {
            lines.resize(lines.len().max(details.len()), String::new());
            for (line, detail) in lines.iter_mut().zip(details) {
                line.push_str(&format!(" | {detail}"));
            }
        }
        Self { lines, commands }
    }

    fn command(&self, label: &str) -> &Command {
        self.commands
            .iter()
            .find(|cmd| cmd.label.render_current() == label)
            .unwrap()
    }

    fn press(&self, app: &mut dyn App, label: &str) -> Vec<Effect> {
        let command = self.command(label);
        if command.disabled.is_some() {
            return Vec::new();
        }
        app.update(Event::Command(command.id.clone()))
    }
}

fn answer_list(app: &mut dyn App, request: &Effect, ids: &[&str]) -> RequestId {
    let Effect::Request(
        id,
        SystemRequest::List {
            scope: PackageScope::Installed,
            filter,
        },
    ) = request
    else {
        panic!("expected the installed packages query")
    };
    assert!(filter.is_empty());
    let mut list = PackageList::default();
    for &id in ids {
        list.rows.push(Record {
            id: id.into(),
            cells: vec!["demo".into()],
            details: vec![("Target".into(), id.into())],
            ..Default::default()
        });
        list.actions.insert(
            id.into(),
            vec![
                Capability {
                    operation: PackageOperation::Remove,
                    label: "Uninstall".into(),
                    disabled: None,
                    dangerous: true,
                    batch: true,
                },
                Capability {
                    operation: PackageOperation::Upgrade,
                    label: "Update".into(),
                    disabled: Some("Pinned version".into()),
                    dangerous: false,
                    batch: true,
                },
            ],
        );
    }
    assert!(
        app.update(Event::Result(*id, ServiceResult::List(list)))
            .is_empty()
    );
    *id
}

#[test]
fn rearranging_the_same_page_keeps_the_target_and_service_outcome() {
    const FIRST: &str = "formula:demo";
    const SECOND: &str = "cask:demo";
    for stacked in [false, true] {
        for result in [
            ServiceResult::Cancelled,
            ServiceResult::Failed("offline".into()),
            ServiceResult::Completed("removed".into()),
        ] {
            let mut app = app_packages::create();
            let start = app.start(Launch::default());
            let [query] = start.as_slice() else {
                panic!("expected one query")
            };
            let list = answer_list(&mut *app, query, &[FIRST, SECOND]);
            app.update(Event::Selection(Selection {
                current: Some(SECOND.into()),
                ..Default::default()
            }));
            let side = TextPage::draw(app.page(), false);
            let below = TextPage::draw(app.page(), true);
            assert_eq!(side.lines, ["  demo | Target cask:demo", "> demo"]);
            assert_eq!(below.lines, ["  demo", "> demo", "Target cask:demo"]);
            assert_eq!(side.command("Uninstall"), below.command("Uninstall"));
            assert_eq!(side.command("Update"), below.command("Update"));
            let view = if stacked { below } else { side };
            assert_eq!(
                view.command("Update").disabled,
                Some("Pinned version".into())
            );
            assert!(view.press(&mut *app, "Update").is_empty());
            let writes = view.press(&mut *app, "Uninstall");
            let [Effect::Request(write, request)] = writes.as_slice() else {
                panic!("expected one removal")
            };
            assert_eq!(
                request,
                &SystemRequest::Execute {
                    list,
                    operation: PackageOperation::Remove,
                    targets: vec![SECOND.into()]
                }
            );
            assert!(
                TextPage::draw(app.page(), stacked)
                    .command("Uninstall")
                    .disabled
                    .is_some()
            );
            assert!(view.press(&mut *app, "Uninstall").is_empty());

            let effects = app.update(Event::Result(*write, result.clone()));
            let selected = match (result, effects.as_slice()) {
                (
                    ServiceResult::Completed(_),
                    [refresh, Effect::Notify(Notification::Success(_))],
                ) => {
                    answer_list(&mut *app, refresh, &[FIRST]);
                    FIRST
                }
                (ServiceResult::Cancelled, [Effect::Notify(Notification::Status(_))]) => SECOND,
                (ServiceResult::Failed(reason), [Effect::Notify(Notification::Error(message))])
                    if &reason == message =>
                {
                    SECOND
                }
                other => panic!("unexpected service outcome {other:?}"),
            };
            assert_eq!(app.page().selection.current.as_deref(), Some(selected));
            let current = TextPage::draw(app.page(), stacked);
            assert!(current.command("Uninstall").disabled.is_none());
            assert!(
                app.update(Event::Result(
                    *write,
                    ServiceResult::Completed("late".into())
                ))
                .is_empty()
            );
            assert_eq!(TextPage::draw(app.page(), stacked), current);
        }
    }
}
