use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tundra_sdk::web::{DOWNLOAD_LIMIT, Download, DownloadState, Library, Transfer};

#[derive(Debug, PartialEq, Eq)]
pub enum Prompt {
    Save(usize),
    Dismiss(usize),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Open {
    Show(PathBuf),
    ChooseDestination,
}

pub(crate) fn alternate_name(requested: &Path, collisions: u64) -> Option<OsString> {
    let mut name = requested.file_stem()?.to_os_string();
    name.push(format!(" ({})", collisions.checked_add(1)?));
    if let Some(extension) = requested.extension() {
        name.push(".");
        name.push(extension);
    }
    Some(name)
}

pub(super) fn record(library: &mut Arc<Library>, path: PathBuf) -> bool {
    // JSON cannot round-trip non-Unicode paths. The native download itself stays usable.
    if !path.is_absolute() || path.to_str().is_none() || library.downloads.first() == Some(&path) {
        return false;
    }
    let downloads = &mut Arc::make_mut(library).downloads;
    downloads.retain(|saved| saved != &path);
    downloads.insert(0, path);
    downloads.truncate(DOWNLOAD_LIMIT);
    true
}

pub fn saved_transfers(data: &Library) -> Vec<Transfer> {
    data.downloads
        .iter()
        .rev()
        .enumerate()
        .map(|(i, path)| Transfer {
            info: Download {
                id: format!("saved-{i}"),
                url: String::new(),
                name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                received: 0,
                total: None,
                state: DownloadState::Finished(path.clone()),
            },
            saved: Some(path.clone()),
            target: None,
            saving: false,
            speed: 0,
            failure: None,
        })
        .collect()
}

#[derive(Default)]
pub struct Downloads {
    samples: HashMap<String, (Instant, u64)>,
}

impl Downloads {
    pub fn update(
        &mut self,
        transfers: &mut Vec<Transfer>,
        info: Download,
        now: Instant,
    ) -> Option<Prompt> {
        let before = transfers.len();
        let index = if let Some(index) = transfers.iter().position(|t| t.info.id == info.id) {
            let t = &mut transfers[index];
            if t.saved.is_some()
                || matches!(
                    t.info.state,
                    DownloadState::Cancelled | DownloadState::Failed
                )
            {
                return None;
            }
            let sample = self
                .samples
                .entry(info.id.clone())
                .or_insert((now, info.received));
            let elapsed = now.duration_since(sample.0);
            if elapsed >= Duration::from_millis(250) {
                t.speed =
                    (info.received.saturating_sub(sample.1) as f64 / elapsed.as_secs_f64()) as u64;
                *sample = (now, info.received);
            }
            t.info = info;
            index
        } else {
            let index = transfers.len();
            self.samples.insert(info.id.clone(), (now, info.received));
            transfers.push(Transfer {
                info,
                target: None,
                saved: None,
                failure: None,
                saving: false,
                speed: 0,
            });
            index
        };
        let t = &transfers[index];
        if !matches!(t.info.state, DownloadState::InProgress) {
            self.samples.remove(&t.info.id);
        }
        if matches!(
            t.info.state,
            DownloadState::Failed | DownloadState::Cancelled
        ) {
            Some(Prompt::Dismiss(index))
        } else if index == before {
            Some(Prompt::Save(index))
        } else {
            None
        }
    }

    pub fn cancel(&mut self, transfers: &mut [Transfer], id: &str) {
        self.samples.remove(id);
        if let Some(t) = transfers.iter_mut().find(|t| t.info.id == id) {
            cancel(t);
        }
    }

    pub fn cancel_all(&mut self, transfers: &mut [Transfer]) {
        self.samples.clear();
        for transfer in transfers {
            cancel(transfer);
        }
    }
}

fn cancel(t: &mut Transfer) {
    if t.saved.is_none() && t.info.state != DownloadState::Failed {
        t.info.state = DownloadState::Cancelled;
        t.saving = false;
    }
}

pub fn open(transfer: &Transfer) -> Option<Open> {
    if let Some(path) = &transfer.saved {
        return Some(Open::Show(path.clone()));
    }
    transfer
        .can_choose_path()
        .then_some(Open::ChooseDestination)
}

pub fn pending(transfer: &Transfer) -> bool {
    transfer.target.is_some()
        && transfer.saved.is_none()
        && matches!(
            transfer.info.state,
            DownloadState::InProgress | DownloadState::Finished(_)
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(received: u64) -> Download {
        Download {
            id: "1".into(),
            name: "file".into(),
            url: String::new(),
            received,
            total: None,
            state: DownloadState::InProgress,
        }
    }

    #[test]
    fn prompt_once_sample_speed_and_ignore_late_events_after_cancel() {
        let mut state = Downloads::default();
        let mut list = vec![];
        let now = Instant::now();
        assert_eq!(
            state.update(&mut list, progress(2), now),
            Some(Prompt::Save(0))
        );
        assert!(!pending(&list[0]));
        assert_eq!(open(&list[0]), Some(Open::ChooseDestination));
        list[0].target = Some("file".into());
        assert!(pending(&list[0]));
        assert_eq!(open(&list[0]), None);
        assert_eq!(
            state.update(&mut list, progress(10), now + Duration::from_millis(150)),
            None
        );
        assert_eq!(list[0].speed, 0);
        assert_eq!(
            state.update(&mut list, progress(12), now + Duration::from_millis(250)),
            None
        );
        assert_eq!(list[0].speed, 40);
        state.cancel(&mut list, "1");
        assert_eq!(state.update(&mut list, progress(14), now), None);
        assert!(!pending(&list[0]));
        assert_eq!(list[0].info.state, DownloadState::Cancelled);
        assert!(state.samples.is_empty());
    }

    #[test]
    fn only_the_published_path_opens() {
        let mut list = vec![];
        Downloads::default().update(
            &mut list,
            Download {
                state: DownloadState::Finished("staging".into()),
                ..progress(10)
            },
            Instant::now(),
        );
        assert_eq!(open(&list[0]), Some(Open::ChooseDestination));
        list[0].saved = Some("published".into());
        assert_eq!(open(&list[0]), Some(Open::Show("published".into())));
    }

    #[test]
    fn failed_transfers_do_not_reopen_the_picker() {
        let mut state = Downloads::default();
        let mut list = vec![];
        let now = Instant::now();
        state.update(&mut list, progress(0), now);
        let failed = Download {
            state: DownloadState::Failed,
            ..progress(0)
        };
        assert_eq!(
            state.update(&mut list, failed, now),
            Some(Prompt::Dismiss(0))
        );
        state.cancel_all(&mut list);
        assert_eq!(list[0].info.state, DownloadState::Failed);
        assert_eq!(state.update(&mut list, progress(10), now), None);
        assert!(!list[0].can_choose_path());
        assert_eq!(open(&list[0]), None);
    }
}
