use super::*;
use browser_runtime::Pointer;
use ui::MouseEventKind;

impl BrowserPageState {
    pub(super) fn mouse(
        &mut self,
        area: Rect,
        mouse: MouseInput,
        double_press: bool,
        clipboard: &dyn TextClipboard,
    ) -> Option<FileAction> {
        use Control::*;
        use MouseEventKind::{Click, DoubleClick, Down, Drag, Moved, Up};
        let v = &mut self.view;
        let point = (mouse.column(), mouse.row());
        let l = layout(area, v);
        let hit = l.hit(point);
        v.hover = hit;
        if v.web() && v.graphics() && (hit == Some(Canvas) || v.pressed == Some(Canvas)) {
            let Some(frame) = &v.frame else {
                return None;
            };
            let scale = |position: u16, start: u16, size: u16, pixels: u32| {
                let pos = position.saturating_sub(start).min(size.saturating_sub(1));
                ((2 * u32::from(pos) + 1) * pixels / (2 * u32::from(size.max(1))))
                    .min(pixels.saturating_sub(1))
            };
            let x = scale(point.0, l.body.x, l.body.width, frame.width);
            let y = scale(point.1, l.body.y, l.body.height, frame.height);
            let mut send = |action| {
                self.commands.push_back(Command::Pointer {
                    frame: frame.id,
                    x,
                    y,
                    action,
                })
            };
            match mouse.kind {
                Moved => send(Pointer::Move),
                Down(PointerButton::Left)
                | Click(PointerButton::Left)
                | DoubleClick(PointerButton::Left) => {
                    v.focus = Canvas;
                    if double_press || matches!(mouse.kind, DoubleClick(_)) {
                        send(Pointer::DoublePress);
                    } else {
                        send(Pointer::Press);
                    }
                    if matches!(mouse.kind, Down(_)) {
                        v.pressed = Some(Canvas);
                    } else {
                        send(Pointer::Release);
                    }
                }
                Drag(PointerButton::Left) if v.pressed == Some(Canvas) => send(Pointer::Drag),
                Up(PointerButton::Left) if v.pressed.take() == Some(Canvas) => {
                    send(Pointer::Release)
                }
                MouseEventKind::Scroll(direction) => {
                    let (dx, dy) = match direction {
                        ScrollDirection::Up => (0, -120),
                        ScrollDirection::Down => (0, 120),
                        ScrollDirection::Left => (-120, 0),
                        ScrollDirection::Right => (120, 0),
                    };
                    send(Pointer::Wheel { dx, dy });
                }
                _ => {}
            }
            return None;
        }
        if let MouseEventKind::Scroll(direction) = mouse.kind {
            v.pressed = None;
            if v.web() && !v.page_only && point.1 == area.y {
                let last = v
                    .tabs
                    .len()
                    .saturating_sub(ui::browser::tab_capacity(area.width));
                let delta = if matches!(direction, ScrollDirection::Left | ScrollDirection::Up) {
                    -1
                } else {
                    1
                };
                v.first_tab = v.first_tab.saturating_add_signed(delta).min(last);
                return None;
            }
            let step = if v.new_tab() { 1 } else { 3 };
            let delta = match direction {
                ScrollDirection::Up => -step,
                ScrollDirection::Down => step,
                _ => return None,
            };
            v.set_offset(v.offset().saturating_add_signed(delta), l.body.height);
            return None;
        }
        if matches!(mouse.kind, Moved) {
            return None;
        }
        let down = matches!(
            mouse.kind,
            Down(PointerButton::Left)
                | Click(PointerButton::Left)
                | DoubleClick(PointerButton::Left)
        );
        let up = matches!(
            mouse.kind,
            Up(PointerButton::Left) | Click(PointerButton::Left) | DoubleClick(PointerButton::Left)
        );
        let drag = matches!(mouse.kind, Drag(PointerButton::Left));
        if !down && !up && !drag {
            return None;
        }
        if down {
            v.pressed = hit;
            if let Some(Row(row)) = hit
                && v.web()
            {
                let x = l.body.x + v.text_offset(row, l.body.width);
                let origin = (row, point.0.saturating_sub(x));
                v.selection = Some((origin, origin));
            }
        }
        let pressed = v.pressed;
        if up {
            v.pressed = None;
        }
        if let Some(control @ (Address | Field | Url)) = pressed {
            self.text_input(area, control, InputEvent::Mouse(mouse));
            return None;
        }
        if pressed == Some(Control::Scroll) {
            let y = point.1.saturating_sub(l.body.y);
            let range = v
                .content_len()
                .saturating_sub(v.visible_rows(l.body.height));
            let target =
                range * usize::from(y) / usize::from(l.body.height.saturating_sub(1).max(1));
            v.set_offset(target, l.body.height);
            return None;
        }
        if matches!(pressed, Some(Row(_)))
            && v.web()
            && let Some((a, b)) = v.selection
        {
            if drag || a != b {
                let row = (v.scroll + usize::from(point.1.saturating_sub(l.body.y)))
                    .min(v.lines.len().saturating_sub(1));
                let x = l.body.x + v.text_offset(row, l.body.width);
                v.selection = Some((a, (row, point.0.saturating_sub(x))));
                v.focus = Canvas;
                v.editing = None;
                return None;
            } else if up {
                v.selection = None;
            }
        }
        if !up || pressed != hit {
            return None;
        }
        let c = hit?;
        if let Row(row) = c
            && !v.web()
        {
            v.focus = c;
            v.selected = row;
            if !matches!(mouse.kind, DoubleClick(_)) {
                return None;
            }
        }
        self.activate(area, c, clipboard)
    }
}
