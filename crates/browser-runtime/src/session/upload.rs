use super::{Reply, Session};
use crate::{Event, Upload, page::text};
use platform::PickerFilter;
use serde_json::{Value, json};
use std::io;
use std::path::{Component, PathBuf};

pub(super) struct Chooser {
    object: String,
    request: Upload,
}

pub(super) enum Request {
    World(u64, bool),
    Object(bool),
    Inspect(String, bool),
    Confirm(Chooser, Vec<PathBuf>),
    Delivered,
}

// The object belongs to an isolated world in the frame that opened the chooser.
const DETAILS: &str = r#"function(){
    if (!this.isConnected || this.ownerDocument !== document || !(this instanceof HTMLInputElement)
        || this.type !== 'file' || this.webkitdirectory || this.matches(':disabled')) return null;
    return {origin: self.origin, accept:this.accept, multiple:this.multiple};
}"#;

impl Session<'_> {
    pub(super) fn open_chooser(&mut self, tab: u64, data: &Value) -> io::Result<()> {
        let (Some(node), Some(frame)) = (data["backendNodeId"].as_u64(), data["frameId"].as_str())
        else {
            self.events.push(Event::Error("INVALID_UPLOAD".into()));
            return Ok(());
        };
        self.request(
            tab,
            "Page.createIsolatedWorld",
            json!({
                "frameId":frame,"worldName":"TundraUX"
            }),
            Reply::File(Request::World(node, data["mode"] == "selectMultiple")),
        )
    }

    fn inspect(&mut self, tab: u64, object: &str, request: Request) -> io::Result<()> {
        self.request(
            tab,
            "Runtime.callFunctionOn",
            json!({
                "objectId":object,"functionDeclaration":DETAILS,"returnByValue":true
            }),
            Reply::File(request),
        )
    }

    fn release(&mut self, tab: u64, object: String) -> io::Result<()> {
        self.send(tab, "Runtime.releaseObject", json!({"objectId":object}))?;
        Ok(())
    }

    pub(super) fn upload(&mut self, id: u64, paths: Vec<PathBuf>) -> io::Result<()> {
        let Some(state) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.picker.as_ref().is_some_and(|c| c.request.id == id))
        else {
            self.events.push(Event::Error("STALE_ELEMENT".into()));
            return Ok(());
        };
        let tab = state.info.id;
        let chooser = state.picker.take().unwrap();
        if paths.is_empty() || tab != self.active {
            if !paths.is_empty() {
                self.events.push(Event::Error("STALE_ELEMENT".into()));
            }
            return self.release(tab, chooser.object);
        }
        let object = chooser.object.clone();
        self.inspect(tab, &object, Request::Confirm(chooser, paths))
    }

    pub(super) fn file_reply(
        &mut self,
        tab: u64,
        request: Request,
        data: &Value,
    ) -> io::Result<()> {
        match request {
            Request::World(node, multiple) => {
                if let Some(world) = data["executionContextId"].as_u64() {
                    return self.request(
                        tab,
                        "DOM.resolveNode",
                        json!({
                            "backendNodeId":node,"executionContextId":world
                        }),
                        Reply::File(Request::Object(multiple)),
                    );
                }
            }
            Request::Object(multiple) => {
                if let Some(object) = data["object"]["objectId"].as_str() {
                    return self.inspect(
                        tab,
                        object,
                        Request::Inspect(object.to_owned(), multiple),
                    );
                }
            }
            Request::Inspect(object, multiple) => {
                if let Some(info) = details(self.next(), data)
                    && info.multiple == multiple
                    && tab == self.active
                    && let Some(state) = self.tab_mut(tab)
                    && state.picker.is_none()
                {
                    state.picker = Some(Chooser {
                        object,
                        request: info.clone(),
                    });
                    self.events.push(Event::Upload(info));
                    return Ok(());
                }
                self.release(tab, object)?;
            }
            Request::Confirm(chooser, paths) => {
                let info = chooser.request;
                let valid = tab == self.active
                    && details(info.id, data).as_ref() == Some(&info)
                    && files_allowed(&info, &paths);
                if valid {
                    self.request(
                        tab,
                        "DOM.setFileInputFiles",
                        json!({
                            "files":paths,"objectId":chooser.object
                        }),
                        Reply::File(Request::Delivered),
                    )?;
                }
                self.release(tab, chooser.object)?;
                if valid {
                    return Ok(());
                }
            }
            Request::Delivered if data.is_object() => {
                self.view.invalidate();
                return Ok(());
            }
            Request::Delivered => {}
        }
        self.events.push(Event::Error("INVALID_UPLOAD".into()));
        Ok(())
    }
}

fn details(id: u64, data: &Value) -> Option<Upload> {
    let value = &data["result"]["value"];
    let origin = crate::page::origin(text(&value["origin"]))?;
    let accept = value["accept"].as_str()?;
    if accept.len() > 4096 {
        return None;
    }
    let accept = accept
        .split(',')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(",");
    if accept.contains(char::is_control) {
        return None;
    }
    Some(Upload {
        id,
        origin,
        accept,
        multiple: value["multiple"].as_bool()?,
    })
}

fn files_allowed(request: &Upload, paths: &[PathBuf]) -> bool {
    let filter = PickerFilter::files(&request.accept);
    !paths.is_empty()
        && (request.multiple || paths.len() == 1)
        && paths.iter().all(|path| {
            path.is_absolute()
                && path.to_str().is_some()
                && !path.components().any(|p| p == Component::ParentDir)
                && filter.accepts(path)
                && platform::validate_no_follow_path(path, true).is_ok()
                && path.symlink_metadata().is_ok_and(|meta| meta.is_file())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn confirmation_rechecks_the_file_type_count_and_path() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().canonicalize().unwrap();
        let file = dir.join("selected.TXT");
        let other = dir.join("other.pdf");
        fs::write(&file, b"test").unwrap();
        fs::write(&other, b"test").unwrap();
        let request = Upload {
            id: 1,
            origin: "https://example.org".into(),
            multiple: false,
            accept: "text/plain".into(),
        };
        assert!(files_allowed(&request, std::slice::from_ref(&file)));
        assert!(!files_allowed(&request, &[file.clone(), file.clone()]));
        assert!(!files_allowed(&request, &[other]));
        let unrestricted = Upload {
            accept: String::new(),
            ..request
        };
        assert!(!files_allowed(&unrestricted, std::slice::from_ref(&dir)));
        assert!(!files_allowed(
            &unrestricted,
            &[PathBuf::from("relative.txt")]
        ));
        assert!(!files_allowed(&unrestricted, &[dir.join("missing.txt")]));
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let link = dir.join("file.txt");
            let folder = dir.join("link");
            symlink(&file, &link).unwrap();
            symlink(&dir, &folder).unwrap();
            assert!(!files_allowed(&unrestricted, &[link]));
            assert!(!files_allowed(
                &unrestricted,
                &[folder.join("selected.TXT")]
            ));
        }
    }
}
