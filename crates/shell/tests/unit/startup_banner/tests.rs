use super::*;

fn assets() -> ui::RuntimeAsciiAssets {
    let asset_root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    let store =
        ui::AsciiAssetStore::load_with_root(asset_root, "default").expect("canonical ASCII assets");
    ui::RuntimeAsciiAssets::from_store(store)
}

#[test]
fn frost_holds_the_complete_banner_at_minimum_terminal_size() {
    let assets = assets();
    let lines = assets.banner_lines(BANNER_ASSET_KEY).unwrap();
    let (width, height) = ShellTerminalSizeRequirement::from_assets(&assets).as_terminal_size();
    let indent = " ".repeat(
        (usize::from(width) - lines.iter().map(|line| line.chars().count()).max().unwrap()) / 2,
    );
    let expected = lines
        .iter()
        .map(|line| format!("{indent}{line}"))
        .collect::<Vec<_>>()
        .join("\r\n");
    let mut output = Vec::new();

    display_startup_banner_with_timing_and_size_check(
        &mut output,
        &assets,
        StartupBannerTiming::ZERO,
        Color::White,
        || Ok((width, height)),
    )
    .expect("zero-duration frost sequence");

    let output = String::from_utf8(output).unwrap();
    assert!(output.contains(&format!(
        "{CLEAR_SCREEN}{}{expected}\x1B[0m",
        ansi_foreground(Color::White)
    )));
    assert!(output.ends_with(CLEAR_SCREEN));
}

#[test]
fn failed_initial_size_check_writes_no_banner() {
    let mut output = Vec::new();

    display_startup_banner_with_timing_and_size_check(
        &mut output,
        &assets(),
        StartupBannerTiming::ZERO,
        Color::White,
        || Err(io::Error::other("terminal is too small")),
    )
    .expect_err("failed initial size check prevents the frost sequence");

    assert!(output.is_empty());
}

#[test]
fn startup_animation_stops_when_terminal_size_check_fails() {
    let assets = assets();
    let mut output = Vec::new();
    let mut checks = 0;

    let error = display_startup_banner_with_timing_and_size_check(
        &mut output,
        &assets,
        StartupBannerTiming::ZERO,
        Color::White,
        || {
            checks += 1;
            if checks >= 4 {
                Err(io::Error::other("terminal became too small"))
            } else {
                Ok((120, 40))
            }
        },
    )
    .expect_err("failed size check stops the frost sequence");

    let output = String::from_utf8(output).unwrap();
    assert!(error.to_string().contains("too small"));
    assert!(output.contains("ooooooooooooo"));
    assert!(!output.ends_with(CLEAR_SCREEN));
}
