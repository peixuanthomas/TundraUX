use tundra_sdk::web::{Provider, Request, Status};

type AppToShell = workspace_protocol::AppToShell<(), ()>;
type ShellToApp = workspace_protocol::ShellToApp<()>;
#[test]
fn browser_settings_are_typed_in_both_directions() {
    let status = Status {
        provider: Provider::Bing,
        ..Default::default()
    };
    let request = Request::SetRestoreTabs(true);
    for message in [
        AppToShell::BrowserStatus(status.clone()),
        AppToShell::BrowserAction(request),
    ] {
        let bytes = serde_json::to_vec(&message).unwrap();
        assert_eq!(
            serde_json::from_slice::<AppToShell>(&bytes).unwrap(),
            message
        );
    }
    for message in [
        ShellToApp::BrowserStatus(Some(status)),
        ShellToApp::BrowserAction(request),
    ] {
        let bytes = serde_json::to_vec(&message).unwrap();
        assert_eq!(
            serde_json::from_slice::<ShellToApp>(&bytes).unwrap(),
            message
        );
    }
    for control in ["Address", "RestoreTabs", "Canvas"] {
        let value = serde_json::json!({"browser_action": control});
        assert!(serde_json::from_value::<AppToShell>(value.clone()).is_err());
        assert!(serde_json::from_value::<ShellToApp>(value).is_err());
    }
}
