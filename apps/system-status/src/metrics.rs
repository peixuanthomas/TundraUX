use std::collections::HashSet;
use tundra_sdk::dashboard::metrics::MetricRules;
use tundra_sdk::dashboard::{SystemStatusProcessSort, SystemStatusProcessSortColumn as Column};
use tundra_sdk::files::format_bytes;
use tundra_sdk::{Text, msg};

pub use tundra_sdk::dashboard::metrics::Process;

pub fn ranked_processes<'a>(
    cpu: impl Iterator<Item = Process<'a>>,
    memory: impl Iterator<Item = Process<'a>>,
    sort: SystemStatusProcessSort,
) -> Vec<Process<'a>> {
    // The same PID can appear in both samples. Keep the CPU sample on overlap.
    let mut seen = HashSet::new();
    let mut rows: Vec<_> = cpu
        .take(20)
        .chain(memory.take(20))
        .filter(|process| seen.insert(process.pid))
        .collect();
    rows.sort_by(|a, b| {
        let order = match sort.column {
            Column::Pid => a.pid.cmp(&b.pid),
            Column::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            Column::Cpu => a.cpu_percent.total_cmp(&b.cpu_percent),
            Column::Memory => a.memory_bytes.cmp(&b.memory_bytes),
        };
        let order = if sort.descending {
            order.reverse()
        } else {
            order
        };
        order.then_with(|| a.pid.cmp(&b.pid))
    });
    rows
}

pub fn format_rate(bytes_per_second: f64) -> String {
    let rate = bytes_per_second.max(0.0).round() as u64;
    format!("{}/s", format_bytes(rate))
}

fn storage_usage(total: Option<u64>, available: Option<u64>) -> Option<(u64, u64)> {
    let (total, available) = (total?, available?);
    (total > 0).then_some((total.checked_sub(available)?, total))
}

pub fn volume_usage(total: Option<u64>, available: Option<u64>) -> Option<String> {
    let (used, total) = storage_usage(total, available)?;
    Some(format!("{} / {}", format_bytes(used), format_bytes(total)))
}

pub fn memory_percent(used: u64, total: u64) -> u64 {
    used.saturating_mul(100).checked_div(total).unwrap_or(0)
}

pub fn storage_percent(total: Option<u64>, available: Option<u64>) -> Option<f64> {
    let (used, total) = storage_usage(total, available)?;
    Some(used as f64 * 100.0 / total as f64)
}

pub fn hottest(temperatures: impl Iterator<Item = f32>) -> Option<(usize, f32)> {
    temperatures
        .enumerate()
        .filter(|(_, value)| value.is_finite())
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

pub fn duration(seconds: u64) -> Text {
    let days = seconds / 86_400;
    let hours = seconds % 86_400 / 3_600;
    let minutes = seconds % 3_600 / 60;
    if days > 0 {
        msg!(
            "app-system-status-duration-days",
            days = days,
            hours = hours,
            minutes = minutes
        )
    } else if hours > 0 {
        msg!(
            "app-system-status-duration-hours",
            hours = hours,
            minutes = minutes
        )
    } else {
        msg!("app-system-status-duration-minutes", minutes = minutes)
    }
    .into()
}

pub fn sample_age(seconds: u64) -> Text {
    match seconds {
        0..=1 => msg!("app-system-status-just-now"),
        2..=59 => msg!("app-system-status-seconds-ago", seconds = seconds),
        60..=3_599 => msg!("app-system-status-minutes-ago", arg1 = seconds / 60),
        3_600..=86_399 => msg!("app-system-status-hours-ago", arg1 = seconds / 3_600),
        _ => msg!("app-system-status-days-ago", arg1 = seconds / 86_400),
    }
    .into()
}

pub const RULES: MetricRules = MetricRules {
    ranked_processes: |cpu, memory, sort| ranked_processes(cpu, memory, sort),
    format_rate,
    volume_usage,
    memory_percent,
    storage_percent,
    hottest: |temperatures| hottest(temperatures),
    duration,
    sample_age,
};
