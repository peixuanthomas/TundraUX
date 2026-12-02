use platform::LaunchOptions;

#[test]
fn explicit_system_username_uses_the_existing_directories() {
    let platform = platform::native_platform();
    let native = platform.app_paths().unwrap();
    let user = platform.current_username().unwrap();
    LaunchOptions {
        user: Some(user),
        ..Default::default()
    }
    .install(platform.as_ref())
    .unwrap();
    assert_eq!(native, platform.app_paths().unwrap());
    assert!(LaunchOptions::current().user.is_none());
}
