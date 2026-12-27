// ============================================================================
// region_overlay.rs — Spectacle-Style Fullscreen Interactive Region Selector
// Features: Frozen desktop, 8 resize handles, drag-move, rule-of-thirds,
//           W×H badge, Arrows (10px) / Shift+Arrows (1px) / Alt+Arrows (resize),
//           Enter or Double-Click to confirm, Esc to cancel.
// ============================================================================

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::cairo::{Context, FillRule, ImageSurface};
use gtk::gdk;
use gtk::glib;
use gtk::pango;
use gtk::{DrawingArea, EventControllerKey, GestureClick, GestureDrag, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragMode {
    None,
    DrawNew,
    Move,
    Resize {
        left: bool,
        right: bool,
        top: bool,
        bottom: bool,
    },
}

struct OverlayState {
    surface: ImageSurface,
    img_w: f64,
    img_h: f64,
    sel: Option<(f64, f64, f64, f64)>, // normalized (x1, y1, x2, y2) in image px
    drag_mode: DragMode,
    start_img: (f64, f64),
    start_sel: (f64, f64, f64, f64),
}

impl OverlayState {
    fn normalize(a: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
        (a.0.min(a.2), a.1.min(a.3), a.0.max(a.2), a.1.max(a.3))
    }

    fn widget_transform(&self, ww: f64, wh: f64) -> (f64, f64, f64) {
        if self.img_w <= 0.0 || self.img_h <= 0.0 || ww <= 0.0 || wh <= 0.0 {
            return (0.0, 0.0, 1.0);
        }
        let scale = (ww / self.img_w).min(wh / self.img_h);
        let ox = (ww - self.img_w * scale) * 0.5;
        let oy = (wh - self.img_h * scale) * 0.5;
        (ox, oy, scale)
    }

    fn widget_to_img(&self, wx: f64, wy: f64, ww: f64, wh: f64) -> (f64, f64) {
        let (ox, oy, scale) = self.widget_transform(ww, wh);
        (
            ((wx - ox) / scale).clamp(0.0, self.img_w),
            ((wy - oy) / scale).clamp(0.0, self.img_h),
        )
    }

    fn hit_test(&self, ix: f64, iy: f64, scale: f64) -> DragMode {
        let Some((x1, y1, x2, y2)) = self.sel else {
            return DragMode::DrawNew;
        };
        let tol = (12.0 / scale.max(0.25)).max(8.0);
        let near_l = (ix - x1).abs() <= tol;
        let near_r = (ix - x2).abs() <= tol;
        let near_t = (iy - y1).abs() <= tol;
        let near_b = (iy - y2).abs() <= tol;
        let in_x = ix >= x1 - tol && ix <= x2 + tol;
        let in_y = iy >= y1 - tol && iy <= y2 + tol;

        if in_x && in_y && (near_l || near_r || near_t || near_b) {
            return DragMode::Resize {
                left: near_l,
                right: near_r && !near_l,
                top: near_t,
                bottom: near_b && !near_t,
            };
        }
        if ix > x1 && ix < x2 && iy > y1 && iy < y2 {
            DragMode::Move
        } else {
            DragMode::DrawNew
        }
    }

    fn valid_selection(&self) -> Option<(f64, f64, f64, f64)> {
        let (x1, y1, x2, y2) = self.sel?;
        if (x2 - x1) >= 8.0 && (y2 - y1) >= 8.0 {
            Some((x1, y1, x2, y2))
        } else {
            None
        }
    }
}

fn draw_pill(cr: &Context, widget: &DrawingArea, text: &str, cx: f64, top_y: f64, bg_alpha: f64) {
    let layout = widget.create_pango_layout(Some(text));
    let mut font = pango::FontDescription::new();
    font.set_family("Sans");
    font.set_weight(pango::Weight::Bold);
    font.set_absolute_size(12.0 * pango::SCALE as f64);
    layout.set_font_description(Some(&font));

    let (tw, th) = layout.pixel_size();
    let pad_x = 12.0;
    let pad_y = 6.0;
    let pw = tw as f64 + pad_x * 2.0;
    let ph = th as f64 + pad_y * 2.0;
    let px = (cx - pw * 0.5).max(8.0);
    let r = ph * 0.5;

    cr.new_sub_path();
    cr.arc(px + pw - r, top_y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(px + pw - r, top_y + ph - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(px + r, top_y + ph - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    cr.arc(px + r, top_y + r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
    cr.close_path();
    cr.set_source_rgba(0.07, 0.09, 0.14, bg_alpha);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(0.22, 0.74, 0.97, 0.72);
    cr.set_line_width(1.2);
    let _ = cr.stroke();

    cr.set_source_rgba(0.97, 0.98, 1.0, 1.0);
    cr.move_to(px + pad_x, top_y + pad_y);
    pangocairo::functions::show_layout(cr, &layout);
}

pub fn open_region_selector<F>(parent: &adw::ApplicationWindow, full_image_path: PathBuf, on_done: F)
where
    F: Fn(Option<(f64, f64, f64, f64)>) + 'static,
{
    let done_cb = Rc::new(on_done);
    let finished = Rc::new(Cell::new(false));
    let finish = {
        let done_cb = Rc::clone(&done_cb);
        let finished = Rc::clone(&finished);
        move |win: &Window, res: Option<(f64, f64, f64, f64)>| {
            if !finished.replace(true) {
                win.close();
                done_cb(res);
            }
        }
    };

    let Ok(texture) = gdk::Texture::from_filename(&full_image_path) else {
        done_cb(None);
        return;
    };
    let iw = texture.width();
    let ih = texture.height();
    let Ok(mut surface) = ImageSurface::create(gtk::cairo::Format::ARgb32, iw, ih) else {
        done_cb(None);
        return;
    };
    let stride = surface.stride() as usize;
    if let Ok(mut data) = surface.data() {
        texture.download(&mut data, stride);
    }
    surface.mark_dirty();

    let state = Rc::new(RefCell::new(OverlayState {
        surface,
        img_w: iw as f64,
        img_h: ih as f64,
        sel: None,
        drag_mode: DragMode::None,
        start_img: (0.0, 0.0),
        start_sel: (0.0, 0.0, 0.0, 0.0),
    }));

    let overlay_win = Window::builder()
        .transient_for(parent)
        .decorated(false)
        .modal(true)
        .title("Select Region — QuickShot Studio")
        .build();
    overlay_win.fullscreen();

    let area = DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_focusable(true);
    area.set_cursor_from_name(Some("crosshair"));

    {
        let st = Rc::clone(&state);
        area.set_draw_func(move |widget, cr, w, h| {
            let s = st.borrow();
            let ww = w as f64;
            let wh = h as f64;
            let (ox, oy, scale) = s.widget_transform(ww, wh);

            cr.set_source_rgb(0.0, 0.0, 0.0);
            let _ = cr.paint();

            let _ = cr.save();
            cr.translate(ox, oy);
            cr.scale(scale, scale);
            let _ = cr.set_source_surface(&s.surface, 0.0, 0.0);
            let _ = cr.paint();
            let _ = cr.restore();

            // Dim outside selection
            let _ = cr.save();
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.48);
            if let Some((x1, y1, x2, y2)) = s.sel {
                let sx = ox + x1 * scale;
                let sy = oy + y1 * scale;
                let sw = (x2 - x1) * scale;
                let sh = (y2 - y1) * scale;
                cr.set_fill_rule(FillRule::EvenOdd);
                cr.rectangle(0.0, 0.0, ww, wh);
                cr.rectangle(sx, sy, sw, sh);
                let _ = cr.fill();

                // Rule-of-thirds guides
                if sw > 60.0 && sh > 60.0 {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.25);
                    cr.set_line_width(1.0);
                    cr.set_dash(&[4.0, 4.0], 0.0);
                    for f in [1.0 / 3.0, 2.0 / 3.0] {
                        cr.move_to(sx + sw * f, sy);
                        cr.line_to(sx + sw * f, sy + sh);
                        cr.move_to(sx, sy + sh * f);
                        cr.line_to(sx + sw, sy + sh * f);
                    }
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                }

                // Crisp selection outline
                cr.set_source_rgba(0.22, 0.74, 0.97, 0.95);
                cr.set_line_width(2.0);
                cr.rectangle(sx, sy, sw, sh);
                let _ = cr.stroke();

                // 8 resize handles (corners + edge midpoints)
                let pts = [
                    (sx, sy),
                    (sx + sw * 0.5, sy),
                    (sx + sw, sy),
                    (sx + sw, sy + sh * 0.5),
                    (sx + sw, sy + sh),
                    (sx + sw * 0.5, sy + sh),
                    (sx, sy + sh),
                    (sx, sy + sh * 0.5),
                ];
                for (hx, hy) in pts {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                    cr.rectangle(hx - 4.5, hy - 4.5, 9.0, 9.0);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgba(0.08, 0.35, 0.78, 1.0);
                    cr.set_line_width(1.4);
                    let _ = cr.stroke();
                }

                let badge = format!("{} × {} px", (x2 - x1).round() as i32, (y2 - y1).round() as i32);
                let by = if sy > 42.0 { sy - 34.0 } else { (sy + sh + 10.0).min(wh - 34.0) };
                draw_pill(cr, widget, &badge, sx + sw * 0.5, by, 0.88);
            } else {
                cr.rectangle(0.0, 0.0, ww, wh);
                let _ = cr.fill();
            }
            let _ = cr.restore();

            // Sleek instruction pill
            draw_pill(
                cr,
                widget,
                "Drag to select • Arrows: Move • Shift+Arrows: 1px • Alt+Arrows: Resize • Enter / Double-Click: Capture • Esc: Cancel",
                ww * 0.5,
                16.0,
                0.82,
            );
        });
    }

    // Drag to draw, move, or resize
    {
        let drag = GestureDrag::new();
        {
            let st = Rc::clone(&state);
            let area_c = area.clone();
            drag.connect_drag_begin(move |_, x, y| {
                let mut s = st.borrow_mut();
                let ww = area_c.width() as f64;
                let wh = area_c.height() as f64;
                let (_, _, scale) = s.widget_transform(ww, wh);
                let (ix, iy) = s.widget_to_img(x, y, ww, wh);
                let mode = s.hit_test(ix, iy, scale);
                s.drag_mode = mode;
                s.start_img = (ix, iy);
                if mode == DragMode::DrawNew {
                    s.sel = Some((ix, iy, ix, iy));
                    s.start_sel = (ix, iy, ix, iy);
                } else if let Some(cur) = s.sel {
                    s.start_sel = cur;
                }
                area_c.queue_draw();
            });
        }
        {
            let st = Rc::clone(&state);
            let area_c = area.clone();
            drag.connect_drag_update(move |_, ox, oy| {
                let mut s = st.borrow_mut();
                let ww = area_c.width() as f64;
                let wh = area_c.height() as f64;
                let (_, _, scale) = s.widget_transform(ww, wh);
                let dx = ox / scale.max(1e-3);
                let dy = oy / scale.max(1e-3);
                let (sx1, sy1, sx2, sy2) = s.start_sel;
                let max_w = s.img_w;
                let max_h = s.img_h;

                match s.drag_mode {
                    DragMode::DrawNew => {
                        let nx = (s.start_img.0 + dx).clamp(0.0, max_w);
                        let ny = (s.start_img.1 + dy).clamp(0.0, max_h);
                        s.sel = Some(OverlayState::normalize((s.start_img.0, s.start_img.1, nx, ny)));
                    }
                    DragMode::Move => {
                        let rw = sx2 - sx1;
                        let rh = sy2 - sy1;
                        let nx1 = (sx1 + dx).clamp(0.0, (max_w - rw).max(0.0));
                        let ny1 = (sy1 + dy).clamp(0.0, (max_h - rh).max(0.0));
                        s.sel = Some((nx1, ny1, nx1 + rw, ny1 + rh));
                    }
                    DragMode::Resize {
                        left,
                        right,
                        top,
                        bottom,
                    } => {
                        let mut x1 = sx1;
                        let mut y1 = sy1;
                        let mut x2 = sx2;
                        let mut y2 = sy2;
                        if left {
                            x1 = (sx1 + dx).clamp(0.0, x2 - 8.0);
                        }
                        if right {
                            x2 = (sx2 + dx).clamp(x1 + 8.0, max_w);
                        }
                        if top {
                            y1 = (sy1 + dy).clamp(0.0, y2 - 8.0);
                        }
                        if bottom {
                            y2 = (sy2 + dy).clamp(y1 + 8.0, max_h);
                        }
                        s.sel = Some((x1, y1, x2, y2));
                    }
                    DragMode::None => {}
                }
                area_c.queue_draw();
            });
        }
        {
            let st = Rc::clone(&state);
            drag.connect_drag_end(move |_, _, _| {
                st.borrow_mut().drag_mode = DragMode::None;
            });
        }
        area.add_controller(drag);
    }

    // Double-click confirms valid selection
    {
        let click = GestureClick::new();
        click.set_button(1);
        let st = Rc::clone(&state);
        let win_c = overlay_win.clone();
        let fin = finish.clone();
        click.connect_pressed(move |_, n_press, _, _| {
            if n_press == 2 {
                if let Some(rect) = st.borrow().valid_selection() {
                    fin(&win_c, Some(rect));
                }
            }
        });
        area.add_controller(click);
    }

    // Keyboard: Enter confirms, Esc cancels, Arrows move / Alt+Arrows resize / Shift=1px
    {
        let kc = EventControllerKey::new();
        let st = Rc::clone(&state);
        let win_c = overlay_win.clone();
        let area_c = area.clone();
        let fin = finish.clone();
        kc.connect_key_pressed(move |_, key, _, mods| {
            if key == gdk::Key::Escape {
                fin(&win_c, None);
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::Return || key == gdk::Key::KP_Enter {
                let rect = st.borrow().valid_selection();
                if rect.is_some() {
                    fin(&win_c, rect);
                }
                return glib::Propagation::Stop;
            }

            let step = if mods.contains(gdk::ModifierType::SHIFT_MASK) {
                1.0
            } else {
                10.0
            };
            let is_alt = mods.contains(gdk::ModifierType::ALT_MASK);
            let (dx, dy) = match key {
                gdk::Key::Left => (-step, 0.0),
                gdk::Key::Right => (step, 0.0),
                gdk::Key::Up => (0.0, -step),
                gdk::Key::Down => (0.0, step),
                _ => return glib::Propagation::Proceed,
            };

            let mut s = st.borrow_mut();
            let max_w = s.img_w;
            let max_h = s.img_h;
            if let Some((x1, y1, x2, y2)) = s.sel {
                if is_alt {
                    let nx2 = (x2 + dx).clamp(x1 + 10.0, max_w);
                    let ny2 = (y2 + dy).clamp(y1 + 10.0, max_h);
                    s.sel = Some((x1, y1, nx2, ny2));
                } else {
                    let rw = x2 - x1;
                    let rh = y2 - y1;
                    let nx1 = (x1 + dx).clamp(0.0, (max_w - rw).max(0.0));
                    let ny1 = (y1 + dy).clamp(0.0, (max_h - rh).max(0.0));
                    s.sel = Some((nx1, ny1, nx1 + rw, ny1 + rh));
                }
                drop(s);
                area_c.queue_draw();
            }
            glib::Propagation::Stop
        });
        overlay_win.add_controller(kc);
    }

    {
        let done_cb = Rc::clone(&done_cb);
        let finished = Rc::clone(&finished);
        overlay_win.connect_close_request(move |_| {
            if !finished.replace(true) {
                done_cb(None);
            }
            glib::Propagation::Proceed
        });
    }

    overlay_win.set_child(Some(&area));
    overlay_win.present();
    area.grab_focus();
}
