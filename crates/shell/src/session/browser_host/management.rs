use super::*;
use engine::{Engine, Progress, Recovery, Release};

const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

pub(super) struct Operation {
    pub(super) requested: Job,
    pub(super) automatic: bool,
    pub(super) progress: mpsc::Receiver<Progress>,
    pub(super) worker: Worker<(Outcome, Recovery)>,
}

impl Operation {
    pub(super) fn startup(&self) -> bool {
        self.requested == Job::Start || self.requested == Job::DeleteData
    }
}

pub(super) enum Outcome {
    Startup(
        Option<BrowserData>,
        Result<Option<Engine>, update_service::UpdateError>,
    ),
    Checked(Release),
    Ready(Option<Engine>),
}

impl Profile {
    fn path(&self) -> PathBuf {
        self.storage.browser_profile(&self.user)
    }

    pub(super) fn clear(&self) -> io::Result<()> {
        self.storage
            .delete_browser_data(&self.user)
            .map_err(io::Error::other)
    }
}

impl BrowserHost {
    pub(in crate::session) fn has_running_operations(&self, page: &BrowserPageState) -> bool {
        self.management
            .as_ref()
            .is_some_and(|op| op.requested == Job::Install)
            || page.job == Some(Job::Install)
            || page.view.transfers.iter().any(|transfer| {
                transfer.target.is_some()
                    && transfer.saved.is_none()
                    && matches!(
                        transfer.info.state,
                        DownloadState::InProgress | DownloadState::Finished(_)
                    )
            })
    }

    pub(super) fn manage(
        &mut self,
        page: &mut BrowserPageState,
        watchdog: &AppWatchdog,
        language: Arc<i18n::LanguageSnapshot>,
    ) -> bool {
        let mut changed = false;
        if let Some(op) = &mut self.management {
            if page.job == Some(Job::CancelJob) {
                op.worker.cancel.cancel();
                page.job = None;
            } else if page.job.is_some() && op.requested == Job::Check {
                if page.job == Some(Job::Install) && page.view.offer_install {
                    // Reuse the version check already in flight on first launch.
                    op.requested = Job::Install;
                    op.automatic = false;
                    page.job = None;
                } else {
                    op.worker.cancel.cancel();
                }
            }
            if let Some(progress) = op.progress.try_iter().last() {
                page.view.engine.progress = Some(progress);
                changed = true;
            }
            let Some(result) = op.worker.poll() else {
                return changed;
            };
            let op = self.management.take().unwrap();
            self.finish_operation(page, watchdog, op, result);
            changed = true;
        }
        if page.job == Some(Job::CancelJob) {
            page.job = None;
        }
        if page.view.engine.directory.as_os_str().is_empty() {
            return changed;
        }
        let automatic = page.job.is_none();
        let requested = match page.job {
            Some(Job::DeleteData) if self.save.is_some() => return changed,
            Some(action) => action,
            None if page.settings_actions.is_empty()
                && self
                    .checked
                    .is_none_or(|when| when.elapsed() >= CHECK_INTERVAL) =>
            {
                Job::Check
            }
            None => return changed,
        };
        page.job = None;
        let release = page
            .view
            .engine
            .available
            .as_ref()
            .filter(|_| engine_status(&page.view.engine).permits(web::Request::Install))
            .cloned();
        let action = if requested == Job::Install && release.is_none() {
            if !page.view.offer_install {
                page.view.focus = Control::Settings;
                page.feedback
                    .notice(i18n::tr!("browser-engine-unavailable"), true);
                return true;
            }
            Job::Check
        } else {
            requested
        };
        if action == Job::Rollback && !page.view.engine.recovery.can_rollback {
            page.view.focus = Control::Settings;
            page.feedback
                .notice(i18n::tr!("browser-engine-no-backup"), true);
            return true;
        }
        if action == Job::Check {
            self.checked = Some(Instant::now());
        }
        if action != Job::Check {
            self.reset_page(page);
            page.view.engine.running = false;
            page.view.panel_to(Panel::Engine, Control::Settings);
        }
        if action == Job::DeleteData {
            page.dirty = false;
            self.pending_save = None;
        }
        let v = &mut page.view;
        let profile = self.profile.clone().unwrap();
        let directory = v.engine.directory.clone();
        let browser = if action == Job::Check {
            None
        } else {
            self.browser.take()
        };
        let (tx, progress) = platform::task_events::channel();
        let worker = Worker::start(watchdog, "engine", move |cancel| {
            let _language = i18n::enter_snapshot(language);
            if let Some(browser) = browser {
                browser.shutdown();
            }
            cancel.check().map_err(io::Error::other)?;
            let result: io::Result<Outcome> = match action {
                Job::Start => Ok(Outcome::Startup(
                    profile.storage.load_browser_data(&profile.user).ok(),
                    engine::installed(&directory),
                )),
                Job::Check => engine::check(&directory, cancel)
                    .map(Outcome::Checked)
                    .map_err(io::Error::other),
                Job::Install => {
                    let release = release.ok_or(io::ErrorKind::InvalidInput)?;
                    let mut last = None;
                    let installed = engine::install(
                        &directory,
                        &release,
                        &mut |p| {
                            // Keep installer progress bounded even on a fast network.
                            if last.is_none_or(|(phase, when): (engine::Phase, Instant)| {
                                phase != p.phase || when.elapsed() >= Duration::from_millis(100)
                            }) {
                                last = Some((p.phase, Instant::now()));
                                let _ = tx.send(p);
                            }
                        },
                        cancel,
                        |path| {
                            browser_runtime::probe_with_cancellation(path, || cancel.is_cancelled())
                        },
                    )
                    .map_err(io::Error::other)?;
                    Ok(Outcome::Ready(Some(installed)))
                }
                Job::Restart => engine::installed(&directory)
                    .map(Outcome::Ready)
                    .map_err(io::Error::other),
                Job::Rollback => engine::rollback(&directory, cancel, |path| {
                    browser_runtime::probe_with_cancellation(path, || cancel.is_cancelled())
                })
                .map(|installed| Outcome::Ready(Some(installed)))
                .map_err(io::Error::other),
                Job::Uninstall => {
                    engine::uninstall(&directory).map_err(io::Error::other)?;
                    Ok(Outcome::Ready(None))
                }
                Job::ClearSites => {
                    browser_runtime::clear_site_data(&profile.path())?;
                    Ok(Outcome::Ready(None))
                }
                Job::DeleteData => {
                    profile.clear()?;
                    Ok(Outcome::Startup(
                        Some(BrowserData::default()),
                        engine::installed(&directory),
                    ))
                }
                _ => Err(io::ErrorKind::InvalidInput.into()),
            };
            Ok((result?, engine::recovery(&directory)))
        });
        match worker {
            Ok(worker) => {
                if !automatic {
                    page.feedback.notice(String::new(), false);
                }
                v.engine.busy = true;
                if matches!(action, Job::Install | Job::Check) {
                    v.engine.progress = Some(Progress::default());
                }
                self.management = Some(Operation {
                    requested,
                    automatic,
                    worker,
                    progress,
                });
            }
            Err(error) => failed(&mut page.feedback, error),
        }
        true
    }

    fn finish_operation(
        &mut self,
        page: &mut BrowserPageState,
        watchdog: &AppWatchdog,
        op: Operation,
        result: io::Result<(Outcome, Recovery)>,
    ) {
        let v = &mut page.view;
        v.engine.busy = false;
        v.engine.progress = None;
        let (outcome, recovery) = match result {
            Err(_) if op.worker.cancel.is_cancelled() => {
                if v.panel == Panel::Engine {
                    page.feedback.notice(i18n::tr!("web-cancelled"), false);
                }
                return;
            }
            Err(error) => {
                if !op.automatic || v.panel == Panel::Engine && page.feedback.error.is_none() {
                    failed(&mut page.feedback, error);
                    self.settings_error = page.feedback.error.clone();
                }
                return;
            }
            Ok(result) => result,
        };
        v.engine.recovery = recovery;
        let installed = match outcome {
            Outcome::Startup(data, installed) => {
                if op.requested == Job::DeleteData {
                    v.transfers.clear();
                    page.links.clear();
                }
                if let Some(data) = data {
                    v.transfers = downloads::saved_transfers(&data);
                    v.data = Arc::new(data);
                    application(&mut page.app).update(web::Event::Library(v.data.clone()));
                } else {
                    page.feedback.notice(i18n::tr!("web-failed-data"), true);
                }
                match installed {
                    Ok(installed) => installed,
                    Err(error) => {
                        v.engine.damaged = true;
                        v.engine.installed = None;
                        failed(&mut page.feedback, error);
                        return;
                    }
                }
            }
            Outcome::Checked(release) => {
                let current = v.engine.installed.as_ref();
                let update = current.is_some_and(|version| *version != release.version);
                v.engine.available = Some(release);
                if op.requested == Job::Install
                    && !op.worker.cancel.is_cancelled()
                    && page.job.is_none()
                {
                    page.job = Some(Job::Install);
                }
                if v.panel == Panel::Engine {
                    if page.feedback.error.is_none() && current.is_some() && !update {
                        page.feedback.notice(v.label(web::Label::Latest), false);
                    }
                } else if update && v.web() && page.feedback.error.is_none() {
                    page.feedback
                        .notice(v.label(web::Label::UpdateReady), false);
                }
                return;
            }
            Outcome::Ready(installed) => installed,
        };
        v.engine.damaged = false;
        v.engine.installed = installed.as_ref().map(|item| item.version.clone());
        let Some(installed) = installed else {
            return;
        };
        let path = self.profile.as_ref().unwrap().path();
        let downloads = path.join("downloads");
        match Browser::start(
            watchdog,
            installed.executable,
            path,
            downloads,
            self.region.clone().unwrap(),
        ) {
            Ok(browser) => {
                self.browser = Some(browser);
                v.engine.running = true;
                v.panel_to(Panel::Web, Control::Address);
                if op.requested == Job::Start {
                    page.restore_tabs();
                }
            }
            Err(error) => failed(&mut page.feedback, error),
        }
    }

    pub(super) fn save_data(
        &mut self,
        page: &mut BrowserPageState,
        watchdog: &AppWatchdog,
    ) -> bool {
        let mut changed = false;
        if let Some(result) = self.save.as_ref().and_then(Worker::poll) {
            self.save = None;
            if result.is_err() {
                page.feedback
                    .notice(i18n::tr!("web-save-failed-data"), true);
                self.settings_error = page.feedback.error.clone();
                changed = true;
            }
        }
        if std::mem::take(&mut page.dirty) {
            self.pending_save = Some(page.view.data.clone());
        }
        // Serialize saves. While one write is outstanding only the latest snapshot is needed.
        if self.save.is_none()
            && let Some(data) = self.pending_save.take()
        {
            let profile = self.profile.clone().unwrap();
            match Worker::start(watchdog, "save", move |_| {
                profile
                    .storage
                    .save_browser_data(&profile.user, &data)
                    .map_err(io::Error::other)
            }) {
                Ok(worker) => self.save = Some(worker),
                Err(error) => {
                    failed(&mut page.feedback, error);
                    self.settings_error = page.feedback.error.clone();
                    changed = true;
                }
            }
        }
        changed
    }
}
