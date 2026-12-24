use std::borrow::Cow;
use std::cmp::{max, min};
use std::collections::BTreeMap;
use std::sync::Arc;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use crate::TundraTheme;

pub use document_engine::EditorMode;
pub use document_engine::rich_document::{NodeId, RichPosition, RichRange};

mod cursor;
mod document;
mod layout;
mod model;
mod pdf;
mod picture;
mod preview_zoom;
mod render;
mod search;
mod source;
mod video;
mod vim_install;
pub use video::{EditorVideoAction, EditorVideoLayout, EditorVideoViewModel, editor_video_canvas};
pub use vim_install::editor_vim_install_layout;

pub use cursor::*;
pub use layout::*;
pub use model::*;
pub use pdf::{
    EditorPdfAction, EditorPdfLayout, EditorPdfPageImage, EditorPdfViewModel, editor_pdf_canvas,
};
pub use preview_zoom::{EditorPreviewWindow, EditorPreviewZoom};
pub use render::*;
pub use search::EditorSearchAction;
pub use source::*;

#[cfg(test)]
#[path = "../../../tests/unit/screens/editor/tests.rs"]
mod tests;
