use std::path::Path;
use tundra_sdk::{
    Text,
    files::{ExplorerEntryKind, binary_size},
    msg,
    settings::ExplorerSizeFormat,
};

pub fn size_label(bytes: u64, format: ExplorerSizeFormat) -> String {
    if format == ExplorerSizeFormat::Bytes || bytes < 1024 {
        return format!("{bytes} B");
    }
    let (value, unit) = binary_size(bytes);
    if value >= 10.0 {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}

#[derive(Default)]
pub struct Attributes {
    pub readonly: bool,
    pub hidden: bool,
    pub system: bool,
    pub archive: bool,
    pub symlink: bool,
    pub junction: bool,
    pub reparse: bool,
    pub shortcut: bool,
}

impl Attributes {
    pub fn labels(&self) -> Vec<String> {
        let mut labels = Vec::new();
        if self.readonly {
            labels.push(msg!("app-explorer-attr-readonly").render_current());
        }
        if self.hidden {
            labels.push(msg!("app-explorer-attr-hidden").render_current());
        }
        if self.system {
            labels.push(msg!("app-explorer-attr-system").render_current());
        }
        if self.archive {
            labels.push(msg!("app-explorer-attr-archive").render_current());
        }
        if self.symlink {
            labels.push(msg!("app-explorer-attr-symlink").render_current());
        }
        if self.junction {
            labels.push(msg!("app-explorer-attr-junction").render_current());
        }
        if self.reparse {
            labels.push(msg!("app-explorer-attr-reparse").render_current());
        }
        if self.shortcut {
            labels.push(msg!("app-explorer-attr-shortcut").render_current());
        }
        labels
    }
}

pub struct Item<'a> {
    pub name: &'a str,
    pub path: &'a Path,
    pub kind: ExplorerEntryKind,
    pub type_label: Text,
    pub size: u64,
    pub modified: Option<String>,
    pub attributes: Vec<String>,
    pub original: Option<&'a Path>,
    pub policy: Option<&'a str>,
}

pub struct Dialog {
    pub title: Text,
    pub rows: Vec<(Text, Text)>,
    pub close: Text,
}

pub fn dialog(
    item: Option<Item<'_>>,
    selected: usize,
    trash: bool,
    format: ExplorerSizeFormat,
) -> Dialog {
    let close = msg!("app-explorer-close").into();
    let Some(item) = item else {
        let selection = if selected == 0 {
            msg!("app-explorer-no-item-selected")
        } else {
            msg!("app-explorer-selection-count", count = selected)
        };
        return Dialog {
            title: msg!("app-explorer-properties").into(),
            rows: vec![(msg!("app-explorer-selection").into(), selection.into())],
            close,
        };
    };
    let mut rows = vec![
        (
            msg!("app-explorer-property-name").into(),
            Text::from(item.name),
        ),
        (
            msg!("app-explorer-property-path").into(),
            Text::from(item.path.display().to_string()),
        ),
    ];
    if trash {
        let original = item
            .original
            .map(|path| Text::from(path.display().to_string()))
            .unwrap_or_else(|| msg!("app-explorer-property-unavailable").into());
        rows.push((msg!("app-explorer-property-original").into(), original));
    }
    rows.push((msg!("app-explorer-property-type").into(), item.type_label));
    let size = if item.kind == ExplorerEntryKind::Directory {
        Text::from("--")
    } else {
        Text::from(size_label(item.size, format))
    };
    rows.push((msg!("app-explorer-property-size").into(), size));
    let modified = item
        .modified
        .map(Text::from)
        .unwrap_or_else(|| msg!("app-explorer-property-unknown").into());
    rows.push((msg!("app-explorer-property-modified").into(), modified));
    let attributes = if item.attributes.is_empty() {
        msg!("app-explorer-property-none").into()
    } else {
        Text::from(item.attributes.join(", "))
    };
    rows.push((msg!("app-explorer-property-attributes").into(), attributes));
    if let Some(reason) = item.policy {
        rows.push((
            msg!("app-explorer-property-open-policy").into(),
            Text::from(reason),
        ));
    }
    Dialog {
        title: msg!("app-explorer-property-title", arg1 = item.name).into(),
        rows,
        close,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ExplorerSizeFormat::*;

    #[test]
    fn binary_sizes_keep_one_decimal_below_ten_and_raw_mode_never_rounds() {
        assert_eq!(size_label(1023, HumanBinary), "1023 B");
        assert_eq!(size_label(1536, HumanBinary), "1.5 KiB");
        assert_eq!(size_label(10 * 1024, HumanBinary), "10 KiB");
        assert_eq!(size_label(1 << 40, Bytes), "1099511627776 B");
    }

    #[test]
    fn properties_cover_selection_trash_attributes_and_policy_in_both_languages() {
        for (lang, empty, unavailable, none) in [
            ("en-US", "No item selected", "Unavailable", "None"),
            ("zh-CN", "未选择项目", "不可用", "无"),
        ] {
            crate::RESOURCES
                .with_language(lang, || {
                    let selection = dialog(None, 0, false, Bytes);
                    assert_eq!(selection.rows.len(), 1);
                    assert_eq!(selection.rows[0].1.render_current(), empty);
                    assert!(
                        dialog(None, 12, false, Bytes).rows[0]
                            .1
                            .render_current()
                            .contains("12")
                    );
                    let item = || Item {
                        name: "文件",
                        path: Path::new("data/文件"),
                        kind: ExplorerEntryKind::File,
                        type_label: Text::from("file"),
                        size: 1536,
                        modified: None,
                        attributes: vec![],
                        original: None,
                        policy: None,
                    };
                    let regular = dialog(Some(item()), 1, false, HumanBinary);
                    assert_eq!(regular.rows.len(), 6);
                    assert_eq!(regular.rows[3].1.render_current(), "1.5 KiB");
                    assert_eq!(regular.rows[5].1.render_current(), none);
                    let trashed = dialog(Some(item()), 1, true, Bytes);
                    assert_eq!(trashed.rows[2].1.render_current(), unavailable);
                    let attributes = Attributes {
                        hidden: true,
                        readonly: true,
                        ..Default::default()
                    }
                    .labels();
                    assert_eq!(attributes.len(), 2);
                    let folder = dialog(
                        Some(Item {
                            kind: ExplorerEntryKind::Directory,
                            original: Some(Path::new("before")),
                            policy: Some("restricted"),
                            attributes: attributes.clone(),
                            ..item()
                        }),
                        1,
                        true,
                        HumanBinary,
                    );
                    assert_eq!(folder.rows[2].1.render_current(), "before");
                    assert_eq!(folder.rows[4].1.render_current(), "--");
                    assert_eq!(folder.rows[6].1.render_current(), attributes.join(", "));
                    assert_eq!(folder.rows[7].1.render_current(), "restricted");
                })
                .unwrap();
        }
    }
}
