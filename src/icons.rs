// ============================================================================
// icons.rs — Anti-Aliased 24x24 Cairo Vector Icons for QuickShot Studio V2.0
// ============================================================================

use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;

use gtk::cairo::{Context, LineCap, LineJoin};
use gtk::prelude::*;
use gtk::DrawingArea;

use crate::theme::{Rgb, Theme};

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconName {
    Camera,
    FolderOpen,
    Palette,
    Arrow,
    Rect,
    Pen,
    Highlight,
    Text,
    Blur,
    Crop,
    Undo,
    Clear,
    Copy,
    Save,
}

fn rounded_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

pub fn draw_icon_24(cr: &Context, icon: IconName, fg: Rgb) {
    cr.set_source_rgb(
        fg.0 as f64 / 255.0,
        fg.1 as f64 / 255.0,
        fg.2 as f64 / 255.0,
    );
    cr.set_line_cap(LineCap::Round);
    cr.set_line_join(LineJoin::Round);
    cr.set_line_width(2.0);

    match icon {
        IconName::Camera => {
            rounded_rect(cr, 3.0, 7.0, 18.0, 12.5, 2.5);
            let _ = cr.stroke();
            cr.move_to(7.5, 7.0);
            cr.line_to(9.0, 4.5);
            cr.line_to(15.0, 4.5);
            cr.line_to(16.5, 7.0);
            let _ = cr.stroke();
            cr.arc(12.0, 13.2, 3.6, 0.0, 2.0 * PI);
            let _ = cr.stroke();
        }
        IconName::FolderOpen => {
            cr.move_to(3.0, 18.5);
            cr.line_to(3.0, 6.5);
            cr.line_to(9.2, 6.5);
            cr.line_to(11.4, 8.8);
            cr.line_to(20.0, 8.8);
            cr.line_to(20.0, 11.2);
            let _ = cr.stroke();
            cr.move_to(3.0, 18.5);
            cr.line_to(6.0, 11.5);
            cr.line_to(21.5, 11.5);
            cr.line_to(18.8, 18.5);
            cr.close_path();
            let _ = cr.stroke();
        }
        IconName::Palette => {
            cr.set_line_width(1.9);
            cr.new_sub_path();
            cr.arc(12.0, 12.0, 8.6, 0.35 * PI, 1.85 * PI);
            cr.curve_to(20.6, 10.2, 19.6, 13.8, 16.4, 14.0);
            cr.curve_to(14.8, 14.1, 14.4, 15.8, 15.6, 17.4);
            cr.curve_to(16.6, 18.8, 14.8, 20.6, 12.0, 20.6);
            let _ = cr.stroke();
            for &(px, py) in &[(8.2, 10.0), (11.2, 7.2), (15.4, 8.2), (7.6, 14.4)] {
                cr.arc(px, py, 1.45, 0.0, 2.0 * PI);
                let _ = cr.fill();
            }
        }
        IconName::Arrow => {
            cr.move_to(5.0, 19.0);
            cr.line_to(18.5, 5.5);
            let _ = cr.stroke();
            cr.move_to(10.5, 5.5);
            cr.line_to(18.5, 5.5);
            cr.line_to(18.5, 13.5);
            let _ = cr.stroke();
        }
        IconName::Rect => {
            rounded_rect(cr, 4.0, 5.5, 16.0, 13.0, 1.8);
            let _ = cr.stroke();
        }
        IconName::Pen => {
            cr.move_to(4.5, 19.5);
            cr.line_to(6.0, 14.5);
            cr.line_to(16.2, 4.3);
            cr.line_to(19.7, 7.8);
            cr.line_to(9.5, 18.0);
            cr.close_path();
            let _ = cr.stroke();
        }
        IconName::Highlight => {
            cr.set_line_width(4.2);
            cr.move_to(4.5, 15.0);
            cr.line_to(19.5, 15.0);
            let _ = cr.stroke();
            cr.set_line_width(1.8);
            cr.move_to(7.0, 12.0);
            cr.line_to(14.5, 4.5);
            cr.line_to(17.5, 7.5);
            cr.line_to(10.0, 15.0);
            let _ = cr.stroke();
        }
        IconName::Text => {
            cr.move_to(5.5, 6.0);
            cr.line_to(18.5, 6.0);
            cr.move_to(12.0, 6.0);
            cr.line_to(12.0, 19.0);
            cr.move_to(9.0, 19.0);
            cr.line_to(15.0, 19.0);
            let _ = cr.stroke();
        }
        IconName::Blur => {
            for r in 0..3 {
                for c in 0..3 {
                    if (r + c) % 2 == 0 {
                        rounded_rect(
                            cr,
                            4.5 + c as f64 * 5.2,
                            4.5 + r as f64 * 5.2,
                            4.4,
                            4.4,
                            0.8,
                        );
                        let _ = cr.fill();
                    }
                }
            }
        }
        IconName::Crop => {
            cr.move_to(7.0, 3.0);
            cr.line_to(7.0, 17.0);
            cr.line_to(21.0, 17.0);
            let _ = cr.stroke();
            cr.move_to(3.0, 7.0);
            cr.line_to(17.0, 7.0);
            cr.line_to(17.0, 21.0);
            let _ = cr.stroke();
        }
        IconName::Undo => {
            cr.move_to(7.5, 7.5);
            cr.line_to(4.0, 11.0);
            cr.line_to(7.5, 14.5);
            let _ = cr.stroke();
            cr.move_to(4.5, 11.0);
            cr.line_to(14.5, 11.0);
            cr.arc(14.5, 15.0, 4.0, -0.5 * PI, 0.5 * PI);
            cr.line_to(9.0, 19.0);
            let _ = cr.stroke();
        }
        IconName::Clear => {
            cr.move_to(4.5, 6.5);
            cr.line_to(19.5, 6.5);
            cr.move_to(9.5, 6.5);
            cr.line_to(9.5, 4.2);
            cr.line_to(14.5, 4.2);
            cr.line_to(14.5, 6.5);
            cr.move_to(6.8, 6.5);
            cr.line_to(7.8, 19.2);
            cr.line_to(16.2, 19.2);
            cr.line_to(17.2, 6.5);
            let _ = cr.stroke();
        }
        IconName::Copy => {
            rounded_rect(cr, 8.0, 8.0, 11.5, 12.0, 2.0);
            let _ = cr.stroke();
            cr.move_to(15.5, 8.0);
            cr.line_to(15.5, 5.5);
            cr.line_to(5.0, 5.5);
            cr.line_to(5.0, 16.0);
            cr.line_to(8.0, 16.0);
            let _ = cr.stroke();
        }
        IconName::Save => {
            rounded_rect(cr, 4.5, 4.5, 15.0, 15.0, 2.0);
            let _ = cr.stroke();
            cr.rectangle(8.0, 4.5, 8.0, 5.5);
            let _ = cr.stroke();
            cr.rectangle(7.5, 13.0, 9.0, 6.5);
            let _ = cr.stroke();
        }
    }
}

struct StaticIconState {
    theme: Theme,
    active: bool,
}

#[derive(Clone)]
pub struct StaticIcon {
    area: DrawingArea,
    state: Rc<RefCell<StaticIconState>>,
}

impl StaticIcon {
    pub fn new_header(icon: IconName, size_px: i32, theme: &Theme, active: bool) -> Self {
        let area = DrawingArea::builder()
            .content_width(size_px)
            .content_height(size_px)
            .build();
        let state = Rc::new(RefCell::new(StaticIconState {
            theme: theme.clone(),
            active,
        }));

        let st_draw = Rc::clone(&state);
        area.set_draw_func(move |_, cr, w, h| {
            let st = st_draw.borrow();
            let sz = w.min(h) as f64;
            let scale = sz / 24.0;
            let col = if st.active {
                st.theme.accent
            } else {
                st.theme.text_main
            };
            let _ = cr.save();
            cr.scale(scale, scale);
            draw_icon_24(cr, icon, col);
            let _ = cr.restore();
        });

        Self { area, state }
    }

    pub fn widget(&self) -> &DrawingArea {
        &self.area
    }

    pub fn set_active(&self, active: bool) {
        let mut st = self.state.borrow_mut();
        if st.active != active {
            st.active = active;
            drop(st);
            self.area.queue_draw();
        }
    }

    pub fn set_theme(&self, theme: &Theme) {
        self.state.borrow_mut().theme = theme.clone();
        self.area.queue_draw();
    }
}
