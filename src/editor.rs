// ============================================================================
// editor.rs — Cairo + PangoCairo Annotation & Multi-Format Export Engine
// Tools: Arrow, Rect, Freehand, Highlight, Text (RTL Hebrew!), Blur, Crop
// ============================================================================

use std::path::Path;

use anyhow::{Context, Result};
use gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::cairo::{Context as CairoCtx, FillRule, Format, ImageSurface, LineCap, LineJoin};
use gtk::gdk;
use gtk::glib;
use gtk::pango;
use gtk::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Arrow,
    Rect,
    Freehand,
    Highlight,
    Text,
    Blur,
    Crop,
}

#[derive(Debug, Clone)]
pub struct Annotation {
    pub tool: Tool,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub points: Vec<(f64, f64)>,
    pub text: String,
    pub color: (f64, f64, f64),
    pub stroke_scale: f64,
}

impl Annotation {
    pub fn new_shape(
        tool: Tool,
        x: f64,
        y: f64,
        color: (f64, f64, f64),
        stroke_scale: f64,
    ) -> Self {
        Self {
            tool,
            x1: x,
            y1: y,
            x2: x,
            y2: y,
            points: if matches!(tool, Tool::Freehand | Tool::Highlight) {
                vec![(x, y)]
            } else {
                Vec::new()
            },
            text: String::new(),
            color,
            stroke_scale,
        }
    }

    pub fn new_text(
        x: f64,
        y: f64,
        text: String,
        color: (f64, f64, f64),
        stroke_scale: f64,
    ) -> Self {
        Self {
            tool: Tool::Text,
            x1: x,
            y1: y,
            x2: x,
            y2: y,
            points: Vec::new(),
            text,
            color,
            stroke_scale,
        }
    }
}

struct Snapshot {
    base_surface: ImageSurface,
    base_pixels: Vec<u8>,
    width: i32,
    height: i32,
    stride: usize,
    annotations: Vec<Annotation>,
}

pub struct EditorState {
    base_surface: ImageSurface,
    base_pixels: Vec<u8>,
    width: i32,
    height: i32,
    stride: usize,
    pub current_tool: Tool,
    pub active_color: (f64, f64, f64),
    pub stroke_scale: f64,
    pub annotations: Vec<Annotation>,
    history: Vec<Snapshot>,
    pub draft: Option<Annotation>,
}

impl EditorState {
    pub fn from_file(path: &Path) -> Result<Self> {
        let texture = gdk::Texture::from_filename(path)
            .with_context(|| format!("Failed to load image: {}", path.display()))?;
        let width = texture.width();
        let height = texture.height();

        let mut surface = ImageSurface::create(Format::ARgb32, width, height)
            .context("Failed to create Cairo surface")?;
        let stride = surface.stride() as usize;
        let base_pixels = {
            let mut data = surface.data().context("Failed to lock Cairo surface")?;
            texture.download(&mut data, stride);
            data.to_vec()
        };
        surface.mark_dirty();

        Ok(Self {
            base_surface: surface,
            base_pixels,
            width,
            height,
            stride,
            current_tool: Tool::Arrow,
            active_color: (0.94, 0.24, 0.24), // Studio Red
            stroke_scale: 1.0,
            annotations: Vec::new(),
            history: Vec::new(),
            draft: None,
        })
    }

    #[cfg(test)]
    pub fn from_blank(width: i32, height: i32) -> Self {
        let surface = ImageSurface::create(Format::ARgb32, width, height).unwrap();
        let stride = surface.stride() as usize;
        let base_pixels = vec![0u8; stride * height as usize];
        Self {
            base_surface: surface,
            base_pixels,
            width,
            height,
            stride,
            current_tool: Tool::Arrow,
            active_color: (0.94, 0.24, 0.24),
            stroke_scale: 1.0,
            annotations: Vec::new(),
            history: Vec::new(),
            draft: None,
        }
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn can_undo(&self) -> bool {
        !self.annotations.is_empty() || !self.history.is_empty()
    }

    pub fn can_clear(&self) -> bool {
        !self.annotations.is_empty()
    }

    fn push_snapshot(&mut self) -> Result<()> {
        let copy = ImageSurface::create(Format::ARgb32, self.width, self.height)
            .context("Failed to snapshot surface")?;
        {
            let cr = CairoCtx::new(&copy).context("Failed to create snapshot context")?;
            let _ = cr.set_source_surface(&self.base_surface, 0.0, 0.0);
            let _ = cr.paint();
        }
        copy.flush();
        self.history.push(Snapshot {
            base_surface: copy,
            base_pixels: self.base_pixels.clone(),
            width: self.width,
            height: self.height,
            stride: self.stride,
            annotations: self.annotations.clone(),
        });
        Ok(())
    }

    pub fn clear_annotations(&mut self) {
        if self.annotations.is_empty() {
            return;
        }
        let _ = self.push_snapshot();
        self.annotations.clear();
    }

    pub fn undo(&mut self) -> bool {
        if self.annotations.pop().is_some() {
            return true;
        }
        if let Some(snap) = self.history.pop() {
            self.base_surface = snap.base_surface;
            self.base_pixels = snap.base_pixels;
            self.width = snap.width;
            self.height = snap.height;
            self.stride = snap.stride;
            self.annotations = snap.annotations;
            return true;
        }
        false
    }

    pub fn image_transform(&self, widget_w: f64, widget_h: f64) -> (f64, f64, f64) {
        let iw = self.width as f64;
        let ih = self.height as f64;
        if iw <= 0.0 || ih <= 0.0 || widget_w <= 0.0 || widget_h <= 0.0 {
            return (0.0, 0.0, 1.0);
        }
        let pad = 16.0;
        let avail_w = (widget_w - pad * 2.0).max(10.0);
        let avail_h = (widget_h - pad * 2.0).max(10.0);
        let scale = (avail_w / iw).min(avail_h / ih).min(1.5);
        let ox = (widget_w - iw * scale) * 0.5;
        let oy = (widget_h - ih * scale) * 0.5;
        (ox, oy, scale)
    }

    pub fn widget_to_image(&self, wx: f64, wy: f64, widget_w: f64, widget_h: f64) -> (f64, f64) {
        let (ox, oy, scale) = self.image_transform(widget_w, widget_h);
        let ix = ((wx - ox) / scale).clamp(0.0, self.width as f64);
        let iy = ((wy - oy) / scale).clamp(0.0, self.height as f64);
        (ix, iy)
    }

    pub fn apply_crop(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) -> Result<bool> {
        let cx = (x1.min(x2).floor() as i32).clamp(0, self.width);
        let cy = (y1.min(y2).floor() as i32).clamp(0, self.height);
        let cx2 = (x1.max(x2).ceil() as i32).clamp(0, self.width);
        let cy2 = (y1.max(y2).ceil() as i32).clamp(0, self.height);
        let cw = cx2 - cx;
        let ch = cy2 - cy;
        if cw < 8 || ch < 8 {
            return Ok(false);
        }

        let mut new_surface =
            ImageSurface::create(Format::ARgb32, cw, ch).context("Failed to create cropped surface")?;
        {
            let cr = CairoCtx::new(&new_surface).context("Failed to create crop Cairo context")?;
            cr.translate(-(cx as f64), -(cy as f64));
            self.render_image_space(&cr);
        }
        new_surface.flush();

        let stride = new_surface.stride() as usize;
        let base_pixels = new_surface
            .data()
            .context("Failed to lock cropped surface")?
            .to_vec();

        let prev_surface = std::mem::replace(&mut self.base_surface, new_surface);
        let prev_pixels = std::mem::replace(&mut self.base_pixels, base_pixels);
        let prev_annotations = std::mem::take(&mut self.annotations);
        self.history.push(Snapshot {
            base_surface: prev_surface,
            base_pixels: prev_pixels,
            width: self.width,
            height: self.height,
            stride: self.stride,
            annotations: prev_annotations,
        });

        self.width = cw;
        self.height = ch;
        self.stride = stride;
        Ok(true)
    }

    pub fn draw_on_widget(&self, cr: &CairoCtx, widget_w: f64, widget_h: f64) {
        let (ox, oy, scale) = self.image_transform(widget_w, widget_h);
        let disp_w = self.width as f64 * scale;
        let disp_h = self.height as f64 * scale;

        // Subtle studio drop shadow behind screenshot
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.22);
        cr.rectangle(ox + 3.0, oy + 5.0, disp_w, disp_h);
        let _ = cr.fill();

        let _ = cr.save();
        cr.translate(ox, oy);
        cr.scale(scale, scale);
        self.render_image_space(cr);
        let _ = cr.restore();

        // Crisp 1px preview frame
        cr.set_source_rgba(0.5, 0.55, 0.65, 0.45);
        cr.set_line_width(1.0);
        cr.rectangle(ox - 0.5, oy - 0.5, disp_w + 1.0, disp_h + 1.0);
        let _ = cr.stroke();
    }

    fn render_full_surface(&self) -> Result<ImageSurface> {
        let out = ImageSurface::create(Format::ARgb32, self.width, self.height)
            .context("Failed to create export surface")?;
        {
            let cr = CairoCtx::new(&out).context("Failed to create export context")?;
            self.render_image_space(&cr);
        }
        out.flush();
        Ok(out)
    }

    pub fn export_texture(&self) -> Result<gdk::Texture> {
        let mut out = self.render_full_surface()?;
        let stride = out.stride() as usize;
        let data = out.data().context("Failed to borrow export surface")?;
        let bytes = glib::Bytes::from(&*data);
        let tex = gdk::MemoryTexture::new(
            self.width,
            self.height,
            gdk::MemoryFormat::B8g8r8a8Premultiplied,
            &bytes,
            stride,
        );
        Ok(tex.upcast())
    }

    pub fn export_to_file(&self, path: &Path) -> Result<()> {
        let fmt = detect_save_format(path);
        if fmt == "png" {
            let tex = self.export_texture()?;
            tex.save_to_png(path)
                .with_context(|| format!("Failed to save PNG to {}", path.display()))?;
            return Ok(());
        }

        let mut out = self.render_full_surface()?;
        let stride = out.stride() as usize;
        let src = out.data().context("Failed to borrow export surface")?;
        let w = self.width as usize;
        let h = self.height as usize;

        if fmt == "jpeg" {
            let mut rgb = Vec::with_capacity(w * h * 3);
            for y in 0..h {
                let row = y * stride;
                for x in 0..w {
                    let i = row + x * 4;
                    let b = src[i] as u32;
                    let g = src[i + 1] as u32;
                    let r = src[i + 2] as u32;
                    let a = src[i + 3] as u32;
                    let (ur, ug, ub) = unpremultiply_rgb(r, g, b, a);
                    rgb.push(ur);
                    rgb.push(ug);
                    rgb.push(ub);
                }
            }
            let bytes = glib::Bytes::from_owned(rgb);
            let pixbuf = Pixbuf::from_bytes(&bytes, Colorspace::Rgb, false, 8, self.width, self.height, (w * 3) as i32);
            pixbuf
                .savev(path, "jpeg", &[("quality", "92")])
                .with_context(|| format!("Failed to save JPEG to {}", path.display()))?;
        } else {
            let mut rgba = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                let row = y * stride;
                for x in 0..w {
                    let i = row + x * 4;
                    let b = src[i] as u32;
                    let g = src[i + 1] as u32;
                    let r = src[i + 2] as u32;
                    let a = src[i + 3] as u32;
                    let (ur, ug, ub) = unpremultiply_rgb(r, g, b, a);
                    rgba.push(ur);
                    rgba.push(ug);
                    rgba.push(ub);
                    rgba.push(a as u8);
                }
            }
            let bytes = glib::Bytes::from_owned(rgba);
            let pixbuf = Pixbuf::from_bytes(&bytes, Colorspace::Rgb, true, 8, self.width, self.height, (w * 4) as i32);
            pixbuf
                .savev(path, fmt, &[])
                .with_context(|| format!("Failed to save {fmt} to {}", path.display()))?;
        }
        Ok(())
    }

    fn render_image_space(&self, cr: &CairoCtx) {
        let _ = cr.set_source_surface(&self.base_surface, 0.0, 0.0);
        let _ = cr.paint();
        for ann in &self.annotations {
            self.draw_annotation(cr, ann);
        }
        if let Some(ref draft) = self.draft {
            self.draw_annotation(cr, draft);
        }
    }

    fn draw_annotation(&self, cr: &CairoCtx, ann: &Annotation) {
        let base_stroke = ((self.width.max(self.height) as f64) * 0.003).clamp(3.0, 8.0);
        let stroke = base_stroke * ann.stroke_scale;
        let (cr_r, cr_g, cr_b) = ann.color;

        match ann.tool {
            Tool::Rect => {
                let x = ann.x1.min(ann.x2);
                let y = ann.y1.min(ann.y2);
                let w = (ann.x2 - ann.x1).abs();
                let h = (ann.y2 - ann.y1).abs();
                cr.set_source_rgb(cr_r, cr_g, cr_b);
                cr.set_line_width(stroke);
                cr.set_line_join(LineJoin::Round);
                cr.rectangle(x, y, w, h);
                let _ = cr.stroke();
            }
            Tool::Arrow => {
                let dx = ann.x2 - ann.x1;
                let dy = ann.y2 - ann.y1;
                if dx.hypot(dy) < 2.0 {
                    return;
                }
                let angle = dy.atan2(dx);
                let head_len = stroke * 4.4;
                let head_angle = 0.45_f64;

                cr.set_source_rgb(cr_r, cr_g, cr_b);
                cr.set_line_width(stroke);
                cr.set_line_cap(LineCap::Round);
                let shaft_x = ann.x2 - (head_len * 0.7) * angle.cos();
                let shaft_y = ann.y2 - (head_len * 0.7) * angle.sin();
                cr.move_to(ann.x1, ann.y1);
                cr.line_to(shaft_x, shaft_y);
                let _ = cr.stroke();

                cr.move_to(ann.x2, ann.y2);
                cr.line_to(
                    ann.x2 - head_len * (angle - head_angle).cos(),
                    ann.y2 - head_len * (angle - head_angle).sin(),
                );
                cr.line_to(
                    ann.x2 - head_len * (angle + head_angle).cos(),
                    ann.y2 - head_len * (angle + head_angle).sin(),
                );
                cr.close_path();
                let _ = cr.fill();
            }
            Tool::Freehand | Tool::Highlight => {
                if ann.points.len() < 2 {
                    return;
                }
                let is_hi = ann.tool == Tool::Highlight;
                cr.set_line_cap(LineCap::Round);
                cr.set_line_join(LineJoin::Round);
                if is_hi {
                    cr.set_source_rgba(cr_r, cr_g, cr_b, 0.36);
                    cr.set_line_width(stroke * 3.8);
                } else {
                    cr.set_source_rgb(cr_r, cr_g, cr_b);
                    cr.set_line_width(stroke);
                }
                cr.move_to(ann.points[0].0, ann.points[0].1);
                for &(px, py) in &ann.points[1..] {
                    cr.line_to(px, py);
                }
                let _ = cr.stroke();
            }
            Tool::Text => {
                if ann.text.trim().is_empty() {
                    return;
                }
                let font_px = (base_stroke * 5.2 * ann.stroke_scale).clamp(16.0, 72.0);
                let layout = pangocairo::functions::create_layout(cr);
                let mut font = pango::FontDescription::new();
                font.set_family("Sans");
                font.set_weight(pango::Weight::Bold);
                font.set_absolute_size(font_px * pango::SCALE as f64);
                layout.set_font_description(Some(&font));
                layout.set_text(&ann.text);

                let (tw, th) = layout.pixel_size();
                let pad_x = font_px * 0.42;
                let pad_y = font_px * 0.24;
                let bx = ann.x1;
                let by = ann.y1;
                let bw = tw as f64 + pad_x * 2.0;
                let bh = th as f64 + pad_y * 2.0;
                let lum = 0.299 * cr_r + 0.587 * cr_g + 0.114 * cr_b;
                let bg = if lum > 0.6 { (0.08, 0.10, 0.15) } else { (1.0, 1.0, 1.0) };

                let r = (bh * 0.22).min(10.0);
                cr.new_sub_path();
                cr.arc(bx + bw - r, by + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
                cr.arc(bx + bw - r, by + bh - r, r, 0.0, std::f64::consts::FRAC_PI_2);
                cr.arc(bx + r, by + bh - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
                cr.arc(bx + r, by + r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
                cr.close_path();
                cr.set_source_rgba(bg.0, bg.1, bg.2, 0.86);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(cr_r, cr_g, cr_b, 0.90);
                cr.set_line_width((base_stroke * 0.45).max(1.5));
                let _ = cr.stroke();

                cr.set_source_rgb(cr_r, cr_g, cr_b);
                cr.move_to(bx + pad_x, by + pad_y);
                pangocairo::functions::show_layout(cr, &layout);
            }
            Tool::Blur => {
                self.draw_pixelate(cr, ann);
            }
            Tool::Crop => {
                let x = ann.x1.min(ann.x2);
                let y = ann.y1.min(ann.y2);
                let w = (ann.x2 - ann.x1).abs();
                let h = (ann.y2 - ann.y1).abs();

                let _ = cr.save();
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
                cr.set_fill_rule(FillRule::EvenOdd);
                cr.rectangle(0.0, 0.0, self.width as f64, self.height as f64);
                cr.rectangle(x, y, w, h);
                let _ = cr.fill();

                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.set_line_width((base_stroke * 0.6).max(2.0));
                cr.set_dash(&[8.0, 6.0], 0.0);
                cr.rectangle(x, y, w, h);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);

                if w >= 20.0 && h >= 20.0 {
                    let badge = format!("{} × {} px", w.round() as i32, h.round() as i32);
                    let layout = pangocairo::functions::create_layout(cr);
                    let mut font = pango::FontDescription::new();
                    font.set_family("Sans");
                    font.set_weight(pango::Weight::Bold);
                    font.set_absolute_size((base_stroke * 3.8).clamp(14.0, 28.0) * pango::SCALE as f64);
                    layout.set_font_description(Some(&font));
                    layout.set_text(&badge);
                    let (tw, th) = layout.pixel_size();
                    let bx = x + 6.0;
                    let by = if y > th as f64 + 14.0 { y - th as f64 - 10.0 } else { y + 6.0 };
                    cr.set_source_rgba(0.06, 0.09, 0.14, 0.85);
                    cr.rectangle(bx, by, tw as f64 + 12.0, th as f64 + 6.0);
                    let _ = cr.fill();
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    cr.move_to(bx + 6.0, by + 3.0);
                    pangocairo::functions::show_layout(cr, &layout);
                }
                let _ = cr.restore();
            }
        }
    }

    fn draw_pixelate(&self, cr: &CairoCtx, ann: &Annotation) {
        let x0 = (ann.x1.min(ann.x2) as i32).clamp(0, self.width);
        let y0 = (ann.y1.min(ann.y2) as i32).clamp(0, self.height);
        let x1 = (ann.x1.max(ann.x2) as i32).clamp(0, self.width);
        let y1 = (ann.y1.max(ann.y2) as i32).clamp(0, self.height);

        let block = (self.width.max(self.height) / 120).clamp(12, 28);
        let mut by = y0;
        while by < y1 {
            let bh = (y1 - by).min(block);
            let mut bx = x0;
            while bx < x1 {
                let bw = (x1 - bx).min(block);
                let (mut r, mut g, mut b, mut count) = (0u64, 0u64, 0u64, 0u64);
                for py in by..(by + bh) {
                    let row = py as usize * self.stride;
                    for px in bx..(bx + bw) {
                        let idx = row + px as usize * 4;
                        if idx + 2 < self.base_pixels.len() {
                            b += self.base_pixels[idx] as u64;
                            g += self.base_pixels[idx + 1] as u64;
                            r += self.base_pixels[idx + 2] as u64;
                            count += 1;
                        }
                    }
                }
                if count > 0 {
                    cr.set_source_rgb(
                        (r / count) as f64 / 255.0,
                        (g / count) as f64 / 255.0,
                        (b / count) as f64 / 255.0,
                    );
                    cr.rectangle(bx as f64, by as f64, bw as f64, bh as f64);
                    let _ = cr.fill();
                }
                bx += block;
            }
            by += block;
        }
    }
}

fn unpremultiply_rgb(r: u32, g: u32, b: u32, a: u32) -> (u8, u8, u8) {
    if a == 0 {
        return (0, 0, 0);
    }
    if a >= 255 {
        return (r.min(255) as u8, g.min(255) as u8, b.min(255) as u8);
    }
    (
        ((r * 255 + a / 2) / a).min(255) as u8,
        ((g * 255 + a / 2) / a).min(255) as u8,
        ((b * 255 + a / 2) / a).min(255) as u8,
    )
}

pub fn detect_save_format(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => "jpeg",
        Some("webp") => "webp",
        Some("bmp") => "bmp",
        Some("tif" | "tiff") => "tiff",
        _ => "png",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_undo_clear_and_format_detection_work() {
        let mut ed = EditorState::from_blank(400, 300);
        assert!(!ed.can_undo());
        ed.annotations.push(Annotation::new_shape(
            Tool::Arrow,
            10.0,
            10.0,
            (1.0, 0.0, 0.0),
            1.0,
        ));
        assert!(ed.can_undo());
        ed.clear_annotations();
        assert_eq!(ed.annotations.len(), 0);
        assert!(ed.undo());
        assert_eq!(ed.annotations.len(), 1);

        assert!(ed.apply_crop(50.0, 40.0, 250.0, 190.0).unwrap());
        assert_eq!((ed.width(), ed.height()), (200, 150));
        assert!(ed.undo());
        assert_eq!((ed.width(), ed.height()), (400, 300));
        assert_eq!(ed.annotations.len(), 1);

        assert_eq!(detect_save_format(Path::new("shot.jpg")), "jpeg");
        assert_eq!(detect_save_format(Path::new("shot.JPEG")), "jpeg");
        assert_eq!(detect_save_format(Path::new("shot.webp")), "webp");
        assert_eq!(detect_save_format(Path::new("shot.png")), "png");
    }
}
