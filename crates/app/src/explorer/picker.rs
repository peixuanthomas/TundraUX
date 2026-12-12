use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerFilter {
    Folders,
    Files(Vec<String>),
}

impl PickerFilter {
    pub fn files(accept: &str) -> Self {
        Self::Files(
            accept
                .split(',')
                .map(str::trim)
                .filter(|s| (s.starts_with('.') && s.len() > 1) || s.contains('/'))
                .map(str::to_ascii_lowercase)
                .collect(),
        )
    }

    pub fn accepts(&self, path: &Path) -> bool {
        let Self::Files(types) = self else {
            return false;
        };
        if types.is_empty() {
            return true;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let mime = mime_guess::from_path(path);
        types.iter().any(|spec| {
            if spec.starts_with('.') {
                return name.ends_with(spec);
            }
            spec == "*/*"
                || mime
                    .iter_raw()
                    .any(|candidate| match spec.strip_suffix("/*") {
                        Some(group) => candidate
                            .split_once('/')
                            .is_some_and(|(prefix, _)| prefix == group),
                        None => candidate.eq_ignore_ascii_case(spec),
                    })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_web_mime_groups_extensions_and_unrestricted_files() {
        let filter = PickerFilter::files("image/*, .TaR.gZ, application/pdf");
        for name in ["猫.JPEG", "x.PDF", "A.tar.gz"] {
            assert!(filter.accepts(Path::new(name)));
        }
        assert!(!filter.accepts(Path::new("foo.png.sh")));
        assert!(PickerFilter::files("").accepts(Path::new("无后缀")));
        assert!(!PickerFilter::Folders.accepts(Path::new("a.txt")));
    }
}
