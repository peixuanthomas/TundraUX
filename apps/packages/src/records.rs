use PackageScope::*;
use tundra_sdk::{PackageList, PackageScope, Record, msg};

pub(super) fn populate(scope: PackageScope, list: &mut PackageList) {
    if list.backend.is_empty() {
        return;
    }
    let columns = match scope {
        Sources => vec![
            msg!("app-packages-column-source").render_current(),
            msg!("app-packages-column-state").render_current(),
            msg!("app-packages-column-file").render_current(),
        ],
        Conflicts => vec![
            msg!("app-packages-column-current").render_current(),
            msg!("app-packages-column-preserved").render_current(),
        ],
        Status => vec![
            msg!("app-packages-column-state").render_current(),
            msg!("app-packages-column-next").render_current(),
        ],
        _ => {
            let mut columns = vec![
                msg!("app-packages-column-package").render_current(),
                msg!("app-packages-column-installed").render_current(),
                msg!("app-packages-column-available").render_current(),
            ];
            if list.backend == "brew" {
                columns.push(msg!("app-packages-column-type").render_current());
            }
            columns
        }
    };
    list.columns = columns;
    if list.backend == "pacman" && matches!(scope, Installed | Updates | Search) {
        let warning = msg!("app-packages-pacman-cache").into();
        if let Some(first) = list.notices.first_mut() {
            *first = warning;
        } else {
            list.notices.push(warning);
        }
    }
    for row in &mut list.rows {
        if matches!(scope, Sources | Conflicts | Status) {
            maintenance_record(row, scope, &list.columns);
        } else {
            record(row, &list.backend);
        }
    }
}

fn maintenance_record(row: &mut Record, scope: PackageScope, columns: &[String]) {
    let cells = &mut row.cells;
    for (index, cell) in cells.iter_mut().enumerate() {
        let key = match (scope, index, cell.as_str()) {
            (Sources, 0, "Included source file") => "app-packages-included",
            (Sources, 1, "enabled") => "app-packages-enabled",
            (Sources, 1, "disabled") => "app-packages-disabled",
            (Sources, 1, "inherited") => "app-packages-inherited",
            (Status, 1, "Wait, then refresh") => "app-packages-wait",
            (Status, 1, "Check database after a failure") => "app-packages-check-after-failure",
            _ => continue,
        };
        *cell = msg!(key).render_current();
    }
    let mut details: Vec<_> = columns.iter().cloned().zip(cells.iter().cloned()).collect();
    match scope {
        Status => details.push((
            msg!("app-packages-locks").render_current(),
            msg!("app-packages-lock-safety").render_current(),
        )),
        Conflicts => details.push((
            msg!("app-packages-merge").render_current(),
            msg!("app-packages-merge-help").render_current(),
        )),
        _ => {}
    }
    row.details = details;
}

pub(super) fn record(row: &mut Record, backend: &str) {
    if backend.is_empty() {
        return;
    }
    let summary = match backend {
        "brew" => row.cells.get(4),
        "winget" => None,
        _ => row.cells.get(3),
    }
    .cloned()
    .unwrap_or_default();
    let linux = matches!(backend, "apt/dpkg" | "dnf4" | "dnf5" | "pacman");
    let mut details = Vec::new();
    for (key, value) in &row.details {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed == "—" || trimmed == summary.trim() {
            continue;
        }
        let field = if linux {
            linux_detail(key, value)
        } else {
            (key.clone(), value.clone())
        };
        if !details.contains(&field) {
            details.push(field);
        }
    }
    let name = row.cells.first().unwrap_or(&row.id).clone();
    let (installed, available) = if backend == "brew" { (2, 3) } else { (1, 2) };
    let cell = |index| row.cells.get(index).cloned().unwrap_or_default();
    let mut cells = vec![name, cell(installed), cell(available)];
    if backend == "brew" {
        cells.push(cell(1));
    }
    row.cells = cells;
    row.summary = summary;
    row.details = details;
}

fn linux_detail(key: &str, value: &str) -> (String, String) {
    let label = match key {
        "Package" => "app-packages-detail-package",
        "Architecture" => "app-packages-detail-architecture",
        "Installed" => "app-packages-detail-installed",
        "Available" => "app-packages-detail-available",
        "Description" => "app-packages-detail-description",
        "Repository" => "app-packages-detail-source",
        "Package status" => "app-packages-detail-package-status",
        "Homepage" => "app-packages-detail-homepage",
        "Cached repository version" => "app-packages-detail-cached-version",
        "Installed architecture" => "app-packages-detail-installed-arch",
        "Repository architecture" => "app-packages-detail-repository-arch",
        "Installed versions" => "app-packages-detail-installed-versions",
        "Removal scope" => "app-packages-detail-removal-scope",
        "Depends" | "Depends On" => "app-packages-detail-depends",
        "Pre-Depends" => "app-packages-detail-pre-depends",
        "Recommends" => "app-packages-detail-recommends",
        "Suggests" => "app-packages-detail-suggests",
        "Conflicts" | "Conflicts With" => "app-packages-detail-conflicts",
        "Breaks" => "app-packages-detail-breaks",
        "Replaces" => "app-packages-detail-replaces",
        "Essential" => "app-packages-detail-essential",
        "Priority" => "app-packages-detail-priority",
        "Section" => "app-packages-detail-section",
        "Size" | "Download Size" => "app-packages-detail-size",
        "Installed-Size" | "Installed Size" => "app-packages-detail-installed-size",
        "Licenses" => "app-packages-detail-licenses",
        "URL" => "app-packages-detail-url",
        "Provides" => "app-packages-detail-provides",
        "Optional Deps" => "app-packages-detail-optional-deps",
        "Install Reason" => "app-packages-detail-install-reason",
        _ => return (key.into(), value.into()),
    };
    let value = if key == "Removal scope" {
        msg!("app-packages-removal-versions").render_current()
    } else {
        value.into()
    };
    (msg!(label).render_current(), value)
}
