use tundra_sdk::{Text, msg};

pub const MAX_CACHED_PAGES: usize = 12;
pub const MAX_CACHE_BYTES: usize = 32 * 1024 * 1024;
const PREFETCH_RADIUS: usize = 2;

pub fn page_label(total: usize) -> Text {
    msg!("app-editor-pdf-page-number", total = total).into()
}

pub fn page_number(value: &str, total: usize) -> Result<usize, Text> {
    value
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|page| (1..=total).contains(page))
        .map(|page| page - 1)
        .ok_or_else(|| msg!("app-editor-pdf-page-invalid", total = total).into())
}

pub fn turn(page: usize, total: usize, forward: bool) -> Option<usize> {
    page.checked_add_signed(if forward { 1 } else { -1 })
        .filter(|&next| next < total)
}

pub fn targets(page: usize, total: usize, estimate: impl Fn(usize) -> usize) -> Vec<usize> {
    let radius = if total <= MAX_CACHED_PAGES {
        total - 1
    } else {
        PREFETCH_RADIUS
    };
    let neighbors = (1..=radius).flat_map(|distance| {
        [
            (page + distance < total).then_some(page + distance),
            page.checked_sub(distance),
        ]
        .into_iter()
        .flatten()
    });
    let mut remaining = MAX_CACHE_BYTES;
    std::iter::once(page)
        .chain(neighbors)
        .filter(|&page| {
            let cost = estimate(page);
            if cost > remaining {
                return false;
            }
            remaining -= cost;
            true
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jumps_and_page_turns_respect_the_document_bounds() {
        assert_eq!(page_number(" 2 ", 2), Ok(1));
        for value in ["", "0", "-1", "3", "1.5"] {
            assert!(page_number(value, 2).is_err());
        }
        assert_eq!(turn(0, 2, false), None);
        assert_eq!(turn(1, 2, true), None);
        assert_eq!(turn(0, 2, true), Some(1));
        assert_eq!(turn(1, 2, false), Some(0));
    }

    #[test]
    fn prefetch_prefers_the_next_page_and_skips_pages_that_do_not_fit() {
        assert_eq!(targets(2, 6, |_| 1), [2, 3, 1, 4, 0, 5]);
        assert_eq!(targets(3, 15, |_| 1), [3, 4, 2, 5, 1]);
        assert_eq!(
            targets(2, 6, |page| if page == 3 {
                MAX_CACHE_BYTES
            } else {
                MAX_CACHE_BYTES / 3
            }),
            [2, 1, 4]
        );
    }
}
