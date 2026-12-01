//! Run with `cargo run --locked -p ui --example terminal_images -- [samples]`.
//! Measures synchronous rendering to a memory writer, not worker or emulator latency.
//! Each case uses 64×64 images in a 146×46-cell viewport. Scrolling shifts them one
//! row without clipping. Adjacent text changes one cell next to the first image.

use std::cell::RefCell;
use std::io::{self, Write};
use std::rc::Rc;
use std::time::{Duration, Instant};

use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::{Terminal, TerminalOptions, Viewport};
use ui::{EditorGraphicsProtocol, EditorImagePicker, TerminalGraphicsProbe, TerminalImageCache};
use workspace_protocol::Image;

#[path = "../../../scripts/tests/fixtures/terminal_images.rs"]
mod fixtures;
use fixtures::{CELL_SIZE, SAMPLES, VIEWPORT, images};

#[derive(Clone, Default)]
struct Output(Rc<RefCell<Vec<u8>>>);

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Screen {
    terminal: Terminal<CrosstermBackend<Output>>,
    output: Output,
}

#[derive(Default)]
struct Sample {
    elapsed: Duration,
    terminal_bytes: usize,
    kitty_bytes: usize,
    upload_bytes: usize,
    encodes: usize,
    uploads: usize,
}

fn screen() -> Screen {
    let output = Output::default();
    let terminal = Terminal::with_options(
        CrosstermBackend::new(output.clone()),
        TerminalOptions {
            viewport: Viewport::Fixed(VIEWPORT),
        },
    )
    .unwrap();
    Screen { terminal, output }
}

fn draw(
    screen: &mut Screen,
    cache: &mut TerminalImageCache,
    images: &[Image],
    picker: &EditorImagePicker,
    text: &str,
) -> Sample {
    let start = Instant::now();
    let mut encodes = 0;
    screen
        .terminal
        .draw(|frame| {
            frame.render_widget(text, Rect::new(1, 2, 1, 1));
            cache.render_workspace_with(
                frame,
                VIEWPORT,
                images,
                picker,
                Color::Reset,
                Some(&mut |request| {
                    encodes += 1;
                    Some(request.encode())
                }),
            );
        })
        .unwrap();
    screen
        .terminal
        .backend_mut()
        .write_all(&cache.take_cleanup())
        .unwrap();
    let elapsed = start.elapsed();
    let mut bytes = screen.output.0.borrow_mut();
    let mut sample = Sample {
        elapsed,
        terminal_bytes: bytes.len(),
        encodes,
        ..Sample::default()
    };
    count_kitty(std::str::from_utf8(&bytes).unwrap(), &mut sample);
    bytes.clear();
    sample
}

fn count_kitty(mut output: &str, sample: &mut Sample) {
    let mut uploading = false;
    while let Some((_, body)) = output.split_once("\x1b_G") {
        let (packet, rest) = body.split_once("\x1b\\").unwrap();
        let packet_len = 3 + packet.len() + 2;
        let controls = packet.split(';').next().unwrap().split(',');
        if controls.clone().any(|key| matches!(key, "a=t" | "a=T")) {
            sample.uploads += 1;
            uploading = true;
        }
        sample.kitty_bytes += packet_len;
        if uploading {
            sample.upload_bytes += packet_len;
            uploading = controls.clone().any(|key| key == "m=1");
        }
        output = rest;
    }
}

fn report(fixture: &str, count: u16, phase: &str, samples: &mut [Sample]) {
    samples.sort_unstable_by_key(|sample| sample.elapsed);
    let n = samples.len();
    let percentile = |p: usize| samples[(n * p).div_ceil(100) - 1].elapsed.as_secs_f64() * 1000.0;
    let mean =
        |field: fn(&Sample) -> usize| samples.iter().map(field).sum::<usize>() as f64 / n as f64;
    println!(
        "{fixture},{count},{phase},{n},{:.4},{:.4},{:.2},{:.2},{:.2},{:.2},{:.2}",
        percentile(50),
        percentile(95),
        mean(|sample| sample.terminal_bytes),
        mean(|sample| sample.kitty_bytes),
        mean(|sample| sample.upload_bytes),
        mean(|sample| sample.encodes),
        mean(|sample| sample.uploads),
    );
}

fn main() {
    let samples = std::env::args().nth(1).map_or(SAMPLES, |value| {
        value.parse::<usize>().expect("samples must be a number")
    });
    assert!(samples > 0, "samples must be positive");
    let probe = TerminalGraphicsProbe::from_terminal_capabilities(
        EditorGraphicsProtocol::Kitty,
        CELL_SIZE[0],
        CELL_SIZE[1],
        false,
        false,
    );
    let picker = probe.picker().unwrap();
    println!(
        "fixture,images,phase,samples,p50_ms,p95_ms,mean_terminal_bytes,mean_kitty_bytes,mean_upload_bytes,mean_encodes,mean_uploads"
    );
    for (fixture, repeated) in [("repeated", true), ("unique", false)] {
        for count in [1, 32, 128] {
            let images = images(count, repeated);
            let mut moved = images.clone();
            for image in &mut moved {
                image.area.y -= 1;
                image.visible[0] = image.area;
            }
            let mut cold = Vec::with_capacity(samples);
            for _ in 0..samples {
                let sample = draw(
                    &mut screen(),
                    &mut TerminalImageCache::default(),
                    &images,
                    picker,
                    "a",
                );
                assert!(sample.uploads >= if repeated { 1 } else { usize::from(count) });
                cold.push(sample);
            }
            report(fixture, count, "cold", &mut cold);

            let mut screen = screen();
            let mut cache = TerminalImageCache::default();
            draw(&mut screen, &mut cache, &images, picker, "a");
            draw(&mut screen, &mut cache, &images, picker, "a");
            let mut warm = (0..samples)
                .map(|_| draw(&mut screen, &mut cache, &images, picker, "a"))
                .collect::<Vec<_>>();
            report(fixture, count, "warm", &mut warm);

            let mut adjacent = (0..samples)
                .map(|index| {
                    let text = if index % 2 == 0 { "b" } else { "a" };
                    draw(&mut screen, &mut cache, &images, picker, text)
                })
                .collect::<Vec<_>>();
            report(fixture, count, "adjacent", &mut adjacent);

            let text = if samples % 2 == 0 { "a" } else { "b" };
            let mut scroll = (0..samples)
                .map(|index| {
                    let images = if index % 2 == 0 { &moved } else { &images };
                    draw(&mut screen, &mut cache, images, picker, text)
                })
                .collect::<Vec<_>>();
            report(fixture, count, "scroll", &mut scroll);
        }
    }
}
