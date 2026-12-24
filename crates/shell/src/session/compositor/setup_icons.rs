use ratatui::{
    Frame,
    buffer::CellDiffOption,
    layout::Rect,
    style::{Color, Style},
    widgets::Clear,
};

use super::CachedLauncherIcon;

#[derive(Default)]
pub(super) struct SetupIcons {
    icons: [Option<SetupIcon>; 2],
    repaint: Vec<Rect>,
}

struct SetupIcon {
    id: &'static str,
    area: Rect,
    image: Option<CachedLauncherIcon>,
    shown: bool,
}

impl SetupIcons {
    pub(super) fn prepare(
        &mut self,
        layout: &ui::TemplateLayout,
        model: &ui::SetupViewModel,
        picker: &ui::EditorImagePicker,
        cleanup: &mut Vec<u8>,
    ) {
        let Some(assets) = model.icon_assets.as_ref() else {
            return;
        };
        let placements =
            ui::setup_icon_preview_areas_with_layout(layout.main, model, layout.wizard(model));
        for (slot, (id, area)) in self.icons.iter_mut().zip(placements) {
            if slot
                .as_ref()
                .is_some_and(|icon| icon.id == id && icon.area == area)
            {
                continue;
            }
            retire(slot, &mut self.repaint, cleanup);
            if !area.is_empty() {
                *slot = Some(SetupIcon {
                    id,
                    area,
                    image: assets
                        .app_icon_image_bytes(id)
                        .and_then(|bytes| CachedLauncherIcon::prepare(picker, bytes, area)),
                    shown: false,
                });
            }
        }
    }

    pub(super) fn render(
        &mut self,
        frame: &mut Frame<'_>,
        model: Option<(&ui::SetupViewModel, &ui::TemplateLayout)>,
        surface: Color,
        cleanup: &mut Vec<u8>,
    ) {
        let wanted = model.map(|(model, layout)| {
            ui::setup_icon_preview_areas_with_layout(layout.main, model, layout.wizard(model))
        });
        for (index, slot) in self.icons.iter_mut().enumerate() {
            let Some(icon) = slot else { continue };
            let area = icon.area;
            if wanted.is_some_and(|choices| choices[index] == (icon.id, area)) {
                if let Some(image) = &icon.image {
                    frame.render_widget(Clear, area);
                    frame.buffer_mut().set_style(area, Style::new().bg(surface));
                    icon.shown = image.render(frame, area);
                }
            } else if icon.shown {
                retire(slot, &mut self.repaint, cleanup);
            }
        }
        self.repaint(frame);
    }

    pub(super) fn clear(&mut self, cleanup: &mut Vec<u8>) {
        for slot in &mut self.icons {
            retire(slot, &mut self.repaint, cleanup);
        }
    }

    pub(super) fn repaint(&mut self, frame: &mut Frame<'_>) {
        let bounds = frame.area();
        let buffer = frame.buffer_mut();
        for area in self.repaint.drain(..) {
            for position in area.intersection(bounds).positions() {
                let cell = &mut buffer[position];
                if cell.diff_option == CellDiffOption::None {
                    cell.set_diff_option(CellDiffOption::AlwaysUpdate);
                }
            }
        }
    }
}

fn retire(slot: &mut Option<SetupIcon>, repaint: &mut Vec<Rect>, cleanup: &mut Vec<u8>) {
    if let Some(icon) = slot.take()
        && icon.shown
        && let Some(image) = icon.image
    {
        image.image.append_terminal_cleanup(cleanup);
        // Sixel and iTerm images clear when text repaints their old cells.
        repaint.push(icon.area);
    }
}
