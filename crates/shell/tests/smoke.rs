use std::io::{self, Write};

use shell::{
    ENTER_FULLSCREEN_SEQUENCE, EXIT_FULLSCREEN_SEQUENCE, banner_lines, render_static_banner,
};

#[test]
fn static_banner_renders_the_complete_logo_and_resets_color() {
    let mut output = Vec::new();
    let expected_lines = banner_lines().expect("banner asset should load");

    render_static_banner(&mut output).expect("banner should render");

    let output = String::from_utf8(output).expect("banner should be utf8");
    assert!(output.starts_with("\x1B[97m"));
    assert!(output.ends_with("\x1B[0m"));
    let visible_output = output
        .strip_prefix("\x1B[97m")
        .and_then(|output| output.strip_suffix("\x1B[0m"))
        .expect("static banner should wrap its output in white and reset ANSI sequences");
    let actual_lines = visible_output
        .lines()
        .map(str::to_string)
        .collect::<Vec<String>>();
    assert_eq!(actual_lines, expected_lines);
}

#[test]
fn fullscreen_mode_enters_and_restores_the_terminal() {
    let mut output = Vec::new();

    platform::with_terminal_fullscreen(&mut output, |output| writeln!(output, "content"))
        .expect("fullscreen render should complete");

    let output = String::from_utf8(output).expect("fullscreen output should be utf8");
    assert_eq!(
        output,
        format!("{ENTER_FULLSCREEN_SEQUENCE}content\n{EXIT_FULLSCREEN_SEQUENCE}")
    );

    let mut failed_output = Vec::new();
    let error = platform::with_terminal_fullscreen(&mut failed_output, |output| {
        writeln!(output, "partial content")?;
        Err::<(), _>(io::Error::other("body failed"))
    })
    .expect_err("body failure should be returned");

    assert_eq!(error.kind(), io::ErrorKind::Other);
    let failed_output = String::from_utf8(failed_output).expect("fullscreen output should be utf8");
    assert_eq!(
        failed_output,
        format!("{ENTER_FULLSCREEN_SEQUENCE}partial content\n{EXIT_FULLSCREEN_SEQUENCE}")
    );
}
