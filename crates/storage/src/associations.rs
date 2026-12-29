use std::collections::BTreeMap;
use tundra_sdk::associations::{FileHandler, normalize_extension};

pub(crate) fn normalize(entries: &mut BTreeMap<String, FileHandler>) -> Result<bool, String> {
    let mut changed = false;
    let mut error = None;
    for (key, handler) in std::mem::take(entries) {
        let Some(extension) = normalize_extension(&key)
            .filter(|ext| handler.supports_extension(ext) && !entries.contains_key(ext))
        else {
            error.get_or_insert_with(|| {
                i18n::tr!(
                    "launch-invalid-setting",
                    field = format!("file_associations.{key}")
                )
            });
            continue;
        };
        if let FileHandler::Command(line) = &handler
            && parse_file_command(line).is_none()
        {
            error.get_or_insert_with(|| {
                i18n::tr!(
                    "launch-invalid-file-command",
                    field = format!("file_associations.{key}.command"),
                    slot = "{file}"
                )
            });
            continue;
        }
        changed |= extension != key;
        entries.insert(extension, handler);
    }
    error.map_or(Ok(changed), Err)
}

/// Split the configured program and arguments before adding any file names.
/// Each returned template has exactly one file slot, never in the program name.
pub fn parse_file_command(input: &str) -> Option<Vec<String>> {
    if input.chars().any(char::is_control) {
        return None;
    }
    let mut args = shell_words::split(input).ok()?;
    let (program, options) = args.split_first()?;
    if program.trim().is_empty() || program.contains("{file}") {
        return None;
    }
    let mut has_slot = false;
    for arg in options {
        if arg.contains("{file}") {
            if has_slot || arg != "{file}" {
                return None;
            }
            has_slot = true;
        }
    }
    if !has_slot {
        args.push("{file}".into());
    }
    Some(args)
}
