//! Metric inputs and the application's derived display values.
use super::SystemStatusProcessSort;
use crate::Text;

#[derive(Clone, Copy, Debug)]
pub struct Process<'a> {
    pub pid: u32,
    pub name: &'a str,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

pub struct MetricRules {
    pub ranked_processes: for<'a> fn(
        cpu: &mut dyn Iterator<Item = Process<'a>>,
        memory: &mut dyn Iterator<Item = Process<'a>>,
        sort: SystemStatusProcessSort,
    ) -> Vec<Process<'a>>,
    pub format_rate: fn(f64) -> String,
    pub volume_usage: fn(total: Option<u64>, available: Option<u64>) -> Option<String>,
    pub memory_percent: fn(used: u64, total: u64) -> u64,
    pub storage_percent: fn(total: Option<u64>, available: Option<u64>) -> Option<f64>,
    pub hottest: fn(&mut dyn Iterator<Item = f32>) -> Option<(usize, f32)>,
    pub duration: fn(u64) -> Text,
    pub sample_age: fn(u64) -> Text,
}
