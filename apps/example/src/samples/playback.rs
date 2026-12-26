use super::Outcome;
use std::time::Duration;
use tundra_sdk::{
    document::video,
    media::{Control, Player, Snapshot, Status},
    msg, web,
};

pub(super) fn seek(stopped: bool) -> Outcome {
    let mut player = Player::default();
    player.replace(Snapshot {
        queue: vec!["demo.wav".into()].into(),
        current: Some(0),
        duration: Some(Duration::from_secs(120)),
        status: if stopped {
            Status::Stopped
        } else {
            Status::Playing
        },
        ..Default::default()
    });
    if !player.enabled(Control::Seek) {
        return Err(msg!("app-example-media-stopped").into());
    }
    let mut state = player.snapshot.clone();
    state.position = state.duration.unwrap() / 2;
    player.replace(state);
    Ok(msg!(
        "app-example-media-result",
        seconds = player.snapshot.position.as_secs(),
        revision = player.revision
    )
    .into())
}

pub(super) fn output(default: bool) -> Outcome {
    let mut player = Player {
        devices_open: true,
        ..Default::default()
    };
    player.replace(Snapshot {
        devices: vec!["USB".into(), "HDMI".into()],
        device: (!default).then_some(1),
        ..Default::default()
    });
    Ok(msg!(
        "app-example-output-result",
        position = player.cursor() + 1,
        total = player.list_len()
    )
    .into())
}

pub(super) fn video(muted: bool) -> Outcome {
    let mut playback = video::Playback::new(Duration::from_secs(90), true);
    playback.muted = muted;
    Ok(msg!(
        "app-example-video-result",
        saved = playback.volume,
        output = playback.output_volume()
    )
    .into())
}

pub(super) fn url(local: bool) -> Outcome {
    let url = if local {
        web::web_url("file:///demo.txt")
    } else {
        web::search_url("https://example.org/", "雪 & ice")
    };
    url.map(|value| msg!("app-example-web-result", url = value).into())
        .ok_or_else(|| msg!("app-example-web-invalid").into())
}

pub(super) fn tabs(disabled: bool) -> Outcome {
    let mut library = web::Library {
        restore_tabs: !disabled,
        last_tabs: vec![
            "https://example.org/".into(),
            "https://example.org/docs".into(),
        ],
        ..Default::default()
    };
    library.limit_records();
    Ok(msg!("app-example-tabs-result", count = library.last_tabs.len()).into())
}

pub(super) fn download(saving: bool) -> Outcome {
    let transfer = web::Transfer {
        info: web::Download {
            id: "sample".into(),
            url: "https://example.org/demo.txt".into(),
            name: "demo.txt".into(),
            received: 512,
            total: Some(1024),
            state: web::DownloadState::InProgress,
        },
        target: None,
        saved: None,
        failure: None,
        speed: 0,
        saving,
    };
    if transfer.can_choose_path() {
        Ok(msg!("app-example-download-result", name = transfer.info.name).into())
    } else {
        Err(msg!("app-example-download-busy").into())
    }
}

pub(super) fn engine(busy: bool) -> Outcome {
    let engine = web::Engine {
        busy,
        can_rollback: true,
        ..Default::default()
    };
    if engine.permits(web::Request::Rollback) {
        Ok(msg!("app-example-engine-allowed").into())
    } else {
        Err(msg!("app-example-engine-busy").into())
    }
}
