use tundra_sdk::{
    Text,
    associations::{FileHandler, normalize_extension},
    msg,
};

pub fn parse_suffix(raw: &str) -> Result<String, Text> {
    normalize_extension(raw)
        .ok_or_else(|| msg!("app-settings-invalid-suffix", suffix = format!("{raw:?}")).into())
}

pub fn choices(suffixes: &[String]) -> impl Iterator<Item = FileHandler> {
    [
        FileHandler::Editor,
        FileHandler::Html,
        FileHandler::Music,
        FileHandler::Video,
        FileHandler::Archive,
        FileHandler::SystemDefault,
        FileHandler::Command(String::new()),
    ]
    .into_iter()
    .filter(|handler| {
        suffixes
            .iter()
            .all(|suffix| handler.supports_extension(suffix))
    })
}

pub fn label(handler: &FileHandler) -> String {
    match handler {
        FileHandler::Editor => msg!("app-settings-handler-editor"),
        FileHandler::Html => msg!("app-settings-handler-browser"),
        FileHandler::Video => msg!("app-settings-handler-video"),
        FileHandler::Music => msg!("app-settings-handler-music"),
        FileHandler::Archive => msg!("app-settings-handler-archive"),
        FileHandler::SystemDefault => msg!("app-settings-system-default"),
        FileHandler::Command(_) => msg!("app-settings-handler-custom"),
    }
    .render_current()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_handlers_are_the_intersection_of_supported_file_types() {
        use FileHandler::*;
        assert!(choices(&["mp4".into(), "live.mkv".into()]).any(|h| h == Video));
        assert!(choices(&["mp3".into(), "live.wav".into()]).any(|h| h == Music));
        assert!(choices(&["htm".into(), "html".into()]).any(|h| h == Html));
        assert!(choices(&["zip".into(), "tar.gz".into()]).any(|h| h == Archive));
        assert_eq!(
            choices(&["mp3".into(), "html".into(), "zip".into()]).collect::<Vec<_>>(),
            [Editor, SystemDefault, Command(String::new())]
        );
    }

    #[test]
    fn one_normalized_suffix_per_row() {
        assert_eq!(parse_suffix(" .D.Ts ").unwrap(), "d.ts");
        assert_eq!(parse_suffix("C++").unwrap(), "c++");
        for raw in ["", ".", "a..b", "bad/path", "md.", "txt,md", "md rs"] {
            assert!(parse_suffix(raw).is_err());
        }
    }
}
