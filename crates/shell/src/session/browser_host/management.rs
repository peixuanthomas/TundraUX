use super::*;
use engine::{Engine, Progress, Recovery, Release};

pub(super) struct Operation {
    pub(super) plan: browser::engine::EngineOperation,
    pub(super) progress: mpsc::Receiver<Progress>,
    pub(super) worker: Worker<(Outcome, Recovery)>,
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
    pub(super) fn execute(
        &self,
        action: Job,
        directory: &std::path::Path,
        release: Option<Release>,
        cancel: &UpdateCancellation,
        tx: &platform::task_events::Sender<Progress>,
    ) -> io::Result<(Outcome, Recovery)> {
        cancel.check().map_err(io::Error::other)?;
        let result: io::Result<Outcome> = match action {
            Job::Start => Ok(Outcome::Startup(
                self.storage.load_browser_data(&self.user).ok(),
                engine::installed(directory),
            )),
            Job::Check => engine::check(directory, cancel)
                .map(Outcome::Checked)
                .map_err(io::Error::other),
            Job::Install => {
                let release = release.ok_or(io::ErrorKind::InvalidInput)?;
                let mut last = None;
                let installed = engine::install(
                    directory,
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
                    |path| browser_runtime::probe_with_cancellation(path, || cancel.is_cancelled()),
                )
                .map_err(io::Error::other)?;
                Ok(Outcome::Ready(Some(installed)))
            }
            Job::Restart => engine::installed(directory)
                .map(Outcome::Ready)
                .map_err(io::Error::other),
            Job::Rollback => engine::rollback(directory, cancel, |path| {
                browser_runtime::probe_with_cancellation(path, || cancel.is_cancelled())
            })
            .map(|installed| Outcome::Ready(Some(installed)))
            .map_err(io::Error::other),
            Job::Uninstall => {
                engine::uninstall(directory).map_err(io::Error::other)?;
                Ok(Outcome::Ready(None))
            }
            Job::ClearSites => {
                browser_runtime::clear_site_data(&self.path())?;
                Ok(Outcome::Ready(None))
            }
            Job::DeleteData => {
                self.clear()?;
                Ok(Outcome::Startup(
                    Some(BrowserData::default()),
                    engine::installed(directory),
                ))
            }
            _ => Err(io::ErrorKind::InvalidInput.into()),
        };
        Ok((result?, engine::recovery(directory)))
    }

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
            .is_some_and(|op| op.plan.requested == Job::Install)
            || page.job == Some(Job::Install)
            || page.view.transfers.iter().any(browser::downloads::pending)
    }

    pub(super) fn manage(
        &mut self,
        page: &mut BrowserPageState,
        watchdog: &AppWatchdog,
        language: Arc<i18n::LanguageSnapshot>,
    ) -> bool {
        let mut changed = false;
        if let Some(op) = &mut self.management {
            if browser::engine::handle_pending(&mut op.plan, &mut page.job, page.view.offer_install)
            {
                op.worker.cancel.cancel();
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
        if page.view.engine.directory.as_os_str().is_empty()
            || (page.view.page_only && page.job.is_none())
        {
            return changed;
        }
        let Some(plan) = browser::engine::next(
            &mut page.job,
            self.save.is_some(),
            !page.settings_actions.is_empty(),
            self.checked.map(|when| when.elapsed()),
        ) else {
            return changed;
        };
        let action = match browser::engine::action(
            plan,
            &engine_status(&page.view.engine),
            page.view.offer_install,
        ) {
            Ok(action) => action,
            Err(message) => {
                page.view.focus = Control::Settings;
                page.feedback.notice(message.render_current(), true);
                return true;
            }
        };
        let release = page.view.engine.available.clone();
        if action == Job::Check {
            self.checked = Some(Instant::now());
        }
        if action != Job::Check {
            self.reset_page(page);
            page.view.engine.running = false;
            if !page.view.page_only || action != Job::Restart {
                page.view.panel_to(Panel::Engine, Control::Settings);
            }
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
            profile.execute(action, &directory, release, cancel, &tx)
        });
        match worker {
            Ok(worker) => {
                if !plan.automatic {
                    page.feedback.notice(String::new(), false);
                }
                v.engine.busy = true;
                if matches!(action, Job::Install | Job::Check) {
                    v.engine.progress = Some(Progress::default());
                }
                self.management = Some(Operation {
                    plan,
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
        if v.page_only && op.plan.requested == Job::Restart {
            v.panel_to(Panel::Engine, Control::Settings);
        }
        let (outcome, recovery) = match result {
            Err(_) if op.worker.cancel.is_cancelled() => {
                if v.panel == Panel::Engine {
                    page.feedback.notice(i18n::tr!("web-cancelled"), false);
                }
                return;
            }
            Err(error) => {
                if browser::engine::report_error(
                    op.plan,
                    v.panel == Panel::Engine,
                    page.feedback.error.is_some(),
                ) {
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
                if op.plan.requested == Job::DeleteData {
                    v.transfers.clear();
                    page.links.clear();
                }
                if let Some(data) = data {
                    v.transfers = browser::downloads::saved_transfers(&data);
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
                browser::engine::checked(op.plan, &mut page.job, op.worker.cancel.is_cancelled());
                if page.feedback.error.is_none()
                    && (v.panel == Panel::Engine || v.web())
                    && let Some(label) = browser::engine::version_notice(
                        v.engine.installed.as_deref(),
                        &release.version,
                        v.panel == Panel::Engine,
                    )
                {
                    page.feedback.notice(v.label(label), false);
                }
                v.engine.available = Some(release);
                return;
            }
            Outcome::Ready(installed) => installed,
        };
        v.engine.damaged = false;
        v.engine.installed = installed.as_ref().map(|item| item.version.clone());
        let Some(installed) = installed else {
            return;
        };
        let region = self.region.clone().unwrap();
        let browser = if let Some(path) = &page.html_path {
            Browser::open_html(watchdog, installed.executable, path.clone(), region)
        } else {
            let path = self.profile.as_ref().unwrap().path();
            let downloads = path.join("downloads");
            Browser::start(watchdog, installed.executable, path, downloads, region)
        };
        match browser {
            Ok(browser) => {
                self.browser = Some(browser);
                v.engine.running = true;
                v.panel_to(
                    Panel::Web,
                    if v.page_only {
                        Control::Canvas
                    } else {
                        Control::Address
                    },
                );
                if op.plan.requested == Job::Start {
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
