//! Settings can maintain an idle profile without creating a browser window.
use super::*;
use web::Request;

#[derive(Default)]
pub(in crate::session) struct Maintenance {
    session: String,
    pending: VecDeque<Request>,
    release: Option<engine::Release>,
    active: Option<Active>,
}

struct Active {
    request: Request,
    worker: Worker<(BrowserSettings, Option<engine::Release>)>,
    progress: mpsc::Receiver<engine::Progress>,
}

impl Maintenance {
    pub(in crate::session) fn busy(&self) -> bool {
        self.active.is_some() || !self.pending.is_empty()
    }

    pub(in crate::session) fn request(&mut self, auth: &AuthSession, request: Request) {
        if self.session != auth.session_id {
            *self = Self {
                session: auth.session_id.clone(),
                ..Self::default()
            };
        }
        if request == Request::CancelJob {
            self.pending
                .retain(|item| !matches!(item, Request::Check | Request::Install));
            if let Some(active) = &self.active
                && matches!(active.request, Request::Check | Request::Install)
            {
                active.worker.cancel.cancel();
            }
        } else if let Some(last) = self.pending.back_mut()
            && matches!(
                (*last, request),
                (Request::SetSearchEngine(_), Request::SetSearchEngine(_))
                    | (Request::SetRestoreTabs(_), Request::SetRestoreTabs(_))
            )
        {
            *last = request;
        } else {
            self.pending.push_back(request);
        }
    }

    pub(in crate::session) fn resume(&mut self, auth: Option<&AuthSession>) -> VecDeque<Request> {
        let waiting = std::mem::take(self);
        if auth.is_some_and(|auth| auth.session_id == waiting.session) {
            waiting.pending
        } else {
            VecDeque::new()
        }
    }

    pub(in crate::session) fn cancel_check(&mut self) {
        self.pending.retain(|item| *item != Request::Check);
        if let Some(active) = &self.active
            && active.request == Request::Check
        {
            active.worker.cancel.cancel();
        }
    }

    pub(in crate::session) fn poll(
        &mut self,
        state: &ShellSession,
        previous: Option<&BrowserSettings>,
    ) -> Option<BrowserSettings> {
        if self.session.is_empty() {
            return None;
        }
        let Some(auth) = state
            .auth_session()
            .filter(|auth| self.session == auth.session_id && !state.is_strict_guest())
        else {
            *self = Self::default();
            return Some(BrowserSettings::default());
        };
        if !self.busy() {
            return None;
        }
        let mut status = previous.cloned().unwrap_or_default();
        if let Some(active) = &self.active {
            let progress = active.progress.try_iter().last();
            let Some(result) = active.worker.poll() else {
                status.engine.progress = Some(progress_status(progress?));
                return Some(status);
            };
            let cancelled = active.worker.cancel.is_cancelled();
            self.active = None;
            status.engine.progress = None;
            status.engine.busy = false;
            match result {
                Ok((updated, release)) => {
                    status = updated;
                    self.release = release;
                }
                Err(error) if !cancelled => {
                    status.error =
                        Some(browser::engine::error_message(error.to_string()).render_current());
                }
                Err(_) => {}
            }
        }
        if let Some(request) = self.pending.pop_front() {
            let Some((storage, watchdog)) =
                state.storage_manager.clone().zip(AppWatchdog::current())
            else {
                status.error = Some(i18n::tr!("web-failed-data"));
                return Some(status);
            };
            let profile = Profile {
                storage,
                user: auth.user_id.clone(),
            };
            let language = state.language.clone();
            let release = self.release.clone();
            let (tx, progress) = platform::task_events::channel();
            match Worker::start(&watchdog, "settings", move |cancel| {
                let _language = i18n::enter_snapshot(language);
                profile.offline(request, release, cancel, &tx)
            }) {
                Ok(worker) => {
                    self.active = Some(Active {
                        request,
                        worker,
                        progress,
                    });
                    status.error = None;
                    status.engine.busy = true;
                    if matches!(request, Request::Check | Request::Install) {
                        status.engine.progress = Some(web::Progress::Checking);
                    } else if previous.is_none() && browser::setting_job(request).is_none() {
                        // Keep the displayed preferences until the first save returns their actual values.
                        return None;
                    }
                }
                Err(error) => {
                    status.error =
                        Some(browser::engine::error_message(error.to_string()).render_current())
                }
            }
        }
        Some(status)
    }
}

impl Drop for Active {
    fn drop(&mut self) {
        self.worker.cancel.cancel();
    }
}

impl Profile {
    fn offline(
        &self,
        request: Request,
        mut release: Option<engine::Release>,
        cancel: &UpdateCancellation,
        tx: &platform::task_events::Sender<engine::Progress>,
    ) -> io::Result<(BrowserSettings, Option<engine::Release>)> {
        cancel.check().map_err(io::Error::other)?;
        let mut status = browser_settings::load_from(&self.storage, &self.user);
        status.engine.available = release.as_ref().map(|r| r.version.clone());
        if !status.engine.permits(request) {
            return Ok((status, release));
        }
        match browser::setting_job(request) {
            None => browser_settings::save_preferences(&self.storage, &self.user, request)?,
            Some(job) => {
                let directory = engine::directory_in(&self.storage.layout().data_path);
                let (outcome, _) = self.execute(job, &directory, release.clone(), cancel, tx)?;
                match outcome {
                    management::Outcome::Checked(found) => release = Some(found),
                    management::Outcome::Ready(Some(installed)) if job == Job::Restart => {
                        browser_runtime::probe_with_cancellation(&installed.executable, || {
                            cancel.is_cancelled()
                        })?;
                    }
                    _ => {}
                }
            }
        }
        let mut status = browser_settings::load_from(&self.storage, &self.user);
        status.engine.available = release.as_ref().map(|r| r.version.clone());
        Ok((status, release))
    }
}
