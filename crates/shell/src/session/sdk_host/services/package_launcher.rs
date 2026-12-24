use super::*;
use platform::ManagedCommand;
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};
use tundra_sdk::{App, Effect, Launch, Selection};

fn install(services: &mut Services, names: &[&str], allow: bool) -> tundra_sdk::Instance {
    use platform::management::{ManagementAction, ManagementRow};
    let snapshot = ManagementSnapshot {
        backend: "brew".into(),
        rows: names
            .iter()
            .map(|name| ManagementRow {
                id: format!("formula:{name}"),
                cells: vec![
                    name.to_string(),
                    "Formula".into(),
                    String::new(),
                    "1".into(),
                ],
                identity: BTreeMap::from([("name".into(), name.to_string())]),
                actions: vec![ManagementAction {
                    id: "install".into(),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let (mut app, _) = crate::process_host::registry::SdkApp::Packages
        .registration()
        .launch::<tundra_sdk::ListTemplate>(Launch {
            can_add_to_launcher: true,
        });
    app.update(Event::Command("search".into()));
    let list = packages::sdk_list(PackageScope::Search, &snapshot);
    app.update(Event::Result(2, ServiceResult::List(list)));
    app.update(Event::Selection(Selection {
        current: Some(snapshot.rows[0].id.clone()),
        mode: true,
        batch: Some(snapshot.rows.iter().map(|row| row.id.clone()).collect()),
    }));
    let effects = app.update(Event::Command("install".into()));
    let [
        Effect::Request(
            id,
            SystemRequest::Execute {
                operation, targets, ..
            },
        ),
    ] = effects.as_slice()
    else {
        panic!("install request")
    };
    let plan = packages::prepare(&snapshot, PackageScope::Search, *operation, targets).unwrap();
    services.start_operation(*id, 7, AutoAdminPolicy::Manual, plan);
    let area = Rect::new(0, 0, 106, 16);
    if allow {
        services.handle_event(&InputEvent::key(Key::Tab), area, Instant::now());
    }
    services.handle_event(&InputEvent::key(Key::Enter), area, Instant::now());
    for event in finish(services) {
        app.update(event);
    }
    app
}

fn lookup(
    services: &mut Services,
    app: &mut dyn tundra_sdk::App,
    effects: Vec<Effect>,
) -> Vec<Effect> {
    let [Effect::Request(id, request @ SystemRequest::LauncherCommands { .. })] =
        effects.as_slice()
    else {
        panic!("command lookup")
    };
    services.submit(*id, request.clone());
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        for event in services.poll(Instant::now()) {
            if matches!(event, Event::Result(incoming, _) if incoming == *id) {
                return app.update(event);
            }
        }
        assert!(Instant::now() < deadline, "launcher lookup");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn homebrew_installs_and_discovers_launcher_commands_for_the_sdk_app() {
    const FIXTURE: &str = "TUNDRA_TEST_PACKAGE_LAUNCHER_ROOT";
    let Some(root) = std::env::var_os(FIXTURE).map(PathBuf::from) else {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let brew = root.join("brew");
        fs::write(&brew, r#"#!/bin/sh
cd -- "$(dirname -- "$0")" || exit 1
case "$1" in
 info)
    printf '{"formulae":['
    sep=''
    for name in demo suite library broken; do
      if test -f "$name.installed"; then installed='[{"version":"1"}]'
      elif test "$3" = "--installed"; then continue
      else installed='[]'; fi
      printf '%s{"full_name":"%s","installed":%s,"versions":{"stable":"1"}}' "$sep" "$name" "$installed"
      sep=,
    done
    printf '],"casks":[]}\n' ;;
 search) exit 0 ;;
 install) shift 3; for name do test "$name" != broken || exit 3; touch "$name.installed"; done ;;
 --prefix) test "$2" = "--installed" && test -f "$3.installed" && printf '%s/%s\n' "$PWD" "$3" ;;
 *) exit 2 ;;
esac
"#).unwrap();
        fs::set_permissions(&brew, fs::Permissions::from_mode(0o755)).unwrap();
        for relative in [
            "demo/bin/only command",
            "suite/bin/first",
            "suite/bin/second",
        ] {
            let path = root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "#!/bin/sh\n").unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        // Run the native discovery and installer against this PATH without changing other Rust tests.
        let paths = std::env::join_paths(
            std::iter::once(root.to_owned())
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                std::thread::current().name().unwrap(),
                "--nocapture",
            ])
            .env(FIXTURE, root)
            .env("PATH", paths)
            .output_managed()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(root.join("demo.installed").exists());
        return;
    };

    for (name, approved) in [("demo", false), ("broken", true)] {
        fixture(config(AutoAdminPolicy::Manual), |services| {
            let mut app = install(services, &[name], approved);
            assert!(
                app.update(Event::Command("add-recent-to-launcher".into()))
                    .is_empty()
            );
            assert!(!root.join(format!("{name}.installed")).exists());
        });
    }

    fixture(config(AutoAdminPolicy::Manual), |services| {
        let mut app = install(services, &["demo", "suite", "library"], true);
        assert!(
            app.update(Event::Command("add-recent-to-launcher".into()))
                .is_empty()
        );
        assert_eq!(app.page().choice.unwrap().items.len(), 3);
        let effects = app.update(Event::Choice(Some("formula:suite".into())));
        assert!(lookup(services, &mut app, effects).is_empty());
        let choices = app.page().choice.unwrap();
        assert_eq!(choices.items.len(), 2);
        let selected = choices
            .items
            .iter()
            .find(|(_, label)| label.ends_with("/suite/bin/second"))
            .unwrap()
            .0
            .clone();
        let submitted = app.update(Event::Choice(Some(selected)));
        assert!(
            matches!(submitted.as_slice(), [Effect::AddLauncherCommand{name,command}] if name == "suite" && command.ends_with("/suite/bin/second"))
        );
    });

    for name in ["demo", "library"] {
        fixture(config(AutoAdminPolicy::Manual), |services| {
            let (mut app, _) = crate::process_host::registry::SdkApp::Packages
                .registration()
                .launch::<tundra_sdk::ListTemplate>(Launch {
                    can_add_to_launcher: true,
                });
            let query = packages::query(PackageScope::Installed, String::new(), None);
            let snapshot = platform::management::query(&query, &AtomicBool::new(false)).unwrap();
            let list = packages::sdk_list(PackageScope::Installed, &snapshot);
            services.list = Some(TrustedList {
                id: 1,
                authorization: 7,
                scope: PackageScope::Installed,
                unfiltered: true,
                installed: list.installed.clone(),
                snapshot,
            });
            app.update(Event::Result(1, ServiceResult::List(list)));
            app.update(Event::Selection(Selection {
                current: Some(format!("formula:{name}")),
                ..Default::default()
            }));
            let request = app.update(Event::Command("add-to-launcher".into()));
            let result = lookup(services, &mut app, request);
            let [
                Effect::AddLauncherCommand {
                    name: prefill,
                    command,
                },
            ] = result.as_slice()
            else {
                panic!("launcher command")
            };
            assert_eq!(prefill, name);
            if name == "library" {
                assert!(command.is_empty());
            } else {
                assert_eq!(
                    shell_words::split(command).unwrap(),
                    [root.join("demo/bin/only command").to_str().unwrap()]
                );
            }
        });
    }
}
