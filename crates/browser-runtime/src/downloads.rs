use crate::page::{clean, text};
use crate::{Download, DownloadState, Event, Events, pipe::Pipe};
use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

const MAX_TRANSFERS: usize = 16;

struct Paused {
    transfer: Download,
    session: String,
    request: String,
    frame: String,
    accepted: Option<Instant>,
}

pub(crate) struct Downloads<'a> {
    root: &'a Path,
    events: &'a Events,
    paused: Vec<Paused>,
    ongoing: HashMap<String, Download>,
    complete: HashMap<String, String>,
}

impl<'a> Downloads<'a> {
    pub(crate) fn new(root: &'a Path, events: &'a Events) -> Self {
        Self {
            root,
            events,
            paused: Vec::new(),
            ongoing: HashMap::new(),
            complete: HashMap::new(),
        }
    }

    pub fn intercept(&mut self, pipe: &mut Pipe, session: &str, data: &Value) -> io::Result<()> {
        let request = text(&data["requestId"]);
        let disposition = header(data, "content-disposition");
        let url = text(&data["request"]["url"]);
        let content_type = header(data, "content-type");
        let attachment = disposition
            .split(';')
            .next()
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("attachment"))
            || content_type
                .split(';')
                .next()
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/octet-stream"));
        if !attachment || data["responseStatusCode"] != 200 {
            pipe.send(
                session,
                "Fetch.continueRequest",
                json!({"requestId":request}),
            )?;
            return Ok(());
        }
        if self.full() {
            pipe.send(
                session,
                "Fetch.failRequest",
                json!({"requestId":request,"errorReason":"Aborted"}),
            )?;
            self.events.push(Event::Error("DOWNLOAD_LIMIT".into()));
            return Ok(());
        }
        let transfer = Download {
            id: format!("{session}-{request}"),
            url: clean(url, 8192),
            name: suggested_name(disposition, url),
            received: 0,
            total: header(data, "content-length").parse().ok(),
            state: DownloadState::InProgress,
        };
        self.events.push(Event::Download(transfer.clone()));
        self.paused.push(Paused {
            transfer,
            session: session.into(),
            request: request.into(),
            frame: text(&data["frameId"]).into(),
            accepted: None,
        });
        Ok(())
    }

    fn full(&mut self) -> bool {
        self.complete
            .retain(|_, guid| self.root.join(guid).exists());
        self.paused.len() + self.ongoing.len() + self.complete.len() >= MAX_TRANSFERS
    }

    pub fn accept(&mut self, pipe: &mut Pipe, id: &str) -> io::Result<()> {
        if let Some(entry) = self
            .paused
            .iter_mut()
            .find(|v| v.transfer.id == id && v.accepted.is_none())
        {
            entry.accepted = Some(Instant::now());
            pipe.send(
                &entry.session,
                "Fetch.continueRequest",
                json!({"requestId":entry.request}),
            )?;
        }
        Ok(())
    }

    pub fn cancel(&mut self, pipe: &mut Pipe, id: &str) -> io::Result<()> {
        if let Some(index) = self.paused.iter().position(|v| v.transfer.id == id) {
            let entry = &mut self.paused[index];
            entry.transfer.state = DownloadState::Cancelled;
            self.events.push(Event::Download(entry.transfer.clone()));
            if entry.accepted.is_none() {
                pipe.send(
                    &entry.session,
                    "Fetch.failRequest",
                    json!({"requestId":entry.request,"errorReason":"Aborted"}),
                )?;
                self.paused.remove(index);
            }
        } else if let Some((guid, entry)) = self.ongoing.iter_mut().find(|(_, v)| v.id == id) {
            pipe.send("", "Browser.cancelDownload", json!({"guid":guid}))?;
            entry.state = DownloadState::Cancelled;
            self.events.push(Event::Download(entry.clone()));
        } else if let Some(guid) = self.complete.remove(id) {
            let _ = std::fs::remove_file(self.root.join(guid));
        }
        Ok(())
    }

    pub fn starting(&mut self, pipe: &mut Pipe, data: &Value) -> io::Result<()> {
        let guid = text(&data["guid"]);
        let url = clean(text(&data["url"]), 8192);
        let frame = text(&data["frameId"]);
        let pending = self
            .paused
            .iter()
            .position(|v| v.accepted.is_some() && v.transfer.url == url && v.frame == frame);
        if !valid_guid(guid) || (pending.is_none() && self.full()) {
            pipe.send("", "Browser.cancelDownload", json!({"guid":guid}))?;
            self.events.push(Event::Error("DOWNLOAD_LIMIT".into()));
            return Ok(());
        }
        let transfer = if let Some(index) = pending {
            self.paused.remove(index).transfer
        } else {
            // Blob and client-generated downloads can bypass response interception.
            Download {
                id: guid.to_owned(),
                url,
                name: safe_name(text(&data["suggestedFilename"])),
                received: 0,
                total: None,
                state: DownloadState::InProgress,
            }
        };
        if transfer.state == DownloadState::Cancelled {
            pipe.send("", "Browser.cancelDownload", json!({"guid":guid}))?;
        }
        self.events.push(Event::Download(transfer.clone()));
        self.ongoing.insert(guid.into(), transfer);
        Ok(())
    }

    pub fn progress(&mut self, data: &Value) {
        let guid = text(&data["guid"]);
        let Some(entry) = self.ongoing.get_mut(guid) else {
            return;
        };
        if entry.state == DownloadState::Cancelled {
            if data["state"] != "inProgress" {
                let _ = std::fs::remove_file(self.root.join(guid));
                self.ongoing.remove(guid);
            }
            return;
        }
        entry.received = data["receivedBytes"].as_f64().unwrap_or_default() as u64;
        if let Some(n) = data["totalBytes"].as_f64()
            && n > 0.0
        {
            entry.total = Some(n as u64);
        }
        let path = self.root.join(guid);
        entry.state = match text(&data["state"]) {
            "inProgress" => DownloadState::InProgress,
            "completed" if path.symlink_metadata().is_ok_and(|v| v.is_file()) => {
                self.complete.insert(entry.id.clone(), guid.to_owned());
                DownloadState::Finished(path)
            }
            "canceled" => DownloadState::Cancelled,
            _ => DownloadState::Failed,
        };
        self.events.push(Event::Download(entry.clone()));
        if entry.state != DownloadState::InProgress {
            self.ongoing.remove(guid);
        }
    }

    pub fn retire(&mut self, session: Option<&str>) {
        self.paused.retain_mut(|v| {
            let keep = session != Some(v.session.as_str())
                && v.accepted
                    .is_none_or(|at| at.elapsed() < Duration::from_secs(30));
            if !keep && v.transfer.state != DownloadState::Cancelled {
                v.transfer.state = DownloadState::Failed;
                self.events.push(Event::Download(v.transfer.clone()));
            }
            keep
        });
    }

    pub fn waiting(&self, session: &str) -> bool {
        self.paused
            .iter()
            .any(|v| v.session == session && v.accepted.is_none())
    }
}

fn suggested_name(disposition: &str, url: &str) -> String {
    let mut ordinary = None;
    for parameter in disposition.split(';') {
        let Some((key, value)) = parameter.trim().split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if key.eq_ignore_ascii_case("filename*")
            && let Some((encoding, rest)) = value.split_once('\'')
            && encoding.eq_ignore_ascii_case("UTF-8")
            && let Some((_, bytes)) = rest.split_once('\'')
            && let Ok(filename) = percent_decode_str(bytes).decode_utf8()
        {
            return safe_name(&filename);
        }
        if key.eq_ignore_ascii_case("filename") {
            ordinary = Some(value);
        }
    }
    if let Some(name) = ordinary {
        return safe_name(name);
    }
    let tail = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("");
    safe_name(&percent_decode_str(tail).decode_utf8_lossy())
}

fn header<'a>(data: &'a Value, name: &str) -> &'a str {
    data["responseHeaders"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| text(&v["name"]).eq_ignore_ascii_case(name))
        .map_or("", |v| text(&v["value"]))
}

fn safe_name(value: &str) -> String {
    let component = value.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut name = component
        .trim()
        .replace(|c: char| c.is_control() || "<>:\"|?*".contains(c), "_");
    name.truncate(name.trim_end_matches([' ', '.']).len());
    if name.is_empty() {
        return "download".into();
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let port = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || port.is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    {
        name.insert(0, '_');
    }
    // Leave room for collision suffixes while keeping extensions such as .tar.gz.
    if name.len() > 240 {
        let tail = name.ceil_char_boundary(name.len() - 48);
        let suffix = name[tail..].find('.').map_or(name.len(), |i| tail + i);
        let end = name.floor_char_boundary(240 - (name.len() - suffix));
        name.replace_range(end..suffix, "");
        name.truncate(name.trim_end_matches([' ', '.']).len());
    }
    name
}

fn valid_guid(guid: &str) -> bool {
    guid.len() == 36 && guid.bytes().all(|c| c == b'-' || c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_cannot_supply_a_private_storage_path() {
        assert_eq!(safe_name("../../folder/file.mp3"), "file.mp3");
        assert_eq!(safe_name(r"C:\folder\file.mp3"), "file.mp3");
        assert_eq!(safe_name(".."), "download");
        assert!(!valid_guid("../sensitive"));
        assert!(valid_guid("f82b02c4-12d8-41b4-9f58-22a503900c4e"));
    }

    #[test]
    fn suggested_names_are_portable_and_preserve_the_real_extension() {
        assert_eq!(safe_name("nul.mp3."), "_nul.mp3");
        assert_eq!(safe_name("Lpt².txt"), "_Lpt².txt");
        assert_eq!(safe_name("COM1 .bin "), "_COM1 .bin");
        assert_eq!(safe_name("COM10.txt"), "COM10.txt");
        assert_eq!(safe_name(r#"x?*<>|":.wav..."#), "x_______.wav");
        let short = safe_name(&format!("{}.tar.gz", "音乐".repeat(200)));
        assert!(short.len() <= 240);
        assert!(short.ends_with(".tar.gz"));
    }

    #[test]
    fn quoted_and_encoded_filenames_remain_single_components() {
        assert_eq!(
            suggested_name("attachment; filename=\"hello world.txt\"", ""),
            "hello world.txt"
        );
        assert_eq!(
            suggested_name(
                "attachment; filename=abc; filename*=UTF-8''%E6%AD%8C.mp3",
                ""
            ),
            "歌.mp3"
        );
        assert_eq!(
            suggested_name("", "https://host/%2e%2e%2Ftest%20file.txt?key=1"),
            "test file.txt"
        );
    }
}
