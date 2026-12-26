use super::*;
use std::cmp::Ordering;
use std::collections::HashSet;

pub(super) fn filter(state: &BrowserState) -> SearchFilter {
    SearchFilter {
        query: state.query.to_lowercase(),
        show_hidden: state.show_hidden,
        show_system: state.show_system,
    }
}

pub(super) fn search_match(
    filter: &SearchFilter,
    name: &str,
    hidden: bool,
    system: bool,
) -> SearchMatch {
    if (!filter.show_hidden && hidden) || (!filter.show_system && system) {
        SearchMatch::Skip
    } else if filter.query.is_empty() || name.to_lowercase().contains(&filter.query) {
        SearchMatch::Include
    } else {
        SearchMatch::Traverse
    }
}

pub(super) fn project(
    state: &mut BrowserState,
    entries: Directory<'_>,
    reveal: Option<&Path>,
    picker: Option<&dyn Fn(&Path) -> bool>,
) -> Vec<usize> {
    let filter = filter(state);
    let mut visible = (0..entries.len)
        .filter(|&index| {
            let row = (entries.get)(index);
            search_match(
                &filter,
                row.name,
                row.hidden && reveal != Some(row.path),
                row.system,
            ) == SearchMatch::Include
                && picker.is_none_or(|accepts| {
                    row.kind == ExplorerEntryKind::Directory
                        || (row.kind == ExplorerEntryKind::File && accepts(row.path))
                })
        })
        .collect::<Vec<_>>();
    visible
        .sort_by(|&left, &right| compare_entries(state, (entries.get)(left), (entries.get)(right)));

    if !state.selected_paths.is_empty() {
        let paths = visible
            .iter()
            .map(|&index| (entries.get)(index).path)
            .collect::<HashSet<_>>();
        state
            .selected_paths
            .retain(|path| paths.contains(path.as_path()));
        state.selection_cleared = state.selected_paths.is_empty();
    }
    if !state.selection_cleared
        && !state.selection_mode
        && state.selected_paths.is_empty()
        && state.implicit_selection.as_ref().is_none_or(|path| {
            !visible
                .iter()
                .any(|&index| (entries.get)(index).path == path)
        })
    {
        state.implicit_selection = visible
            .first()
            .map(|&index| (entries.get)(index).path.to_owned());
    }
    visible
}

fn compare_entries(state: &BrowserState, left: FileRow<'_>, right: FileRow<'_>) -> Ordering {
    if state.folders_first {
        let directory_order = directory_rank(left.kind).cmp(&directory_rank(right.kind));
        if directory_order != Ordering::Equal {
            return directory_order;
        }
    }

    let primary = match state.sort_field {
        ExplorerSortField::Name => directional_order(
            natural_name_compare(left.name, right.name, state.case_sensitive_sort),
            state.sort_direction,
        ),
        ExplorerSortField::Type => directional_order(
            natural_name_compare(left.type_label, right.type_label, state.case_sensitive_sort),
            state.sort_direction,
        ),
        ExplorerSortField::Size => compare_optional(
            (left.kind == ExplorerEntryKind::File).then_some(left.size),
            (right.kind == ExplorerEntryKind::File).then_some(right.size),
            state.sort_direction,
        ),
        ExplorerSortField::Modified => {
            compare_optional(left.modified, right.modified, state.sort_direction)
        }
    };

    primary
        .then_with(|| natural_name_compare(left.name, right.name, state.case_sensitive_sort))
        .then_with(|| left.path.cmp(right.path))
}

fn directional_order(order: Ordering, direction: ExplorerSortDirection) -> Ordering {
    match direction {
        ExplorerSortDirection::Ascending => order,
        ExplorerSortDirection::Descending => order.reverse(),
    }
}

fn compare_optional<T: Ord + Copy>(
    left: Option<T>,
    right: Option<T>,
    direction: ExplorerSortDirection,
) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => directional_order(left.cmp(&right), direction),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn natural_name_compare(left: &str, right: &str, case_sensitive: bool) -> Ordering {
    if case_sensitive {
        return natural_byte_compare(left.as_bytes(), right.as_bytes(), false);
    }

    if left.is_ascii() && right.is_ascii() {
        return natural_byte_compare(left.as_bytes(), right.as_bytes(), true);
    }

    let left = left.to_lowercase();
    let right = right.to_lowercase();
    natural_byte_compare(left.as_bytes(), right.as_bytes(), false)
}

fn natural_byte_compare(left: &[u8], right: &[u8], fold_ascii_case: bool) -> Ordering {
    let mut left_index = 0usize;
    let mut right_index = 0usize;

    while left_index < left.len() && right_index < right.len() {
        if left[left_index].is_ascii_digit() && right[right_index].is_ascii_digit() {
            let left_end = digit_run_end(left, left_index);
            let right_end = digit_run_end(right, right_index);
            let left_digits = &left[left_index..left_end];
            let right_digits = &right[right_index..right_end];
            let left_trimmed = trim_leading_zeroes(left_digits);
            let right_trimmed = trim_leading_zeroes(right_digits);
            let order = left_trimmed
                .len()
                .cmp(&right_trimmed.len())
                .then_with(|| left_trimmed.cmp(right_trimmed))
                .then_with(|| left_digits.len().cmp(&right_digits.len()));
            if order != Ordering::Equal {
                return order;
            }
            left_index = left_end;
            right_index = right_end;
            continue;
        }

        let left_byte = if fold_ascii_case {
            left[left_index].to_ascii_lowercase()
        } else {
            left[left_index]
        };
        let right_byte = if fold_ascii_case {
            right[right_index].to_ascii_lowercase()
        } else {
            right[right_index]
        };
        let order = left_byte.cmp(&right_byte);
        if order != Ordering::Equal {
            return order;
        }
        left_index += 1;
        right_index += 1;
    }

    left.len().cmp(&right.len())
}

fn digit_run_end(bytes: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    end
}

fn trim_leading_zeroes(bytes: &[u8]) -> &[u8] {
    let first_non_zero = bytes
        .iter()
        .position(|byte| *byte != b'0')
        .unwrap_or(bytes.len().saturating_sub(1));
    &bytes[first_non_zero..]
}

fn directory_rank(kind: ExplorerEntryKind) -> u8 {
    match kind {
        ExplorerEntryKind::Directory => 0,
        ExplorerEntryKind::File | ExplorerEntryKind::Other => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_case_insensitive_sort_is_natural() {
        assert_eq!(
            natural_name_compare("FILE2.txt", "file10.TXT", false),
            Ordering::Less
        );
        assert_eq!(
            natural_name_compare("File02.txt", "file2.txt", false),
            Ordering::Greater
        );
        assert_eq!(
            natural_name_compare("README", "readme", false),
            Ordering::Equal
        );
    }

    #[test]
    fn unicode_case_folding_keeps_natural_numeric_order() {
        assert_eq!(
            natural_name_compare("Ä2.txt", "ä10.txt", false),
            Ordering::Less
        );
    }
}
