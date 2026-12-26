use file_service::{
    ExplorerClipboard, ExplorerClipboardMode, ExplorerFileService, ExplorerSharedRequest,
    ExplorerSharedSnapshot,
};

#[test]
fn a_partial_move_keeps_unfinished_cut_paths_in_selection_order() {
    let files = ExplorerFileService::default();
    let platform = platform::native_platform();
    let paths: Vec<std::path::PathBuf> = (0..8_192)
        .map(|index| format!("directory/{index}").into())
        .collect();
    let moved = paths.iter().step_by(2).rev().cloned().collect();
    let remaining: Vec<_> = paths.iter().skip(1).step_by(2).cloned().collect();
    let result = files
        .apply_shared_request(
            ExplorerSharedRequest::Batch(vec![
                ExplorerSharedRequest::SetClipboard(Some(ExplorerClipboard {
                    mode: ExplorerClipboardMode::Cut,
                    paths,
                })),
                ExplorerSharedRequest::ConsumeCutPaths(moved),
                ExplorerSharedRequest::SetBusy(false),
            ]),
            None,
            platform.as_ref(),
        )
        .unwrap();
    assert_eq!(result.clipboard.unwrap().paths, remaining);
    assert!(!result.busy);
}

#[test]
fn clipboard_request_and_reply_keep_non_unicode_paths() {
    #[cfg(unix)]
    let name = {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(b"bad\xff.txt".to_vec())
    };
    #[cfg(windows)]
    let name = {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[b'a' as u16, 0xd800])
    };
    let path = std::env::temp_dir().join(name);
    let files = ExplorerFileService::default();
    let platform = platform::native_platform();
    let execute = |request: ExplorerSharedRequest| {
        let request = serde_json::from_slice(&serde_json::to_vec(&request).unwrap()).unwrap();
        let reply = files
            .apply_shared_request(request, None, platform.as_ref())
            .unwrap();
        serde_json::from_slice::<ExplorerSharedSnapshot>(&serde_json::to_vec(&reply).unwrap())
            .unwrap()
    };
    let snapshot = execute(ExplorerSharedRequest::SetClipboard(Some(
        ExplorerClipboard {
            paths: vec![path.clone()],
            mode: ExplorerClipboardMode::Cut,
        },
    )));
    assert_eq!(snapshot.clipboard.unwrap().paths, [path.clone()]);
    let snapshot = execute(ExplorerSharedRequest::ConsumeCutPaths(vec![path]));
    assert!(snapshot.clipboard.is_none());
}
