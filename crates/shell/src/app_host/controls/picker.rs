use super::*;
use tundra_sdk::media::Event;

pub(super) struct Picker {
    request: tundra_sdk::RequestId,
    pub(super) page: Box<AppHost<pages::Pages>>,
    pub(super) reports: std::collections::HashMap<u64, u64>,
}

impl AppHost<Controls> {
    pub(super) fn open_picker(&mut self) -> io::Result<()> {
        let (request, init, platform, watchdog) = match &mut self.view.content {
            Content::Player(p) => (p.request.take(), &p.init, &p.platform, &p.watchdog),
            Content::Video(p) => (p.request.take(), &p.init, &p.platform, &p.watchdog),
            Content::List(_) => return Ok(()),
        };
        let Some((request, mode)) = request else {
            return Ok(());
        };
        let mut init = init.clone();
        init.profile = Some(serde_json::to_value(&self.view.auth)?);
        init.size = self.size;
        init.layout = self.layout;
        init.focused = self.focused;
        init.image_cell_size = None;
        let page = HostLaunch::authorize_on(init, &self.window.services, platform.clone())
            .and_then(|context| {
                let resources = SharedResources {
                    ascii_assets: ui::RuntimeAsciiAssets::load_default_without_images()
                        .map_err(asset_io_error)?,
                    language: PreparedLanguage {
                        snapshot: self.view.language.clone(),
                        catalog: i18n::LanguageCatalog::built_in(),
                        diagnostics: Vec::new(),
                    },
                };
                AppHost::pages(
                    context,
                    HostWindow::new(self.window.services.clone(), Instant::now()),
                    pages::PageSource::Picker(mode),
                    watchdog.clone(),
                    &mut AppStartupTimings::default(),
                    Some(resources),
                )
            });
        match page {
            Ok(mut page) => {
                page.view.theme = self.view.theme.clone();
                self.view.picker = Some(Picker {
                    request,
                    page: Box::new(page),
                    reports: Default::default(),
                });
                self.clear_pointer();
            }
            Err(_) => {
                self.picked(request, Vec::new());
                notify(
                    &mut self.view.notifications,
                    Notification::Error(i18n::msg!("shell-could-not-open-the-file-picker").into()),
                );
            }
        }
        Ok(())
    }

    pub(super) fn finish_picker(&mut self) -> io::Result<()> {
        let Some(picker) = &mut self.view.picker else {
            return Ok(());
        };
        let state = &mut picker.page.view.state;
        let paths = if state.pages.explorer.selected_id().is_some() {
            if state.pages.explorer.picked_files.is_empty() {
                return Ok(());
            }
            std::mem::take(&mut state.pages.explorer.picked_files)
        } else {
            Vec::new()
        };
        let mut picker = self.view.picker.take().unwrap();
        picker.page.shutdown()?;
        self.picked(picker.request, paths);
        self.redraw.request_input_redraw();
        Ok(())
    }

    fn picked(&mut self, request: tundra_sdk::RequestId, paths: Vec<PathBuf>) {
        match &mut self.view.content {
            Content::Player(player) => {
                player.update(Event::Picked(request, paths), &mut self.view.notifications)
            }
            Content::Video(video) => video.update(app_video::Event::Picked(request, paths)),
            Content::List(_) => unreachable!(),
        }
    }

    pub(super) fn poll_picker(
        &mut self,
        now: Instant,
        changed: bool,
    ) -> io::Result<Option<WindowStatus>> {
        let picker = self.view.picker.as_mut().unwrap();
        let status = picker.page.advance(now, changed)?;
        if let Some(status) = &status {
            picker.page.last_status = Some(status.clone());
        }
        for mut message in picker.page.window.output.drain(..) {
            if let AppToShell::NotificationReport(report) = &mut message {
                let id = self.view.notifications.reserve_report_id();
                picker.reports.insert(report.id, id);
                report.id = id;
            }
            self.window.output.push_back(message);
        }
        if picker.page.redraw.is_due(now) {
            self.redraw.request_input_redraw();
        }
        self.finish_picker()?;
        if self.view.picker.is_none() {
            return Ok(Some(WindowStatus::default()));
        }
        Ok(status)
    }
}
