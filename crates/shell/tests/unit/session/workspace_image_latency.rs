//! Run with `cargo test -p shell --lib managed_workspace_image_latency -- --ignored --nocapture`.
//! Measures encoding and drawing to an in-memory terminal backend, not emulator latency.

use super::*;
use crate::process_host::event_loop;
use ratatui::{Terminal, backend::TestBackend, style::Color};
use watchdog::{AppCriticality, AppDescriptor, AppId, WatchdogConfig, WatchdogRuntime};

#[path = "../../../../../scripts/tests/fixtures/terminal_images.rs"]
mod fixtures;
use fixtures::{CELL_SIZE, SAMPLES, VIEWPORT, images};

#[test]
#[ignore = "measures native image worker latency"]
fn managed_workspace_image_latency() {
    platform::task_events::install_notifier(event_loop::wake);
    let dir = tempfile::tempdir().unwrap();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        dir.path().join("reports"),
        dir.path().join("fallback"),
        dir.path().join("data"),
        "workspace-image-latency",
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
