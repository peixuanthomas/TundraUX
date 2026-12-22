use tundra_sdk::document::text::{TableColumnEdge, TableColumnEdit};
use tundra_sdk::{Text, msg};

pub fn begin_resize(index: usize, width: usize) -> Text {
    msg!("app-editor-table-resizing", arg1 = index + 1, width = width).into()
}

pub fn resized(index: usize, width: usize) -> Text {
    msg!("app-editor-table-width", arg1 = index + 1, width = width).into()
}

pub fn edited(edge: TableColumnEdge, edit: TableColumnEdit, changed: bool) -> Option<Text> {
    if !changed {
        return (edit == TableColumnEdit::Remove)
            .then(|| msg!("app-editor-table-last-column").into());
    }
    let action = match edit {
        TableColumnEdit::Insert => msg!("app-editor-table-added"),
        TableColumnEdit::Remove => msg!("app-editor-table-removed"),
    };
    let side = match edge {
        TableColumnEdge::Left => msg!("app-editor-table-left"),
        TableColumnEdge::Right => msg!("app-editor-table-right"),
    };
    Some(
        msg!(
            "app-editor-table-edited",
            action = Text::from(action),
            side = Text::from(side)
        )
        .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_successful_edits_report_the_side() {
        use TableColumnEdge::*;
        use TableColumnEdit::*;
        crate::RESOURCES
            .with_language("en-US", || {
                assert_eq!(
                    edited(Left, Insert, true).unwrap().render_current(),
                    "Table column added on the left"
                );
                assert_eq!(
                    edited(Right, Remove, true).unwrap().render_current(),
                    "Table column removed on the right"
                );
                assert_eq!(
                    edited(Right, Remove, false).unwrap().render_current(),
                    "A table must keep at least one column"
                );
                assert!(edited(Left, Insert, false).is_none());
            })
            .unwrap();
    }
}
