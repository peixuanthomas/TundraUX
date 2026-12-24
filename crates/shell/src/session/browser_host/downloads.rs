use super::*;
use browser_runtime::Download;
use web::DownloadPrompt;

impl BrowserHost {
    fn download_tracker(&mut self) -> &mut dyn web::DownloadTracker {
        self.downloads
            .get_or_insert_with(BROWSER_RULES.new_download_tracker)
            .as_mut()
    }

    pub(super) fn download(&mut self, v: &mut BrowserView, info: Download) {
        match self
            .download_tracker()
            .update(&mut v.transfers, info, Instant::now())
        {
            Some(DownloadPrompt::Save(i)) => self.prompts.push_back(Prompt::Save(i)),
            Some(DownloadPrompt::Dismiss(i)) if v.panel == Panel::Save(i) => {
                v.panel_to(Panel::Downloads, Control::Close);
            }
            _ => {}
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
            transfer.failure =
                Some((BROWSER_RULES.engine.error_message)(error.to_string()).render_current());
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
        if let Some(worker) = self.deliveries.get(id) {
            worker.cancel.cancel();
            return true;
        }
        self.download_tracker().cancel(&mut v.transfers, id);
        false
    }

    pub(super) fn cancel_downloads(&mut self, v: &mut BrowserView) {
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
        self.download_tracker().cancel_all(&mut v.transfers);
    }
}
