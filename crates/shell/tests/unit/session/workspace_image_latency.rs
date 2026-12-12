//! Run with `cargo test -p shell --lib managed_workspace_image_latency -- --ignored --nocapture`.
//! Measures encoding and drawing to an in-memory terminal backend, not emulator latency.

use super::*;
use crate::process_host::event_loop;
use ratatui::{Terminal, backend::TestBackend, style::Color};
use watchdog::{AppCriticality, AppDescriptor, AppId, WatchdogConfig, WatchdogRuntime};

#[path = "../../../../../scripts/tests/fixtures/terminal_images.rs"]
mod fixtures;
use fixtures::{CELL_SIZE, SAMPLES, VIEWPORT, images};

fn image_worker() -> (
    tempfile::TempDir,
    WatchdogRuntime,
    ManagedTaskGroup,
    ui::TerminalGraphicsProbe,
) {
    let dir = tempfile::tempdir().unwrap();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        dir.path().join("reports"),
        dir.path().join("fallback"),
        dir.path().join("data"),
        "workspace-image-stream",
        "test",
    ))
    .unwrap();
    let app = process
        .register_app(AppDescriptor::new(
            AppId::from_static("shell"),
            "Shell",
            "test",
            AppCriticality::Optional,
        ))
        .unwrap();
    let group = app.task_group("images");
    let probe = ui::TerminalGraphicsProbe::from_terminal_capabilities(
        ui::EditorGraphicsProtocol::Kitty,
        CELL_SIZE[0],
        CELL_SIZE[1],
        false,
        false,
    );
    (dir, runtime, group, probe)
}

#[test]
fn changing_frames_and_crops_present_completed_images_without_crossing_documents() {
    let (_dir, runtime, group, probe) = image_worker();
    let mut pane = PaneImages::default();
    let mut terminal = Terminal::new(TestBackend::new(20, 8)).unwrap();
    let mut draw = |pane: &mut PaneImages, image: &workspace_protocol::Image| {
        let finished = terminal
            .draw(|frame| {
                frame.buffer_mut()[(2, 2)].set_symbol("▀");
                pane.render(
                    frame,
                    frame.area(),
                    std::slice::from_ref(image),
                    probe.picker().unwrap(),
                    Color::Black,
                    Some(&group),
                );
            })
            .unwrap();
        finished.buffer[(2, 2)].symbol().to_string()
    };
    let wait = |pane: &PaneImages| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !pane.ready() {
            assert!(Instant::now() < deadline, "preview never completed");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let mut image = images(1, false).pop().unwrap();
    image.preview_id = Some(10);
    image.source[2] = 48;
    assert_eq!(draw(&mut pane, &image), " ");
    let mut expected_cleanup = String::new();
    for offset in 1..=4 {
        wait(&pane);
        image.source[0] = offset;
        let next = draw(&mut pane, &image);
        let uploads = std::mem::take(&mut pane.kitty_uploads);
        assert_eq!(uploads.len(), 1, "{offset}: expected one image upload");
        let (_, upload) = uploads[0].split_once("i=").unwrap();
        let (id, controls) = upload.split_once(',').unwrap();
        assert!(controls.starts_with("a=t,"));
        assert_eq!(next, format!("\x1b_Gq=2,a=p,i={id},p=1,c=8,r=4,C=1\x1b\\ "));
        assert_eq!(pane.cache.take_cleanup(), expected_cleanup.as_bytes());
        expected_cleanup = format!("\x1b_Ga=d,d=I,i={id}\x1b\\");
    }
    wait(&pane);
    image.image_id += 1;
    image.rgba = [180, 32, 4, 255].repeat(64 * 64).into();
    assert!(draw(&mut pane, &image).contains("a=p,"));
    wait(&pane);
    let displayed = draw(&mut pane, &image);
    assert!(displayed.contains("a=p,"));
    assert_eq!(pane.kitty_uploads.len(), 2);
    pane.kitty_uploads.clear();
    assert_eq!(draw(&mut pane, &image), displayed);
    assert!(pane.kitty_uploads.is_empty());
    assert!(pane.requests.is_empty());
    pane.cache.take_cleanup();
    image.image_id += 1;
    image.preview_id = Some(11);
    assert_eq!(draw(&mut pane, &image), " ");
    assert!(!pane.cache.take_cleanup().is_empty());
    wait(&pane);
    image.image_id += 1;
    image.preview_id = Some(12);
    assert_eq!(draw(&mut pane, &image), " ");
    drop(pane);
    runtime.shutdown().unwrap();
}

#[test]
#[ignore = "measures native image worker latency"]
fn managed_workspace_image_latency() {
    platform::task_events::install_notifier(event_loop::wake);
    let (_dir, runtime, group, probe) = image_worker();
    let picker = probe.picker().unwrap();

    println!("fixture,images,samples,first_p50_ms,first_p95_ms,all_p50_ms,all_p95_ms,mean_draws");
    for (fixture, repeated) in [("repeated", true), ("unique", false)] {
        for count in [1, 32, 128] {
            let images = images(count, repeated);
            let mut first_samples = Vec::new();
            let mut all_samples = Vec::new();
            let mut draws = 0;
            for _ in 0..SAMPLES {
                let mut pane = PaneImages::default();
                let mut terminal =
                    Terminal::new(TestBackend::new(VIEWPORT.width, VIEWPORT.height)).unwrap();
                let mut first = None;
                let start = Instant::now();
                let deadline = start + Duration::from_secs(5);
                loop {
                    let finished = terminal
                        .draw(|frame| {
                            pane.render(
                                frame,
                                VIEWPORT,
                                &images,
                                picker,
                                Color::Reset,
                                Some(&group),
                            );
                        })
                        .unwrap();
                    let elapsed = start.elapsed();
                    draws += 1;
                    let visible = images
                        .iter()
                        .filter(|image| {
                            finished.buffer[(image.area.x, image.area.y)]
                                .symbol()
                                .contains('\u{10eeee}')
                        })
                        .count();
                    if visible > 0 {
                        first.get_or_insert(elapsed);
                    }
                    if visible == images.len() {
                        first_samples.push(first.unwrap());
                        all_samples.push(elapsed);
                        break;
                    }
                    loop {
                        let generation = event_loop::generation();
                        if pane.ready() {
                            break;
                        }
                        let time_left = deadline.saturating_duration_since(Instant::now());
                        assert!(!time_left.is_zero(), "image worker did not finish");
                        event_loop::wait_since(generation, time_left);
                    }
                }
            }
            first_samples.sort_unstable();
            all_samples.sort_unstable();
            let percentile = |samples: &[Duration], p: usize| {
                samples[(samples.len() * p).div_ceil(100) - 1].as_secs_f64() * 1000.0
            };
            println!(
                "{fixture},{count},{SAMPLES},{:.4},{:.4},{:.4},{:.4},{:.2}",
                percentile(&first_samples, 50),
                percentile(&first_samples, 95),
                percentile(&all_samples, 50),
                percentile(&all_samples, 95),
                draws as f64 / SAMPLES as f64,
            );
        }
    }
    runtime.shutdown().unwrap();
}
