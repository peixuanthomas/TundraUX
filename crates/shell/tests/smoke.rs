use std::io::{self, Write};

use shell::{ENTER_FULLSCREEN_SEQUENCE, EXIT_FULLSCREEN_SEQUENCE};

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
