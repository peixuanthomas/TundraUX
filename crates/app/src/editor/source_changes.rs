pub use tundra_sdk::document::text::SourceLineChange;

pub(super) fn for_edit(
    source: &ropey::Rope,
    range: std::ops::Range<usize>,
    replacement: &str,
) -> SourceLineChange {
    let context = crlf_context(source, &range, replacement);
    let start = source.byte_to_line(context.start);
    let end = source.byte_to_line(context.end);
    let mut inserted_lines = 0;
    let mut previous_cr = false;
    let prefix = (context.start < range.start).then_some(b'\r');
    let suffix = (context.end > range.end).then_some(b'\n');
    for byte in prefix.into_iter().chain(replacement.bytes()).chain(suffix) {
        if byte == b'\r' || byte == b'\n' && !previous_cr {
            inserted_lines += 1;
        }
        previous_cr = byte == b'\r';
    }
    SourceLineChange {
        start_line: start + 1,
        end_line: end + 1,
        inserted_lines,
        start_at_line_start: source.line_to_byte(start) == context.start,
        end_at_line_start: source.line_to_byte(end) == context.end,
    }
}

pub(super) fn inverse(
    change: SourceLineChange,
    source: &ropey::Rope,
    range: std::ops::Range<usize>,
    replacement: &str,
) -> SourceLineChange {
    let context = crlf_context(source, &range, replacement);
    SourceLineChange {
        start_line: change.start_line,
        end_line: change.start_line + change.inserted_lines,
        inserted_lines: change.end_line.saturating_sub(change.start_line),
        start_at_line_start: change.start_at_line_start,
        end_at_line_start: if context.end > range.end {
            true
        } else if replacement.is_empty() {
            context.start < range.start || change.start_at_line_start
        } else {
            replacement.ends_with('\r') || replacement.ends_with('\n')
        },
    }
}

fn crlf_context(
    source: &ropey::Rope,
    range: &std::ops::Range<usize>,
    replacement: &str,
) -> std::ops::Range<usize> {
    let before_cr = range.start > 0 && source.byte(range.start - 1) == b'\r';
    let after_lf = source.get_byte(range.end) == Some(b'\n');
    let include_before = before_cr
        && (source.get_byte(range.start) == Some(b'\n')
            || replacement.starts_with('\n')
            || replacement.is_empty() && after_lf);
    let include_after = after_lf
        && (range.end > range.start && source.byte(range.end - 1) == b'\r'
            || replacement.ends_with('\r')
            || replacement.is_empty() && before_cr);
    // Undo may cut a CRLF created by the edit; both old and new pairs need context.
    range.start.saturating_sub(usize::from(include_before))..range.end + usize::from(include_after)
}
