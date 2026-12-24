#![doc = include_str!("../README.md")]

mod help;
pub use help::help;

use std::{collections::HashMap, sync::Arc};
use tundra_sdk::web::*;
use tundra_sdk::{App, ApplicationResources, Close, Instance, Launch, msg};

mod address;
mod downloads;
mod engine;
mod view;

pub const BROWSER_RULES: BrowserRules = BrowserRules {
    new_download_tracker: || Box::new(downloads::Downloads::default()),
    saved_transfers: downloads::saved_transfers,
    open_download: downloads::open,
    download_pending: downloads::pending,
    engine: engine::RULES,
    view_change: view::change,
};

pub const RESOURCES: ApplicationResources = ApplicationResources {
    english: include_str!("../locales/en-US/browser.ftl"),
    chinese: include_str!("../locales/zh-CN/browser.ftl"),
};

static LABELS: std::sync::LazyLock<Labels> = std::sync::LazyLock::new(|| {
    Arc::new(HashMap::from([
        (Label::Star, msg!("app-browser-star").into()),
        (Label::Starred, msg!("app-browser-starred").into()),
        (Label::Bookmarks, msg!("app-browser-bookmarks").into()),
        (Label::Downloads, msg!("app-browser-downloads").into()),
        (Label::History, msg!("app-browser-history").into()),
        (Label::Settings, msg!("app-browser-settings").into()),
        (Label::Engine, msg!("app-browser-engine").into()),
        (Label::Ready, msg!("app-browser-ready").into()),
        (Label::NoText, msg!("app-browser-no-text").into()),
        (Label::ModeImage, msg!("app-browser-mode-image").into()),
        (Label::ModeText, msg!("app-browser-mode-text").into()),
        (Label::Reading, msg!("app-browser-reading").into()),
        (Label::ExitReading, msg!("app-browser-exit-reading").into()),
        (Label::NoImage, msg!("app-browser-no-image").into()),
        (Label::Filter, msg!("app-browser-filter").into()),
        (Label::Remove, msg!("app-browser-remove").into()),
        (
            Label::ClearHistory,
            msg!("app-browser-clear-history").into(),
        ),
        (
            Label::ClearHistoryPrompt,
            msg!("app-browser-clear-history-prompt").into(),
        ),
        (Label::EngineIntro, msg!("app-browser-engine-intro").into()),
        (Label::Source, msg!("app-browser-source").into()),
        (Label::Install, msg!("app-browser-install").into()),
        (Label::Latest, msg!("app-browser-latest").into()),
        (Label::UpdateReady, msg!("app-browser-update-ready").into()),
        (Label::Invalid, msg!("app-browser-invalid").into()),
        (Label::Closed, msg!("app-browser-closed").into()),
        (Label::Upload, msg!("app-browser-upload").into()),
        (Label::Download, msg!("app-browser-download").into()),
        (Label::ShowFolder, msg!("app-browser-show-folder").into()),
        (
            Label::DownloadConfirm,
            msg!("app-browser-download-confirm").into(),
        ),
        (Label::CopyAddress, msg!("app-browser-copy-address").into()),
        (
            Label::SystemBrowser,
            msg!("app-browser-system-browser").into(),
        ),
        (
            Label::ExternalFailed,
            msg!("app-browser-external-failed").into(),
        ),
        (Label::FieldHint, msg!("app-browser-field-hint").into()),
        (Label::PasteTarget, msg!("app-browser-paste-target").into()),
    ]))
});

pub fn create() -> Instance<WebTemplate> {
    Instance::new(Browser::default())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Browser {
    tabs: Vec<Tab>,
    active: u64,
    visits: HashMap<u64, (u64, String)>,
    zoom: u16,
    library: Arc<Library>,
    offer_install: bool,
}

impl App<WebTemplate> for Browser {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        self.zoom = 100;
        Vec::new()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        let effect = match event {
            Event::Tabs { active, tabs } => {
                self.active = active;
                self.visits
                    .retain(|id, _| tabs.iter().any(|tab| tab.id == *id));
                self.tabs = tabs;
                return Vec::new();
            }
            Event::Library(library) => {
                self.library = library;
                return Vec::new();
            }
            Event::Address(text) => address::address(&text, self.library.search_engine)
                .map(Effect::Go)
                .unwrap_or(Effect::InvalidAddress),
            Event::SwitchReading { new_tab: true, .. } => return Vec::new(),
            Event::SwitchReading { reading, .. } => Effect::ShowReading(!reading),
            Event::SwitchMode {
                supported: false, ..
            } => Effect::NoImages,
            Event::SwitchMode { graphics, .. } => Effect::ShowGraphics(!graphics),
            Event::FirstRun {
                engine,
                can_install,
            } => {
                self.offer_install =
                    can_install && engine.installed.is_none() && !engine.damaged && !engine.running;
                return Vec::new();
            }
            Event::Install if self.offer_install => {
                self.offer_install = false;
                Effect::Manage(Job::Install)
            }
            Event::Install => return Vec::new(),
            Event::Visit {
                tab,
                document,
                url,
                title,
            } => {
                let Some(url) = web_url(&url) else {
                    return Vec::new();
                };
                // Switching back to a tab must not recreate a cleared history entry.
                if self
                    .visits
                    .get(&tab)
                    .is_some_and(|(doc, at)| *doc == document && *at == url)
                {
                    if title.is_empty() {
                        return Vec::new();
                    }
                    let Some(index) = self
                        .library
                        .history
                        .iter()
                        .position(|item| item.url == url && item.title.is_empty())
                    else {
                        return Vec::new();
                    };
                    Arc::make_mut(&mut self.library).history[index].title = title;
                } else {
                    self.visits.insert(tab, (document, url.clone()));
                    let history = &mut Arc::make_mut(&mut self.library).history;
                    history.retain(|entry| entry.url != url);
                    history.insert(0, Bookmark { title, url });
                    history.truncate(HISTORY_LIMIT);
                }
                Effect::Save
            }
            Event::ClearHistory => {
                Arc::make_mut(&mut self.library).history.clear();
                Effect::Save
            }
            Event::Published(path) => {
                if !downloads::record(&mut self.library, path) {
                    return Vec::new();
                }
                Effect::Save
            }
            Event::RememberTabs => {
                if !self.library.restore_tabs || self.tabs.is_empty() {
                    return Vec::new();
                }
                let urls: Vec<_> = self
                    .tabs
                    .iter()
                    .filter_map(|tab| web_url(&tab.url))
                    .collect();
                if urls == self.library.last_tabs {
                    return Vec::new();
                }
                Arc::make_mut(&mut self.library).last_tabs = urls;
                Effect::Save
            }
            Event::Restore { incoming, limit } => {
                let incoming: Vec<_> = incoming
                    .iter()
                    .filter_map(|url| web_url(url))
                    .take(limit)
                    .collect();
                if !self.library.restore_tabs {
                    return vec![Effect::Open(incoming)];
                }
                // The last incoming address receives focus.
                let tabs = self
                    .library
                    .last_tabs
                    .iter()
                    .filter_map(|url| web_url(url))
                    .take(limit - incoming.len())
                    .chain(incoming)
                    .collect();
                Effect::Open(tabs)
            }
            Event::OpenLinks { tab, links } => {
                return links
                    .into_iter()
                    .enumerate()
                    .map(|(index, url)| {
                        if tab == 0 && index == 0 {
                            Effect::Go(url)
                        } else {
                            Effect::NewTab(url)
                        }
                    })
                    .collect();
            }
            Event::Refresh { loading } => Effect::Navigate(if loading {
                Navigation::Stop
            } else {
                Navigation::Reload
            }),
            Event::Navigate(command) => {
                if let Navigation::Close(id) | Navigation::Switch(id) = command
                    && !self.tabs.iter().any(|tab| tab.id == id)
                {
                    return Vec::new();
                }
                Effect::Navigate(command)
            }
            Event::OpenBookmark(index) | Event::OpenHistory(index) => {
                let list = if matches!(event, Event::OpenBookmark(_)) {
                    &self.library.bookmarks
                } else {
                    &self.library.history
                };
                let Some(entry) = list.get(index) else {
                    return Vec::new();
                };
                web_url(&entry.url)
                    .map(Effect::Go)
                    .unwrap_or(Effect::InvalidAddress)
            }
            Event::BookmarkDraft { index, mut page } => {
                let draft = index
                    .and_then(|i| self.library.bookmarks.get(i))
                    .cloned()
                    .unwrap_or_else(|| {
                        page.url = web_url(&page.url).unwrap_or_default();
                        page
                    });
                Effect::BookmarkDraft(draft)
            }
            Event::RemoveBookmark(index) => {
                if index >= self.library.bookmarks.len() {
                    return Vec::new();
                }
                Arc::make_mut(&mut self.library).bookmarks.remove(index);
                Effect::Save
            }
            Event::SaveBookmark { index, mut entry } => {
                let Some(url) = web_url(&entry.url) else {
                    return vec![Effect::InvalidAddress];
                };
                entry.url = url;
                let existing = &mut Arc::make_mut(&mut self.library).bookmarks;
                entry.title = entry.title.trim().to_owned();
                if entry.title.is_empty() {
                    entry.title.clone_from(&entry.url);
                }
                if let Some(i) = index.filter(|i| *i < existing.len()) {
                    existing.remove(i);
                }
                existing.retain(|bookmark| bookmark.url != entry.url);
                existing.insert(index.unwrap_or(0).min(existing.len()), entry);
                Effect::Save
            }
            Event::Zoom { current, increase } => {
                self.zoom = current
                    .saturating_add_signed(if increase { 10 } else { -10 })
                    .clamp(50, 200);
                Effect::Zoom(self.zoom)
            }
            Event::Change { request, engine } if engine.permits(request) => {
                use Request::*;
                match request {
                    SetSearchEngine(_) | SetRestoreTabs(_) | ResetPreferences => {
                        let data = Arc::make_mut(&mut self.library);
                        match request {
                            SetSearchEngine(provider) => data.search_engine = provider,
                            SetRestoreTabs(enabled) => data.restore_tabs = enabled,
                            ResetPreferences => {
                                data.search_engine = Provider::default();
                                data.restore_tabs = false;
                            }
                            _ => unreachable!(),
                        }
                        if !data.restore_tabs {
                            data.last_tabs.clear();
                        }
                        Effect::Save
                    }
                    ClearSites if engine.running => Effect::ClearLiveSites,
                    ClearSites => Effect::Manage(Job::ClearSites),
                    DeleteData => Effect::Manage(Job::DeleteData),
                    Check => Effect::Manage(Job::Check),
                    Install => Effect::Manage(Job::Install),
                    Restart => Effect::Manage(Job::Restart),
                    Rollback => Effect::Manage(Job::Rollback),
                    Uninstall => Effect::Manage(Job::Uninstall),
                    CancelJob => Effect::Manage(Job::CancelJob),
                }
            }
            Event::Change { .. } => return Vec::new(),
            Event::Upload {
                id,
                multiple,
                mut files,
            } => {
                if !multiple && files.len() > 1 {
                    files.clear();
                }
                Effect::Upload { id, files }
            }
            Event::Download { id, mut files } => Effect::Download {
                id,
                destination: if files.len() == 1 { files.pop() } else { None },
            },
            Event::Reset => {
                self.tabs.clear();
                self.active = 0;
                self.visits.clear();
                self.offer_install = false;
                self.zoom = 100;
                return Vec::new();
            }
        };
        vec![effect]
    }

    fn page(&self) -> Page<'_> {
        Page {
            id: "browser",
            alternate_name: downloads::alternate_name,
            labels: &LABELS,
            tabs: &self.tabs,
            active: self.active,
            zoom: self.zoom,
            library: &self.library,
            offer_install: self.offer_install,
            title: msg!("app-browser-name").into(),
        }
    }

    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}

pub const PREFERENCES: tundra_sdk::settings::Preferences = {
    use tundra_sdk::settings::{Application, BrowserField, Field, Preferences};
    Preferences {
        owner: Application::Browser,
        name: "app-browser-name",
        fields: &[
            Field::Browser(BrowserField::SearchEngine),
            Field::Browser(BrowserField::RestoreTabs),
            Field::Browser(BrowserField::Check),
            Field::Browser(BrowserField::Install),
            Field::Browser(BrowserField::Restart),
            Field::Browser(BrowserField::Rollback),
            Field::Browser(BrowserField::Uninstall),
            Field::Browser(BrowserField::CancelJob),
            Field::Browser(BrowserField::ClearSites),
            Field::Browser(BrowserField::DeleteData),
        ],
    }
};
