//! Page selection and prefetch decisions for a document preview.
use crate::Text;

pub struct Policy {
    pub max_cached_pages: usize,
    pub max_cache_bytes: usize,
    pub page_label: fn(usize) -> Text,
    pub page_number: fn(&str, usize) -> Result<usize, Text>,
    pub turn: fn(usize, usize, bool) -> Option<usize>,
    pub candidates: fn(usize, usize) -> Vec<usize>,
    pub fit: fn(&[(usize, usize)]) -> Vec<usize>,
}
