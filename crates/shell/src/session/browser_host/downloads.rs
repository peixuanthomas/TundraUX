use super::*;
use browser_runtime::Download;
use ui::browser::Transfer;

pub(super) fn saved_transfers(data: &BrowserData) -> Vec<Transfer> {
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

impl BrowserHost {
    pub(super) fn download(&mut self, v: &mut BrowserView, info: Download) {
        let now = Instant::now();
        let index = if let Some(index) = v.transfers.iter().position(|t| t.info.id == info.id) {
            let t = &mut v.transfers[index];
            if t.saved.is_some()
                || matches!(
                    t.info.state,
                    DownloadState::Cancelled | DownloadState::Failed
                )
            {
                return;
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
            let index = v.transfers.len();
            self.samples.insert(info.id.clone(), (now, info.received));
            v.transfers.push(Transfer {
                info,
                target: None,
                saved: None,
                failure: None,
                saving: false,
                speed: 0,
            });
            self.prompts.push_back(Prompt::Save(index));
            index
        };
        let t = &v.transfers[index];
        if !matches!(t.info.state, DownloadState::InProgress) {
            self.samples.remove(&t.info.id);
        }
        if matches!(
            t.info.state,
            DownloadState::Failed | DownloadState::Cancelled
        ) && v.panel == Panel::Save(index)
        {
            v.panel_to(Panel::Downloads, Control::Close);
        }
    }

    /// A completed staging file is still private until the picker supplies a destination.
    pub(super) fn poll_downloads(
        &mut self,
        page: &mut BrowserPageState,
        watchdog: &AppWatchdog,
    ) -> bool {
        let v = &mut page.view;
        let mut changed = false;
        let mut failed_delivery = None;
        for transfer in &mut v.transfers {
            if transfer.saved.is_some() {
                continue;
            }
            let id = &transfer.info.id;
            let error = if let Some(worker) = self.deliveries.get(id) {
                let Some(result) = worker.poll() else {
                    continue;
                };
                let cancelled = worker.cancel.is_cancelled();
                self.deliveries.remove(id);
                changed = true;
                transfer.saving = false;
                match result {
                    Ok(path) => {
                        page.dirty |= update_library(
                            &mut page.app,
                            &mut v.data,
                            web::Event::Published(path.clone()),
                        ) == Some(web::Effect::Save);
                        transfer.saved = Some(path);
                        continue;
                    }
                    Err(_) if cancelled => {
                        transfer.info.state = DownloadState::Cancelled;
                        page.commands.push_back(Command::CancelDownload(id.clone()));
                        continue;
                    }
                    Err(error) => error,
                }
            } else if let (DownloadState::Finished(source), Some(target)) =
                (&transfer.info.state, &transfer.target)
            {
                let source = source.clone();
                let target = target.clone();
                changed = true;
                let alternate_name = application(&mut page.app).page().alternate_name;
                match Worker::start(watchdog, "deliver", move |cancel| {
                    file_service::browser_download::deliver(
                        &source,
                        &target,
                        || cancel.is_cancelled(),
                        alternate_name,
                    )
                }) {
                    Ok(worker) => {
                        transfer.saving = true;
                        self.deliveries.insert(id.clone(), worker);
                        continue;
                    }
                    Err(error) => error,
                }
            } else {
                continue;
            };
            transfer.info.state = DownloadState::Failed;
            transfer.failure = Some(i18n::tr!("app-browser-failed", error = error.to_string()));
            failed_delivery = Some(error);
            // Chromium owns the staging file. Queue cleanup even if its pipe is busy.
            page.commands.push_back(Command::CancelDownload(id.clone()));
        }
        if let Some(error) = failed_delivery {
            failed(&mut page.feedback, error);
        }
        changed
    }

    pub(super) fn cancel_download(&mut self, v: &mut BrowserView, id: &str) -> bool {
        self.samples.remove(id);
        if let Some(worker) = self.deliveries.get(id) {
            worker.cancel.cancel();
            return true;
        }
        if let Some(t) = v
            .transfers
            .iter_mut()
            .find(|t| t.info.id == id && t.saved.is_none() && t.info.state != DownloadState::Failed)
        {
            t.info.state = DownloadState::Cancelled;
        }
        false
    }

    pub(super) fn cancel_downloads(&mut self, v: &mut BrowserView) {
        self.samples.clear();
        for worker in self.deliveries.values() {
            worker.cancel.cancel();
        }
        for (id, worker) in self.deliveries.drain() {
            let _ = worker.task.join();
            if let Ok(Ok(path)) = worker.done.try_recv()
                && let Some(t) = v.transfers.iter_mut().find(|t| t.info.id == id)
            {
                t.saved = Some(path);
                t.saving = false;
            }
        }
        for transfer in &mut v.transfers {
            if transfer.saved.is_none() && !matches!(transfer.info.state, DownloadState::Failed) {
                transfer.info.state = DownloadState::Cancelled;
                transfer.saving = false;
            }
        }
    }
}
