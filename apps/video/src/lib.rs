#![doc = include_str!("../README.md")]
pub mod playback;

use std::path::{Path, PathBuf};
use tundra_sdk::{
    App, Close, Instance, Launch, RequestId, Template, associations::VIDEO_EXTENSIONS,
    files::PickMode,
};

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/catalog.ftl"),
    chinese: include_str!("../locales/zh-CN/catalog.ftl"),
};

pub struct VideoTemplate;

impl Template for VideoTemplate {
    type Page<'a> = Page<'a>;
    type Event = Event;
    type Effect = Effect;
}

pub struct Page<'a> {
    pub path: Option<&'a Path>,
    pub index: usize,
    pub count: usize,
}

pub enum Event {
    Pick,
    Picked(RequestId, Vec<PathBuf>),
    Open(Vec<PathBuf>),
    Previous,
    Next,
    Finished,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Pick(RequestId, PickMode),
    Load(PathBuf),
}

#[derive(Default, Clone, PartialEq, Eq)]
struct Video {
    paths: Vec<PathBuf>,
    index: usize,
    request: RequestId,
    pending: Option<RequestId>,
}

pub fn create() -> Instance<VideoTemplate> {
    Instance::new(Video::default())
}

impl App<VideoTemplate> for Video {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        Vec::new()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Pick => {
                self.request += 1;
                self.pending = Some(self.request);
                let accept = VIDEO_EXTENSIONS
                    .iter()
                    .map(|suffix| format!(".{suffix}"))
                    .collect::<Vec<_>>()
                    .join(",");
                return vec![Effect::Pick(
                    self.request,
                    PickMode::Files {
                        multiple: true,
                        accept,
                    },
                )];
            }
            Event::Picked(id, paths) if self.pending == Some(id) => {
                self.pending = None;
                return self.update(Event::Open(paths));
            }
            Event::Open(paths) if !paths.is_empty() => {
                self.paths = paths;
                self.index = 0;
            }
            Event::Next | Event::Finished if self.index + 1 < self.paths.len() => self.index += 1,
            Event::Previous if self.index > 0 => self.index -= 1,
            _ => return Vec::new(),
        }
        vec![Effect::Load(self.paths[self.index].clone())]
    }

    fn page(&self) -> Page<'_> {
        Page {
            path: self.paths.get(self.index).map(PathBuf::as_path),
            index: self.index,
            count: self.paths.len(),
        }
    }

    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_and_queue_preserve_order_and_ignore_late_results() {
        let mut app = create();
        let pick = app.update(Event::Pick);
        let [
            Effect::Pick(
                id,
                PickMode::Files {
                    multiple: true,
                    accept,
                },
            ),
        ] = &pick[..]
        else {
            panic!()
        };
        assert!(accept.contains(".mp4") && !accept.contains(".mp3"));
        let paths = vec![PathBuf::from("first.MP4"), "第二.mkv".into()];
        assert!(app.update(Event::Picked(id + 1, paths.clone())).is_empty());
        assert_eq!(
            app.update(Event::Picked(*id, paths.clone())),
            [Effect::Load(paths[0].clone())]
        );
        assert_eq!(
            app.update(Event::Finished),
            [Effect::Load(paths[1].clone())]
        );
        assert!(app.update(Event::Finished).is_empty());
        assert_eq!(
            app.update(Event::Previous),
            [Effect::Load(paths[0].clone())]
        );
        assert!(
            app.update(Event::Picked(*id, vec!["old.mp4".into()]))
                .is_empty()
        );
        assert_eq!(app.page().count, 2);
    }
}
