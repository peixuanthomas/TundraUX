use ratatui::layout::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthViewport {
    pub area: Rect,
    pub content: Rect,
    pub scrollbar: Option<Rect>,
    pub offset: u16,
}

impl AuthViewport {
    pub fn project(self, rect: Rect) -> Option<Rect> {
        (!rect.is_empty()
            && rect.y >= self.offset
            && rect.bottom() <= self.offset + self.area.height
            && rect.right() <= self.content.width)
            .then(|| {
                Rect::new(
                    self.area.x + rect.x,
                    self.area.y + rect.y - self.offset,
                    rect.width,
                    rect.height,
                )
            })
    }

    pub fn content_point(self, point: (u16, u16)) -> Option<(u16, u16)> {
        (point.0 >= self.area.x
            && point.0 < self.area.x.saturating_add(self.content.width)
            && point.1 >= self.area.y
            && point.1 < self.area.bottom())
        .then(|| (point.0 - self.area.x, point.1 - self.area.y + self.offset))
    }
}

pub fn auth_viewport(area: Rect, minimum_height: u16, offset: u16) -> AuthViewport {
    let height = area.height.max(minimum_height);
    let scrolling = height > area.height && area.width > 1 && area.height > 0;
    AuthViewport {
        area,
        content: Rect::new(
            0,
            0,
            area.width.saturating_sub(u16::from(scrolling)),
            height,
        ),
        scrollbar: scrolling.then(|| Rect::new(area.right() - 1, area.y, 1, area.height)),
        offset: if scrolling {
            offset.min(height - area.height)
        } else {
            0
        },
    }
}
