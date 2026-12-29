use super::Outcome;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, Instant},
};
use tundra_sdk::{
    Close,
    document::{self, commands::EditorMenuAction, script, text},
    files, msg,
};

pub(super) fn picker(pending: bool) -> Outcome {
    use tundra_sdk::media::{Control, Player};
    let player = Player {
        picker: pending.then_some(files::PickMode::Folder),
        ..Default::default()
    };
    if player.enabled(Control::Open) {
        Ok(msg!("app-example-picker-open").into())
    } else {
        Err(msg!("app-example-picker-pending").into())
    }
}

pub(super) fn filename(invalid: bool) -> Outcome {
    let name = if invalid {
        "../draft.md"
    } else {
        "雪-Cafe\u{301}.md"
    };
    if files::valid_child_name(name) {
        Ok(msg!("app-example-files-result", name = name).into())
    } else {
        Err(msg!("app-example-files-invalid", name = name).into())
    }
}

pub(super) fn associations(single_suffix: bool) -> Outcome {
    use tundra_sdk::associations::{FileHandler, match_extension};
    let rules = BTreeMap::from([
        ("mp3".into(), FileHandler::Music),
        ("mp4".into(), FileHandler::Video),
        (
            "live.mp3".into(),
            FileHandler::Command("mpv --no-video {file}".into()),
        ),
    ]);
    let name = if single_suffix {
        "Demo.mp3"
    } else {
        "Demo.LIVE.MP3"
    };
    match (
        match_extension(Path::new(name), &rules),
        match_extension(Path::new("Demo.mp4"), &rules),
    ) {
        (Some(FileHandler::Command(command)), _) => Ok(msg!(
            "app-example-associations-command",
            name = name,
            command = command.as_str()
        )
        .into()),
        (Some(FileHandler::Music), Some(FileHandler::Video)) => {
            Ok(msg!("app-example-associations-music", name = name).into())
        }
        _ => unreachable!(),
    }
}

pub(super) fn archive(compressed: bool) -> Outcome {
    use files::archive::{ArchiveFormat, default_extract_name};
    let path = Path::new(if compressed {
        "photos.tar.gz"
    } else {
        "notes.zip"
    });
    let format = ArchiveFormat::from_path(path).unwrap();
    let folder = default_extract_name(path).unwrap();
    let key = if format.supports_password() {
        "app-example-archive-password"
    } else {
        "app-example-archive-plain"
    };
    Ok(msg!(
        key,
        folder = folder.to_string_lossy().as_ref(),
        ext = format.extension()
    )
    .into())
}

pub(super) fn transfer(readonly: bool) -> Outcome {
    let paths = BTreeSet::from(["a.txt".into(), "b.txt".into()]);
    let selected = files::Selected::Explicit(&paths);
    let destination = files::ExplorerQuickLocation::volume("backup", "USB", "USB");
    let attributes = files::properties::Attributes {
        readonly,
        ..Default::default()
    };
    if attributes.readonly {
        return Err(msg!("app-example-transfer-readonly", target = destination.label).into());
    }
    Ok(msg!(
        "app-example-transfer-result",
        count = selected.count(),
        target = destination.label
    )
    .into())
}

pub(super) fn close(dirty: bool) -> Outcome {
    let mut session = document::Session::default();
    session.document.dirty = dirty;
    if session.request_close() == Close::Wait {
        Err(msg!("app-example-document-wait").into())
    } else {
        Ok(msg!("app-example-document-allow").into())
    }
}

pub(super) fn editing(readonly: bool) -> Outcome {
    let access = if readonly {
        document::files::Access::ReadOnly
    } else {
        document::files::Access::Editable
    };
    let snapshot = document::Snapshot {
        selected: true,
        read_only: access == document::files::Access::ReadOnly,
        ..Default::default()
    };
    if snapshot.allows(EditorMenuAction::Cut) {
        Ok(msg!("app-example-editing-cut").into())
    } else {
        Err(msg!("app-example-editing-copy").into())
    }
}

pub(super) fn search(changed: bool) -> Outcome {
    let mut text = String::from("雪 / Cafe\u{301}");
    let edit = document::search::Replacement {
        range: 0.."雪".len(),
        original: "雪".into(),
        replacement: "冰".into(),
    };
    let preview = document::search::Preview::new(1, 7, edit);
    if !preview.current(1, Some(if changed { 8 } else { 7 })) {
        return Err(msg!("app-example-search-stale").into());
    }
    text.replace_range(preview.data.range, &preview.data.replacement);
    Ok(msg!("app-example-search-result", text = text).into())
}

pub(super) fn text(windows: bool) -> Outcome {
    use document::dialog::Change;
    let change = if windows {
        Change::Encoding(text::TextEncoding::Utf16Le, true)
    } else {
        Change::Ending(text::LineEnding::Lf)
    };
    let mut encoding = text::TextEncoding::Utf8.label(false);
    let mut ending = text::LineEnding::CrLf;
    match change {
        Change::Encoding(value, bom) => encoding = value.label(bom),
        Change::Ending(value) => ending = value,
        _ => {}
    }
    let line = ending.as_str().escape_default().to_string();
    Ok(msg!(
        "app-example-text-result",
        encoding = encoding,
        ending = line
    )
    .into())
}

pub(super) fn cursor(fast: bool) -> Outcome {
    let prefs = document::cursor::Preferences {
        enabled: true,
        delay_ms: if fast { 10 } else { 500 },
        ramp_ms: 1000,
        horizontal: if fast { 32 } else { 5 },
        vertical: 10,
    }
    .normalized();
    Ok(msg!(
        "app-example-cursor-result",
        delay = prefs.delay_ms,
        x = prefs.horizontal,
        y = prefs.vertical
    )
    .into())
}

pub(super) fn script(other: bool) -> Outcome {
    let line = if other {
        "#!/usr/bin/env python3"
    } else {
        "#!/usr/bin/env -S bash -e"
    };
    let header = script::ScriptHeader::parse(line, |source| {
        Some(source.split_whitespace().map(String::from).collect())
    });
    let sources = script::ScriptSources::Matching {
        extensions: &["sh"],
        interpreters: &["bash"],
    };
    if sources.accepts(None, &header) {
        Ok(msg!("app-example-script-accepted").into())
    } else {
        Err(msg!("app-example-script-rejected").into())
    }
}

pub(super) fn breakpoint(delete: bool) -> Outcome {
    let edit = text::SourceLineChange::from_vim(4, 4, if delete { -3 } else { 2 }, 1);
    match edit.remap_line(5) {
        Some(line) => Ok(msg!("app-example-breakpoint-result", line = line).into()),
        None => Ok(msg!("app-example-breakpoint-removed").into()),
    }
}

pub(super) fn config(changed: bool) -> Outcome {
    let draft = document::config::ConfigDraft {
        expected_content: Some("port=8000".into()),
        path: "demo.conf".into(),
        content: "port=8001".into(),
        validator: "port".into(),
        service: None,
        scope: "demo".into(),
    };
    let current = if changed { "port=9000" } else { "port=8000" };
    if draft.expected_content.as_deref() != Some(current) {
        return Err(msg!("app-example-config-changed", value = current).into());
    }
    Ok(msg!(
        "app-example-config-result",
        old = current,
        new = draft.content
    )
    .into())
}

pub(super) fn recovery(retry: bool) -> Outcome {
    let mut schedule = document::recovery::Schedule::default();
    let now = Instant::now();
    schedule.mark_dirty(now);
    let later = now + Duration::from_secs(5);
    if retry {
        schedule.mark_pending(later);
        let age = later.duration_since(schedule.dirty_since.unwrap());
        Err(msg!("app-example-recovery-pending", seconds = age.as_secs()).into())
    } else {
        schedule.written(later);
        let elapsed = schedule.last_write().unwrap().duration_since(now);
        Ok(msg!("app-example-recovery-saved", seconds = elapsed.as_secs()).into())
    }
}
