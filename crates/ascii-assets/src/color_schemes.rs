use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct ColorScheme {
    pub id: String,
    pub canvas: u32,
    pub surface: u32,
    pub raised: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub border: u32,
    pub danger: u32,
}

#[derive(Deserialize)]
struct Catalog {
    scheme: Vec<ColorScheme>,
}

pub fn color_schemes() -> &'static [ColorScheme] {
    static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
        toml::from_str(include_str!("../assets/themes/default/color_schemes.toml"))
            .expect("valid bundled color schemes")
    });
    &CATALOG.scheme
}

pub fn color_scheme(id: &str) -> Option<&'static ColorScheme> {
    color_schemes().iter().find(|scheme| scheme.id == id)
}

pub(crate) fn validate(resolver: &crate::AssetResolver) -> Result<(), crate::AssetError> {
    let bytes = resolver.read_asset(
        crate::DEFAULT_THEME_ID,
        "color_schemes",
        "color_schemes.toml",
    )?;
    let catalog = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|s| toml::from_str::<Catalog>(s).ok());
    if catalog.is_some_and(|catalog| catalog.scheme == color_schemes()) {
        return Ok(());
    }
    Err(crate::AssetError::InvalidAsset {
        asset: "color_schemes".into(),
        message: "built-in color schemes are incomplete or damaged".into(),
    })
}
