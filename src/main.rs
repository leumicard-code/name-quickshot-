// ============================================================================
// main.rs — QuickShot Studio V2.0 (Rust + GTK 4 + libadwaita + Spectacle Parity)
// ============================================================================

mod capture;
mod config;
mod editor;
mod icons;
mod mem_opt;
mod region_overlay;
mod theme;

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::gdk;
use gtk::gio;
use gtk::glib;
use gtk::pango;
use gtk::{
    Adjustment, Align, Box as GtkBox, Button, CheckButton, CssProvider, DrawingArea, DropDown,
    Entry, EventControllerKey, FileDialog, FileFilter, GestureDrag, Label,
    MenuButton, Orientation, PolicyType, Popover, PopoverMenu, PopoverMenuFlags, ProgressBar,
    Revealer, RevealerTransitionType, ScrolledWindow, Separator, SpinButton, ToggleButton,
};

use crate::capture::{
    default_screenshot_filename, open_containing_folder, spawn_capture, CaptureOptions,
};
use crate::config::{CaptureArea, SaveFormat, SaveMode, UserConfig};
use crate::editor::{Annotation, EditorState, Tool};
use crate::icons::{IconName, StaticIcon};
use crate::theme::{ALL_THEMES, Theme, ThemeMode};

const APP_ID: &str = "io.github.leumicard_code.QuickShot";
const BASE_TITLE: &str = "QuickShot Studio";

const SWATCH_COLORS: [(&str, (f64, f64, f64)); 6] = [
    ("#EF4444", (0.94, 0.27, 0.27)), // Red
    ("#F59E0B", (0.96, 0.62, 0.04)), // Amber
    ("#10B981", (0.06, 0.73, 0.51)), // Emerald
    ("#38BDF8", (0.22, 0.74, 0.97)), // Sky Blue
    ("#A855F7", (0.66, 0.33, 0.97)), // Violet
    ("#111827", (0.07, 0.09, 0.15)), // Ink Black
];

struct ActiveCapture {
    cancel: Arc<AtomicBool>,
    countdown_source: Option<glib::SourceId>,
    hold_guard: Option<gio::ApplicationHoldGuard>,
}

fn cleanup_temp_file(path: &Path) {
    if path.starts_with(std::env::temp_dir())
        || path.starts_with(crate::capture::capture_temp_dir())
    {
        let _ = fs::remove_file(path);
    }
}

fn build_app_menu() -> (gio::Menu, gio::Menu) {
    let root = gio::Menu::new();

    let file_menu = gio::Menu::new();
    file_menu.append(Some("Take a New Screenshot (Ctrl+N)"), Some("app.new_capture"));
    file_menu.append(Some("Open Image... (Ctrl+O)"), Some("app.open_image"));
    file_menu.append(Some("Save (Ctrl+S)"), Some("app.quick_save"));
    file_menu.append(Some("Save As... (Ctrl+Shift+S)"), Some("app.save_as"));
    file_menu.append(Some("Copy to Clipboard (Ctrl+C)"), Some("app.copy_image"));
    file_menu.append(Some("Quit (Ctrl+Q)"), Some("app.quit"));
    root.append_submenu(Some("File"), &file_menu);

    let mode_menu = gio::Menu::new();
    for (idx, label) in CaptureArea::LABELS.iter().enumerate() {
        mode_menu.append(Some(label), Some(&format!("app.set_area::{idx}")));
    }
    root.append_submenu(Some("Capture Mode"), &mode_menu);

    let settings_menu = gio::Menu::new();
    settings_menu.append(
        Some("Choose Default Save Folder..."),
        Some("app.choose_save_dir"),
    );
    let fmt_menu = gio::Menu::new();
    fmt_menu.append(Some("PNG (Lossless)"), Some("app.set_format::png"));
    fmt_menu.append(Some("JPEG (92% Quality)"), Some("app.set_format::jpg"));
    fmt_menu.append(Some("WebP (Modern)"), Some("app.set_format::webp"));
    settings_menu.append_submenu(Some("Default Save Format"), &fmt_menu);
    root.append_submenu(Some("Settings"), &settings_menu);

    let skin_menu = gio::Menu::new();
    for mode in ALL_THEMES {
        let th = Theme::get(mode);
        let id = match mode {
            ThemeMode::FrostLight => "app.theme_frost",
            ThemeMode::DarkElegance => "app.theme_elegance",
            ThemeMode::CatppuccinMocha => "app.theme_mocha",
            ThemeMode::WarmSepia => "app.theme_sepia",
            ThemeMode::TokyoNight => "app.theme_tokyo",
            ThemeMode::Nord => "app.theme_nord",
        };
        skin_menu.append(Some(th.name), Some(id));
    }
    root.append_submenu(Some("Themes"), &skin_menu);

    let help_menu = gio::Menu::new();
    help_menu.append(Some("About QuickShot Studio"), Some("app.about"));
    root.append_submenu(Some("Help"), &help_menu);

    (root, skin_menu)
}

fn build_save_split_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("Save (Ctrl+S)"), Some("app.quick_save"));
    menu.append(Some("Save As... (Ctrl+Shift+S)"), Some("app.save_as"));
    menu.append(
        Some("Configure Save Folder..."),
        Some("app.choose_save_dir"),
    );
    menu
}

fn build_ui(app: &adw::Application, skip_startup_capture: bool) {
    let loaded_cfg = UserConfig::load();
    let initial_theme = Theme::get(loaded_cfg.theme);
    initial_theme.apply_adwaita();

    let css_provider = CssProvider::new();
    css_provider.load_from_string(&initial_theme.to_gtk_css());
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &css_provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 100,
        );
    }

    let cfg = Rc::new(RefCell::new(loaded_cfg.clone()));
    let active_theme = Rc::new(RefCell::new(initial_theme.clone()));
    let editor_state: Rc<RefCell<Option<EditorState>>> = Rc::new(RefCell::new(None));
    let last_temp: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    let last_saved: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    let active_tool = Rc::new(Cell::new(Tool::Arrow));
    let active_color = Rc::new(Cell::new(SWATCH_COLORS[0].1));
    let stroke_scale = Rc::new(Cell::new(1.0_f64));
    let active_capture: Rc<RefCell<Option<ActiveCapture>>> = Rc::new(RefCell::new(None));
    let (cap_tx, cap_rx) = mpsc::channel::<anyhow::Result<PathBuf>>();
    let cap_rx = Rc::new(RefCell::new(cap_rx));

    // Track Cairo header/tool icons for live theme switching
    let theme_icons: Rc<RefCell<Vec<StaticIcon>>> = Rc::new(RefCell::new(Vec::new()));
    let make_icon = |name: IconName, px: i32, active: bool| -> StaticIcon {
        let ic = StaticIcon::new_header(name, px, &initial_theme, active);
        theme_icons.borrow_mut().push(ic.clone());
        ic
    };

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(BASE_TITLE)
        .icon_name(APP_ID)
        .default_width(1080)
        .default_height(690)
        .build();
    window.add_css_class("studio-window");
    window.set_size_request(760, 480);

    // ── HeaderBar ────────────────────────────────────────────────────────────
    let (menu_model, skin_menu_model) = build_app_menu();
    let header = adw::HeaderBar::builder()
        .centering_policy(adw::CenteringPolicy::Loose)
        .build();
    header.add_css_class("studio-header");

    let win_title = adw::WindowTitle::new(BASE_TITLE, "Ready");
    header.set_title_widget(Some(&win_title));

    let hdr_left = GtkBox::new(Orientation::Horizontal, 4);
    hdr_left.set_valign(Align::Center);
    let ico_cam_hdr = make_icon(IconName::Camera, 16, true);
    let btn_hdr_new = Button::builder()
        .child(ico_cam_hdr.widget())
        .tooltip_text("Take a New Screenshot (Ctrl+N)")
        .build();
    btn_hdr_new.add_css_class("header-tool-btn");

    let ico_open_hdr = make_icon(IconName::FolderOpen, 16, false);
    let btn_hdr_open = Button::builder()
        .child(ico_open_hdr.widget())
        .tooltip_text("Open Existing Image (Ctrl+O)")
        .build();
    btn_hdr_open.add_css_class("header-tool-btn");

    hdr_left.append(&btn_hdr_new);
    hdr_left.append(&btn_hdr_open);
    header.pack_start(&hdr_left);

    let theme_popover = PopoverMenu::from_model(Some(&skin_menu_model));
    let ico_palette = make_icon(IconName::Palette, 16, false);
    let btn_theme = MenuButton::builder()
        .child(ico_palette.widget())
        .popover(&theme_popover)
        .tooltip_text("Switch Studio Theme")
        .build();
    btn_theme.add_css_class("header-menu-btn");
    btn_theme.set_valign(Align::Center);

    let main_popover = PopoverMenu::from_model_full(&menu_model, PopoverMenuFlags::NESTED);
    let btn_menu = MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .popover(&main_popover)
        .tooltip_text("Menu (File, Capture Mode, Settings, Themes)")
        .build();
    btn_menu.add_css_class("header-menu-btn");
    btn_menu.set_valign(Align::Center);

    header.pack_end(&btn_menu);
    header.pack_end(&btn_theme);

    let toolbar_view = adw::ToolbarView::new();
    toolbar_view.add_top_bar(&header);

    let toast_overlay = adw::ToastOverlay::new();
    let show_toast: Rc<dyn Fn(&str)> = {
        let ov = toast_overlay.clone();
        Rc::new(move |msg: &str| {
            let t = adw::Toast::builder().title(msg).timeout(2).build();
            ov.add_toast(t);
        })
    };

    // ── Left Pane: Info Banner + Preview Canvas + Annotation Bar ────────────
    let left_pane = GtkBox::new(Orientation::Vertical, 0);
    left_pane.set_hexpand(true);
    left_pane.set_vexpand(true);

    // Post-Save Info Banner (Spectacle-style link + Open Containing Folder)
    let banner_box = GtkBox::new(Orientation::Horizontal, 8);
    banner_box.add_css_class("save-banner");
    banner_box.set_valign(Align::Center);

    let lbl_banner = Label::new(None);
    lbl_banner.add_css_class("save-banner-title");
    lbl_banner.set_hexpand(true);
    lbl_banner.set_xalign(0.0);
    lbl_banner.set_ellipsize(pango::EllipsizeMode::Middle);

    let btn_open_folder = Button::with_label("Open Containing Folder");
    btn_open_folder.add_css_class("action-btn");

    let btn_copy_path = Button::with_label("Copy Path");
    btn_copy_path.add_css_class("action-btn");

    let btn_close_banner = Button::with_label("×");
    btn_close_banner.add_css_class("tool-btn");
    btn_close_banner.set_tooltip_text(Some("Dismiss"));

    banner_box.append(&lbl_banner);
    banner_box.append(&btn_open_folder);
    banner_box.append(&btn_copy_path);
    banner_box.append(&btn_close_banner);

    let banner_revealer = Revealer::builder()
        .transition_type(RevealerTransitionType::SlideDown)
        .reveal_child(false)
        .child(&banner_box)
        .build();
    left_pane.append(&banner_revealer);

    // Preview & Annotation Canvas
    let canvas = DrawingArea::new();
    canvas.set_hexpand(true);
    canvas.set_vexpand(true);
    canvas.set_cursor_from_name(Some("crosshair"));

    {
        let ed_rc = Rc::clone(&editor_state);
        let th_rc = Rc::clone(&active_theme);
        canvas.set_draw_func(move |widget, cr, w, h| {
            let th = th_rc.borrow();
            let cb = th.canvas_bg;
            cr.set_source_rgb(
                cb.0 as f64 / 255.0,
                cb.1 as f64 / 255.0,
                cb.2 as f64 / 255.0,
            );
            let _ = cr.paint();

            if let Some(ed) = ed_rc.borrow().as_ref() {
                ed.draw_on_widget(cr, w as f64, h as f64);
            } else {
                let layout = widget.create_pango_layout(Some(
                    "No screenshot loaded\nClick \"Take a New Screenshot\" (Ctrl+N) or Open Image (Ctrl+O)",
                ));
                let mut font = pango::FontDescription::new();
                font.set_family("Sans");
                font.set_weight(pango::Weight::Semibold);
                font.set_absolute_size(14.0 * pango::SCALE as f64);
                layout.set_font_description(Some(&font));
                layout.set_alignment(pango::Alignment::Center);
                let (lw, lh) = layout.pixel_size();
                let tm = th.text_muted;
                cr.set_source_rgba(
                    tm.0 as f64 / 255.0,
                    tm.1 as f64 / 255.0,
                    tm.2 as f64 / 255.0,
                    0.85,
                );
                cr.move_to((w as f64 - lw as f64) * 0.5, (h as f64 - lh as f64) * 0.5);
                pangocairo::functions::show_layout(cr, &layout);
            }
        });
    }
    left_pane.append(&canvas);

    // Bottom Annotation Toolbar
    let annot_bar = GtkBox::new(Orientation::Horizontal, 6);
    annot_bar.add_css_class("annot-bar");
    annot_bar.set_valign(Align::Center);

    let make_tool_btn = |icon: IconName, tip: &str, group: Option<&ToggleButton>, active: bool| {
        let ic = make_icon(icon, 16, active);
        let btn = ToggleButton::builder()
            .child(ic.widget())
            .tooltip_text(tip)
            .active(active)
            .build();
        btn.add_css_class("tool-btn");
        if let Some(g) = group {
            btn.set_group(Some(g));
        }
        (btn, ic)
    };

    let (btn_arrow, ico_arrow) = make_tool_btn(IconName::Arrow, "Arrow", None, true);
    let (btn_rect, ico_rect) = make_tool_btn(IconName::Rect, "Rectangle", Some(&btn_arrow), false);
    let (btn_pen, ico_pen) = make_tool_btn(IconName::Pen, "Freehand Pen", Some(&btn_arrow), false);
    let (btn_hi, ico_hi) = make_tool_btn(IconName::Highlight, "Highlighter", Some(&btn_arrow), false);
    let (btn_text, ico_text) = make_tool_btn(IconName::Text, "Text (Hebrew RTL Supported)", Some(&btn_arrow), false);
    let (btn_blur, ico_blur) = make_tool_btn(IconName::Blur, "Privacy Pixelate / Blur", Some(&btn_arrow), false);
    let (btn_crop, ico_crop) = make_tool_btn(IconName::Crop, "Crop Image", Some(&btn_arrow), false);

    let tools_row = GtkBox::new(Orientation::Horizontal, 2);
    for b in [&btn_arrow, &btn_rect, &btn_pen, &btn_hi, &btn_text, &btn_blur, &btn_crop] {
        tools_row.append(b);
    }
    annot_bar.append(&tools_row);
    annot_bar.append(&Separator::new(Orientation::Vertical));

    // Color swatches (single display CSS provider — zero deprecated style_context calls)
    let swatch_css = CssProvider::new();
    let swatch_rules: String = SWATCH_COLORS
        .iter()
        .enumerate()
        .map(|(i, &(hex, _))| {
            format!("button.swatch-{i} {{ background-color: {hex}; background-image: none; }}\n")
        })
        .collect();
    swatch_css.load_from_string(&swatch_rules);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &swatch_css,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 120,
        );
    }

    let swatch_btns: Rc<RefCell<Vec<Button>>> = Rc::new(RefCell::new(Vec::new()));
    let swatch_box = GtkBox::new(Orientation::Horizontal, 4);
    swatch_box.set_valign(Align::Center);
    for (idx, &(_, rgb)) in SWATCH_COLORS.iter().enumerate() {
        let b = Button::new();
        b.set_valign(Align::Center);
        b.set_tooltip_text(Some("Annotation Color"));
        b.add_css_class(&format!("swatch-{idx}"));
        b.add_css_class(if idx == 0 {
            "color-swatch-active"
        } else {
            "color-swatch"
        });

        let active_color_c = Rc::clone(&active_color);
        let ed_rc = Rc::clone(&editor_state);
        let swatches_c = Rc::clone(&swatch_btns);
        b.connect_clicked(move |_| {
            active_color_c.set(rgb);
            if let Some(ed) = ed_rc.borrow_mut().as_mut() {
                ed.active_color = rgb;
            }
            for (j, sb) in swatches_c.borrow().iter().enumerate() {
                sb.remove_css_class("color-swatch");
                sb.remove_css_class("color-swatch-active");
                sb.add_css_class(if j == idx {
                    "color-swatch-active"
                } else {
                    "color-swatch"
                });
            }
        });
        swatch_box.append(&b);
        swatch_btns.borrow_mut().push(b);
    }
    annot_bar.append(&swatch_box);
    annot_bar.append(&Separator::new(Orientation::Vertical));

    // Stroke Width Toggle (S / M / L)
    let btn_stroke = Button::with_label("M");
    btn_stroke.add_css_class("tool-btn");
    btn_stroke.set_tooltip_text(Some("Brush / Font Size (S / M / L)"));
    {
        let ss = Rc::clone(&stroke_scale);
        let ed_rc = Rc::clone(&editor_state);
        btn_stroke.connect_clicked(move |btn| {
            let (next_val, next_lbl) = if ss.get() < 0.9 {
                (1.0, "M")
            } else if ss.get() < 1.3 {
                (1.6, "L")
            } else {
                (0.65, "S")
            };
            ss.set(next_val);
            btn.set_label(next_lbl);
            if let Some(ed) = ed_rc.borrow_mut().as_mut() {
                ed.stroke_scale = next_val;
            }
        });
    }
    annot_bar.append(&btn_stroke);

    let annot_spacer = GtkBox::new(Orientation::Horizontal, 0);
    annot_spacer.set_hexpand(true);
    annot_bar.append(&annot_spacer);

    let ico_undo = make_icon(IconName::Undo, 15, false);
    let btn_undo = Button::builder()
        .child(ico_undo.widget())
        .tooltip_text("Undo (Ctrl+Z)")
        .sensitive(false)
        .build();
    btn_undo.add_css_class("tool-btn");

    let ico_clear = make_icon(IconName::Clear, 15, false);
    let btn_clear = Button::builder()
        .child(ico_clear.widget())
        .tooltip_text("Clear All Annotations")
        .sensitive(false)
        .build();
    btn_clear.add_css_class("tool-btn");

    annot_bar.append(&btn_undo);
    annot_bar.append(&btn_clear);
    left_pane.append(&annot_bar);

    // ── Right Pane: Spectacle Controls Sidebar ───────────────────────────────
    let sidebar_content = GtkBox::new(Orientation::Vertical, 12);
    sidebar_content.set_margin_top(12);
    sidebar_content.set_margin_bottom(12);
    sidebar_content.set_margin_start(12);
    sidebar_content.set_margin_end(12);

    // Card 1: Capture Mode
    let card_mode = GtkBox::new(Orientation::Vertical, 8);
    card_mode.add_css_class("capture-card");

    let lbl_mode_hdr = Label::new(Some("CAPTURE MODE"));
    lbl_mode_hdr.add_css_class("section-title");
    lbl_mode_hdr.set_xalign(0.0);
    card_mode.append(&lbl_mode_hdr);

    let lbl_area = Label::new(Some("Area"));
    lbl_area.add_css_class("field-label");
    lbl_area.set_xalign(0.0);
    let dd_area = DropDown::from_strings(&CaptureArea::LABELS);
    dd_area.set_selected(loaded_cfg.capture_area.to_index());
    dd_area.set_hexpand(true);
    card_mode.append(&lbl_area);
    card_mode.append(&dd_area);

    let delay_row = GtkBox::new(Orientation::Horizontal, 8);
    delay_row.set_valign(Align::Center);
    let lbl_delay = Label::new(Some("Delay (sec)"));
    lbl_delay.add_css_class("field-label");
    lbl_delay.set_hexpand(true);
    lbl_delay.set_xalign(0.0);
    let adj = Adjustment::new(loaded_cfg.delay_secs as f64, 0.0, 60.0, 1.0, 5.0, 0.0);
    let spin_delay = SpinButton::new(Some(&adj), 1.0, 0);
    spin_delay.set_sensitive(!loaded_cfg.on_click);
    delay_row.append(&lbl_delay);
    delay_row.append(&spin_delay);
    card_mode.append(&delay_row);

    let chk_on_click = CheckButton::with_label("On Click (Wait for mouse click)");
    chk_on_click.set_active(loaded_cfg.on_click);
    card_mode.append(&chk_on_click);

    let progress_bar = ProgressBar::new();
    progress_bar.set_visible(false);
    progress_bar.set_show_text(true);
    card_mode.append(&progress_bar);

    let btn_capture = Button::with_label("Take a New Screenshot");
    btn_capture.add_css_class("capture-cta");
    btn_capture.set_tooltip_text(Some("Take a New Screenshot (Ctrl+N)"));
    card_mode.append(&btn_capture);

    sidebar_content.append(&card_mode);

    // Card 2: Options
    let card_opts = GtkBox::new(Orientation::Vertical, 7);
    card_opts.add_css_class("capture-card");

    let lbl_opts_hdr = Label::new(Some("OPTIONS"));
    lbl_opts_hdr.add_css_class("section-title");
    lbl_opts_hdr.set_xalign(0.0);
    card_opts.append(&lbl_opts_hdr);

    let chk_pointer = CheckButton::with_label("Include mouse pointer");
    chk_pointer.set_active(loaded_cfg.include_pointer);

    let chk_decor = CheckButton::with_label("Include window titlebar & borders");
    chk_decor.set_active(loaded_cfg.include_decorations);

    let chk_shadow = CheckButton::with_label("Include window shadow");
    chk_shadow.set_active(loaded_cfg.include_shadow);

    let chk_popup = CheckButton::with_label("Capture current pop-up only");
    chk_popup.set_active(loaded_cfg.capture_popup_only);

    let chk_quit = CheckButton::with_label("Quit after manual Save or Copy");
    chk_quit.set_active(loaded_cfg.quit_after_save_or_copy);

    let chk_on_launch = CheckButton::with_label("Capture full screen on launch");
    chk_on_launch.set_active(loaded_cfg.capture_on_launch);

    for c in [
        &chk_pointer,
        &chk_decor,
        &chk_shadow,
        &chk_popup,
        &chk_quit,
        &chk_on_launch,
    ] {
        card_opts.append(c);
    }

    let lbl_dir_hint = Label::new(Some(&format!(
        "Default folder: {}",
        loaded_cfg.effective_save_dir().display()
    )));
    lbl_dir_hint.add_css_class("hint-label");
    lbl_dir_hint.set_xalign(0.0);
    lbl_dir_hint.set_ellipsize(pango::EllipsizeMode::Start);
    lbl_dir_hint.set_margin_top(4);
    card_opts.append(&lbl_dir_hint);

    sidebar_content.append(&card_opts);

    let side_spacer = GtkBox::new(Orientation::Vertical, 0);
    side_spacer.set_vexpand(true);
    sidebar_content.append(&side_spacer);

    // Bottom Actions: Copy + Save SplitButton (remembers last SaveMode)
    let action_row = GtkBox::new(Orientation::Horizontal, 8);
    action_row.set_homogeneous(true);

    let btn_copy = Button::with_label("Copy Image");
    btn_copy.add_css_class("action-btn");
    btn_copy.set_tooltip_text(Some("Copy edited screenshot to Clipboard (Ctrl+C)"));
    btn_copy.set_sensitive(false);

    let save_split_menu = build_save_split_menu();
    let btn_save_split = adw::SplitButton::builder()
        .label(match loaded_cfg.default_save_mode {
            SaveMode::QuickSave => "Save",
            SaveMode::SaveAs => "Save As...",
        })
        .menu_model(&save_split_menu)
        .sensitive(false)
        .tooltip_text("Save screenshot (remembers Save / Save As mode)")
        .build();
    btn_save_split.add_css_class("save-split");

    action_row.append(&btn_copy);
    action_row.append(&btn_save_split);
    sidebar_content.append(&action_row);

    let sidebar_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .child(&sidebar_content)
        .width_request(310)
        .build();
    sidebar_scroll.add_css_class("sidebar-panel");

    let main_hbox = GtkBox::new(Orientation::Horizontal, 0);
    main_hbox.append(&left_pane);
    main_hbox.append(&sidebar_scroll);

    toast_overlay.set_child(Some(&main_hbox));
    toolbar_view.set_content(Some(&toast_overlay));
    window.set_content(Some(&toolbar_view));

    // Sync option sensitivity helper
    let sync_option_sensitivity: Rc<dyn Fn()> = {
        let dd_area = dd_area.clone();
        let chk_on_click = chk_on_click.clone();
        let spin_delay = spin_delay.clone();
        let chk_decor = chk_decor.clone();
        let chk_shadow = chk_shadow.clone();
        let chk_popup = chk_popup.clone();
        Rc::new(move || {
            let area = CaptureArea::from_index(dd_area.selected());
            let is_win = area.is_window_mode();
            let is_cursor = area == CaptureArea::WindowUnderCursor;
            let is_region = area == CaptureArea::RectangularRegion;
            chk_decor.set_sensitive(is_win);
            chk_shadow.set_sensitive(is_win);
            chk_popup.set_sensitive(is_cursor);
            chk_on_click.set_sensitive(!is_region);
            spin_delay.set_sensitive(!chk_on_click.is_active() || is_region);
        })
    };
    sync_option_sensitivity();

    // Update UI buttons after image load / edit
    let sync_editor_buttons: Rc<dyn Fn()> = {
        let ed_rc = Rc::clone(&editor_state);
        let btn_undo = btn_undo.clone();
        let btn_clear = btn_clear.clone();
        let btn_copy = btn_copy.clone();
        let btn_save = btn_save_split.clone();
        let win_title = win_title.clone();
        Rc::new(move || {
            let borrow = ed_rc.borrow();
            if let Some(ed) = borrow.as_ref() {
                btn_undo.set_sensitive(ed.can_undo());
                btn_clear.set_sensitive(ed.can_clear());
                btn_copy.set_sensitive(true);
                btn_save.set_sensitive(true);
                win_title.set_subtitle(&format!("{} × {} px", ed.width(), ed.height()));
            } else {
                btn_undo.set_sensitive(false);
                btn_clear.set_sensitive(false);
                btn_copy.set_sensitive(false);
                btn_save.set_sensitive(false);
                win_title.set_subtitle("Ready");
            }
        })
    };

    let load_image_path: Rc<dyn Fn(PathBuf, Option<(f64, f64, f64, f64)>, bool)> = {
        let ed_rc = Rc::clone(&editor_state);
        let last_temp = Rc::clone(&last_temp);
        let active_tool = Rc::clone(&active_tool);
        let active_color = Rc::clone(&active_color);
        let stroke_scale = Rc::clone(&stroke_scale);
        let canvas = canvas.clone();
        let sync_btns = Rc::clone(&sync_editor_buttons);
        let toast_fn = Rc::clone(&show_toast);
        let banner_rev = banner_revealer.clone();
        Rc::new(move |path: PathBuf, crop_rect: Option<(f64, f64, f64, f64)>, is_temp: bool| {
            match EditorState::from_file(&path) {
                Ok(mut ed) => {
                    ed.current_tool = active_tool.get();
                    ed.active_color = active_color.get();
                    ed.stroke_scale = stroke_scale.get();
                    if let Some((x1, y1, x2, y2)) = crop_rect {
                        let _ = ed.apply_crop(x1, y1, x2, y2);
                    }
                    *ed_rc.borrow_mut() = Some(ed);
                    if is_temp {
                        if let Some(old) = last_temp.borrow_mut().replace(path) {
                            cleanup_temp_file(&old);
                        }
                    } else if let Some(old) = last_temp.borrow_mut().take() {
                        cleanup_temp_file(&old);
                    }
                    banner_rev.set_reveal_child(false);
                    sync_btns();
                    canvas.queue_draw();
                    mem_opt::trim();
                }
                Err(err) => toast_fn(&format!("Failed to load image: {err}")),
            }
        })
    };

    // ── Capture Flow (Immediate, Delayed Countdown + Cancel, Region Overlay) ──
    let reset_capture_ui: Rc<dyn Fn()> = {
        let btn_capture = btn_capture.clone();
        let progress_bar = progress_bar.clone();
        let window = window.clone();
        let sync_btns = Rc::clone(&sync_editor_buttons);
        Rc::new(move || {
            btn_capture.set_label("Take a New Screenshot");
            btn_capture.remove_css_class("capture-cancel");
            btn_capture.add_css_class("capture-cta");
            progress_bar.set_visible(false);
            progress_bar.set_fraction(0.0);
            window.set_title(Some(BASE_TITLE));
            sync_btns();
        })
    };

    let launch_capture_worker: Rc<dyn Fn(CaptureOptions)> = {
        let active_capture = Rc::clone(&active_capture);
        let window = window.clone();
        let btn_capture = btn_capture.clone();
        let cap_tx = cap_tx.clone();
        Rc::new(move |opts: CaptureOptions| {
            let cancel = Arc::new(AtomicBool::new(false));
            let hold_guard = window.application().map(|a| a.hold());
            *active_capture.borrow_mut() = Some(ActiveCapture {
                cancel: Arc::clone(&cancel),
                countdown_source: None,
                hold_guard,
            });
            btn_capture.set_label("Cancel");
            btn_capture.remove_css_class("capture-cta");
            btn_capture.add_css_class("capture-cancel");

            window.set_visible(false);

            let tx = cap_tx.clone();
            glib::timeout_add_local_once(Duration::from_millis(160), move || {
                spawn_capture(opts, cancel, tx);
            });
        })
    };

    let cancel_active_capture: Rc<dyn Fn()> = {
        let active_capture = Rc::clone(&active_capture);
        let reset_ui = Rc::clone(&reset_capture_ui);
        let window = window.clone();
        let toast_fn = Rc::clone(&show_toast);
        Rc::new(move || {
            if let Some(mut ac) = active_capture.borrow_mut().take() {
                ac.cancel.store(true, Ordering::Release);
                if let Some(src) = ac.countdown_source.take() {
                    src.remove();
                }
                reset_ui();
                window.present();
                toast_fn("Capture cancelled");
            }
        })
    };

    let start_capture_action: Rc<dyn Fn()> = {
        let active_capture = Rc::clone(&active_capture);
        let cfg = Rc::clone(&cfg);
        let window = window.clone();
        let btn_capture = btn_capture.clone();
        let progress_bar = progress_bar.clone();
        let win_title = win_title.clone();
        let cancel_fn = Rc::clone(&cancel_active_capture);
        let launch_worker = Rc::clone(&launch_capture_worker);
        Rc::new(move || {
            if active_capture.borrow().is_some() {
                cancel_fn();
                return;
            }
            let c = cfg.borrow().clone();
            let opts = CaptureOptions {
                area: c.capture_area,
                on_click: c.on_click,
                include_pointer: c.include_pointer,
                include_decorations: c.include_decorations,
                include_shadow: c.include_shadow,
                capture_popup_only: c.capture_popup_only,
            };
            let effective_delay = if opts.on_click && opts.area != CaptureArea::RectangularRegion {
                0
            } else {
                c.delay_secs
            };

            if effective_delay == 0 {
                launch_worker(opts);
                return;
            }

            // Spectacle-style minimized countdown with cancelable ProgressBar + title timer
            let cancel = Arc::new(AtomicBool::new(false));
            let total = effective_delay as f64;
            let start_time = Instant::now();

            btn_capture.set_label("Cancel");
            btn_capture.remove_css_class("capture-cta");
            btn_capture.add_css_class("capture-cancel");
            progress_bar.set_visible(true);
            progress_bar.set_fraction(0.0);
            progress_bar.set_text(Some(&format!("Capturing in {effective_delay}s...")));
            window.set_title(Some(&format!("{effective_delay}s — {BASE_TITLE}")));
            win_title.set_subtitle(&format!("Capturing in {effective_delay}s..."));
            window.minimize();

            let active_c = Rc::clone(&active_capture);
            let pb_c = progress_bar.clone();
            let win_c = window.clone();
            let wt_c = win_title.clone();
            let launch_c = Rc::clone(&launch_worker);
            let cancel_flag = Arc::clone(&cancel);
            let src_id = glib::timeout_add_local(Duration::from_millis(100), move || {
                if cancel_flag.load(Ordering::Acquire) {
                    return glib::ControlFlow::Break;
                }
                let elapsed = start_time.elapsed().as_secs_f64();
                if elapsed >= total {
                    if let Some(mut ac) = active_c.borrow_mut().take() {
                        ac.countdown_source = None;
                    }
                    pb_c.set_visible(false);
                    win_c.set_title(Some(BASE_TITLE));
                    launch_c(opts);
                    return glib::ControlFlow::Break;
                }
                let rem = (total - elapsed).ceil() as u32;
                pb_c.set_fraction((elapsed / total).clamp(0.0, 1.0));
                pb_c.set_text(Some(&format!("Capturing in {rem}s...")));
                win_c.set_title(Some(&format!("{rem}s — {BASE_TITLE}")));
                wt_c.set_subtitle(&format!("Capturing in {rem}s..."));
                glib::ControlFlow::Continue
            });

            *active_capture.borrow_mut() = Some(ActiveCapture {
                cancel,
                countdown_source: Some(src_id),
                hold_guard: None,
            });
        })
    };

    // Poll background capture worker results (~40ms)
    {
        let cap_rx = Rc::clone(&cap_rx);
        let active_capture = Rc::clone(&active_capture);
        let reset_ui = Rc::clone(&reset_capture_ui);
        let load_img = Rc::clone(&load_image_path);
        let window = window.clone();
        let toast_fn = Rc::clone(&show_toast);
        let cfg = Rc::clone(&cfg);

        glib::timeout_add_local(Duration::from_millis(40), move || {
            let received = cap_rx.borrow().try_recv().ok();
            if let Some(res) = received {
                let Some(mut ac) = active_capture.borrow_mut().take() else {
                    // Already cancelled before worker completed — drop stale temp file
                    if let Ok(path) = res {
                        cleanup_temp_file(&path);
                    }
                    return glib::ControlFlow::Continue;
                };
                let was_cancelled = ac.cancel.load(Ordering::Acquire);
                let _hold_guard = ac.hold_guard.take();
                reset_ui();

                if was_cancelled {
                    if let Ok(path) = res {
                        cleanup_temp_file(&path);
                    }
                    window.present();
                    return glib::ControlFlow::Continue;
                }

                match res {
                    Ok(path) => {
                        let is_region = cfg.borrow().capture_area == CaptureArea::RectangularRegion;
                        if is_region {
                            let load_done = Rc::clone(&load_img);
                            let win_done = window.clone();
                            let p_clone = path.clone();
                            let toast_done = Rc::clone(&toast_fn);
                            let region_hold = _hold_guard;
                            region_overlay::open_region_selector(&window, path, move |sel| {
                                let _keep_alive = &region_hold;
                                if let Some(rect) = sel {
                                    load_done(p_clone.clone(), Some(rect), true);
                                    win_done.present();
                                } else {
                                    cleanup_temp_file(&p_clone);
                                    win_done.present();
                                    toast_done("Region selection cancelled");
                                }
                            });
                        } else {
                            load_img(path, None, true);
                            window.present();
                        }
                    }
                    Err(err) => {
                        window.present();
                        toast_fn(&format!("{err}"));
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // ── Save & Copy Helpers ──────────────────────────────────────────────────
    let show_saved_banner: Rc<dyn Fn(PathBuf)> = {
        let last_saved = Rc::clone(&last_saved);
        let lbl_banner = lbl_banner.clone();
        let banner_rev = banner_revealer.clone();
        Rc::new(move |path: PathBuf| {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("screenshot.png");
            lbl_banner.set_text(&format!("Saved: {name}"));
            lbl_banner.set_tooltip_text(Some(&path.to_string_lossy()));
            *last_saved.borrow_mut() = Some(path);
            banner_rev.set_reveal_child(true);
        })
    };

    let quick_save_action: Rc<dyn Fn()> = {
        let ed_rc = Rc::clone(&editor_state);
        let cfg = Rc::clone(&cfg);
        let split_btn = btn_save_split.clone();
        let show_banner = Rc::clone(&show_saved_banner);
        let toast_fn = Rc::clone(&show_toast);
        let win_c = window.clone();
        Rc::new(move || {
            let (dir, fmt, quit_after) = {
                let mut c = cfg.borrow_mut();
                c.default_save_mode = SaveMode::QuickSave;
                c.save();
                (c.effective_save_dir(), c.default_format, c.quit_after_save_or_copy)
            };
            split_btn.set_label("Save");
            let _ = fs::create_dir_all(&dir);
            let dest = dir.join(default_screenshot_filename(fmt));
            let res = {
                let borrow = ed_rc.borrow();
                let Some(ed) = borrow.as_ref() else { return };
                ed.export_to_file(&dest)
            };
            match res {
                Ok(()) => {
                    show_banner(dest.clone());
                    toast_fn(&format!("Saved to {}", dest.display()));
                    if quit_after {
                        let w = win_c.clone();
                        glib::timeout_add_local_once(Duration::from_millis(120), move || {
                            w.close();
                        });
                    }
                }
                Err(err) => toast_fn(&format!("Save failed: {err}")),
            }
        })
    };

    let save_as_action: Rc<dyn Fn()> = {
        let ed_rc = Rc::clone(&editor_state);
        let cfg = Rc::clone(&cfg);
        let split_btn = btn_save_split.clone();
        let show_banner = Rc::clone(&show_saved_banner);
        let toast_fn = Rc::clone(&show_toast);
        let win_c = window.clone();
        Rc::new(move || {
            if ed_rc.borrow().is_none() {
                return;
            }
            let (dir, fmt) = {
                let mut c = cfg.borrow_mut();
                c.default_save_mode = SaveMode::SaveAs;
                c.save();
                (c.effective_save_dir(), c.default_format)
            };
            split_btn.set_label("Save As...");

            let filter = FileFilter::new();
            filter.set_name(Some("Images (PNG, JPEG, WebP, BMP, TIFF)"));
            for pat in ["*.png", "*.jpg", "*.jpeg", "*.webp", "*.bmp", "*.tiff"] {
                filter.add_pattern(pat);
            }
            let filters = gio::ListStore::new::<FileFilter>();
            filters.append(&filter);

            let dlg = FileDialog::builder()
                .title("Save Screenshot As")
                .initial_name(default_screenshot_filename(fmt))
                .filters(&filters)
                .build();
            if dir.exists() {
                dlg.set_initial_folder(Some(&gio::File::for_path(&dir)));
            }

            let ed_c = Rc::clone(&ed_rc);
            let show_b = Rc::clone(&show_banner);
            let toast_c = Rc::clone(&toast_fn);
            let cfg_c = Rc::clone(&cfg);
            let win_done = win_c.clone();
            dlg.save(Some(&win_c), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(mut dest) = file.path() {
                        if dest.extension().is_none() {
                            dest.set_extension(fmt.extension());
                        }
                        let export_res = {
                            let borrow = ed_c.borrow();
                            borrow.as_ref().map(|ed| ed.export_to_file(&dest))
                        };
                        if let Some(r) = export_res {
                            match r {
                                Ok(()) => {
                                    show_b(dest);
                                    if cfg_c.borrow().quit_after_save_or_copy {
                                        glib::timeout_add_local_once(
                                            Duration::from_millis(120),
                                            move || win_done.close(),
                                        );
                                    }
                                }
                                Err(err) => toast_c(&format!("Save failed: {err}")),
                            }
                        }
                    }
                }
            });
        })
    };

    let copy_image_action: Rc<dyn Fn()> = {
        let ed_rc = Rc::clone(&editor_state);
        let win_c = window.clone();
        let cfg = Rc::clone(&cfg);
        let toast_fn = Rc::clone(&show_toast);
        Rc::new(move || {
            let tex = {
                let borrow = ed_rc.borrow();
                let Some(ed) = borrow.as_ref() else { return };
                ed.export_texture()
            };
            match tex {
                Ok(t) => {
                    WidgetExt::display(&win_c).clipboard().set_texture(&t);
                    toast_fn("Screenshot copied to Clipboard");
                    if cfg.borrow().quit_after_save_or_copy {
                        let w = win_c.clone();
                        glib::timeout_add_local_once(Duration::from_millis(160), move || w.close());
                    }
                }
                Err(err) => toast_fn(&format!("Clipboard error: {err}")),
            }
        })
    };

    let open_image_action: Rc<dyn Fn()> = {
        let win_c = window.clone();
        let load_img = Rc::clone(&load_image_path);
        Rc::new(move || {
            let filter = FileFilter::new();
            filter.set_name(Some("Images"));
            for pat in ["*.png", "*.jpg", "*.jpeg", "*.webp", "*.bmp", "*.tiff"] {
                filter.add_pattern(pat);
            }
            let filters = gio::ListStore::new::<FileFilter>();
            filters.append(&filter);
            let dlg = FileDialog::builder()
                .title("Open Image to Annotate")
                .filters(&filters)
                .build();
            let load_c = Rc::clone(&load_img);
            dlg.open(Some(&win_c), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(p) = file.path() {
                        load_c(p, None, false);
                    }
                }
            });
        })
    };

    let choose_save_dir_action: Rc<dyn Fn()> = {
        let win_c = window.clone();
        let cfg = Rc::clone(&cfg);
        let lbl_dir = lbl_dir_hint.clone();
        let toast_fn = Rc::clone(&show_toast);
        Rc::new(move || {
            let dlg = FileDialog::builder()
                .title("Choose Default Save Folder")
                .build();
            let cfg_c = Rc::clone(&cfg);
            let lbl_c = lbl_dir.clone();
            let toast_c = Rc::clone(&toast_fn);
            dlg.select_folder(Some(&win_c), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(p) = file.path() {
                        cfg_c.borrow_mut().save_dir = Some(p.clone());
                        cfg_c.borrow().save();
                        lbl_c.set_text(&format!("Default folder: {}", p.display()));
                        toast_c("Default save folder updated");
                    }
                }
            });
        })
    };

    // ── Wire Sidebar, Banner & Toolbar Signals ───────────────────────────────
    {
        let start = Rc::clone(&start_capture_action);
        btn_capture.connect_clicked(move |_| start());
        let start2 = Rc::clone(&start_capture_action);
        btn_hdr_new.connect_clicked(move |_| start2());
    }
    {
        let open = Rc::clone(&open_image_action);
        btn_hdr_open.connect_clicked(move |_| open());
    }
    {
        let copy = Rc::clone(&copy_image_action);
        btn_copy.connect_clicked(move |_| copy());
    }
    {
        let cfg_c = Rc::clone(&cfg);
        let quick = Rc::clone(&quick_save_action);
        let save_as = Rc::clone(&save_as_action);
        btn_save_split.connect_clicked(move |_| {
            if cfg_c.borrow().default_save_mode == SaveMode::QuickSave {
                quick();
            } else {
                save_as();
            }
        });
    }
    {
        let last_saved = Rc::clone(&last_saved);
        btn_open_folder.connect_clicked(move |_| {
            if let Some(ref path) = *last_saved.borrow() {
                open_containing_folder(path);
            }
        });
    }
    {
        let last_saved = Rc::clone(&last_saved);
        let win_c = window.clone();
        let toast_fn = Rc::clone(&show_toast);
        btn_copy_path.connect_clicked(move |_| {
            if let Some(ref path) = *last_saved.borrow() {
                WidgetExt::display(&win_c)
                    .clipboard()
                    .set_text(&path.to_string_lossy());
                toast_fn("File path copied");
            }
        });
    }
    {
        let rev = banner_revealer.clone();
        btn_close_banner.connect_clicked(move |_| rev.set_reveal_child(false));
    }

    // Bind Option Controls to Persistent Config
    {
        let cfg_c = Rc::clone(&cfg);
        let sync_s = Rc::clone(&sync_option_sensitivity);
        dd_area.connect_selected_notify(move |dd| {
            cfg_c.borrow_mut().capture_area = CaptureArea::from_index(dd.selected());
            cfg_c.borrow().save();
            sync_s();
        });
    }
    {
        let cfg_c = Rc::clone(&cfg);
        spin_delay.connect_value_changed(move |sb| {
            cfg_c.borrow_mut().delay_secs = sb.value().round().clamp(0.0, 60.0) as u32;
            cfg_c.borrow().save();
        });
    }
    macro_rules! bind_check {
        ($chk:expr, $field:ident $(, $extra:expr)?) => {{
            let cfg_c = Rc::clone(&cfg);
            $chk.connect_toggled(move |c| {
                cfg_c.borrow_mut().$field = c.is_active();
                cfg_c.borrow().save();
                $($extra();)?
            });
        }};
    }
    {
        let sync_s = Rc::clone(&sync_option_sensitivity);
        bind_check!(chk_on_click, on_click, sync_s);
    }
    bind_check!(chk_pointer, include_pointer);
    bind_check!(chk_decor, include_decorations);
    bind_check!(chk_shadow, include_shadow);
    bind_check!(chk_popup, capture_popup_only);
    bind_check!(chk_quit, quit_after_save_or_copy);
    bind_check!(chk_on_launch, capture_on_launch);

    // Wire Annotation Tools
    let all_tool_icons = vec![
        (Tool::Arrow, ico_arrow),
        (Tool::Rect, ico_rect),
        (Tool::Freehand, ico_pen),
        (Tool::Highlight, ico_hi),
        (Tool::Text, ico_text),
        (Tool::Blur, ico_blur),
        (Tool::Crop, ico_crop),
    ];
    for (btn, tool) in [
        (&btn_arrow, Tool::Arrow),
        (&btn_rect, Tool::Rect),
        (&btn_pen, Tool::Freehand),
        (&btn_hi, Tool::Highlight),
        (&btn_text, Tool::Text),
        (&btn_blur, Tool::Blur),
        (&btn_crop, Tool::Crop),
    ] {
        let active_t = Rc::clone(&active_tool);
        let ed_rc = Rc::clone(&editor_state);
        let icons_c = all_tool_icons.clone();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                active_t.set(tool);
                if let Some(ed) = ed_rc.borrow_mut().as_mut() {
                    ed.current_tool = tool;
                }
                for (t, ic) in &icons_c {
                    ic.set_active(*t == tool);
                }
            }
        });
    }

    // Inline Text Tool Popover (supports full Hebrew RTL / BiDi!)
    let text_popover = Popover::new();
    text_popover.set_parent(&canvas);
    {
        let pop = text_popover.clone();
        canvas.connect_destroy(move |_| pop.unparent());
    }
    let text_entry = Entry::builder()
        .placeholder_text("Type annotation text (Enter)...")
        .width_chars(24)
        .build();
    text_popover.set_child(Some(&text_entry));
    let pending_text_pos = Rc::new(Cell::new((0.0_f64, 0.0_f64)));

    {
        let ed_rc = Rc::clone(&editor_state);
        let pos_rc = Rc::clone(&pending_text_pos);
        let col_rc = Rc::clone(&active_color);
        let ss_rc = Rc::clone(&stroke_scale);
        let canvas_c = canvas.clone();
        let pop = text_popover.clone();
        let sync_btns = Rc::clone(&sync_editor_buttons);
        text_entry.connect_activate(move |entry| {
            let txt = entry.text().to_string();
            entry.set_text("");
            pop.popdown();
            if !txt.trim().is_empty() {
                let (ix, iy) = pos_rc.get();
                if let Some(ed) = ed_rc.borrow_mut().as_mut() {
                    ed.annotations.push(Annotation::new_text(
                        ix,
                        iy,
                        txt,
                        col_rc.get(),
                        ss_rc.get(),
                    ));
                }
                sync_btns();
                canvas_c.queue_draw();
            }
        });
    }

    // Canvas Drag Controller (Arrow, Rect, Freehand, Highlight, Blur, Crop)
    {
        let drag = GestureDrag::new();
        let drag_start = Rc::new(Cell::new((0.0_f64, 0.0_f64)));
        {
            let ed_rc = Rc::clone(&editor_state);
            let canvas_c = canvas.clone();
            let ds = Rc::clone(&drag_start);
            let active_t = Rc::clone(&active_tool);
            let col_rc = Rc::clone(&active_color);
            let ss_rc = Rc::clone(&stroke_scale);
            let pop = text_popover.clone();
            let entry = text_entry.clone();
            let pos_rc = Rc::clone(&pending_text_pos);
            drag.connect_drag_begin(move |_, sx, sy| {
                ds.set((sx, sy));
                let borrow = ed_rc.borrow();
                let Some(ed_ref) = borrow.as_ref() else {
                    return;
                };
                let (ix, iy) = ed_ref.widget_to_image(
                    sx,
                    sy,
                    canvas_c.width() as f64,
                    canvas_c.height() as f64,
                );
                drop(borrow);

                if active_t.get() == Tool::Text {
                    pos_rc.set((ix, iy));
                    pop.set_pointing_to(Some(&gdk::Rectangle::new(
                        sx.round() as i32,
                        sy.round() as i32,
                        1,
                        1,
                    )));
                    pop.popup();
                    entry.grab_focus();
                    return;
                }

                if let Some(ed) = ed_rc.borrow_mut().as_mut() {
                    ed.draft = Some(Annotation::new_shape(
                        active_t.get(),
                        ix,
                        iy,
                        col_rc.get(),
                        ss_rc.get(),
                    ));
                    canvas_c.queue_draw();
                }
            });
        }
        {
            let ed_rc = Rc::clone(&editor_state);
            let canvas_c = canvas.clone();
            let ds = Rc::clone(&drag_start);
            drag.connect_drag_update(move |_, ox, oy| {
                let (sx, sy) = ds.get();
                if let Some(ed) = ed_rc.borrow_mut().as_mut() {
                    let (ix, iy) = ed.widget_to_image(
                        sx + ox,
                        sy + oy,
                        canvas_c.width() as f64,
                        canvas_c.height() as f64,
                    );
                    if let Some(ref mut d) = ed.draft {
                        d.x2 = ix;
                        d.y2 = iy;
                        if matches!(d.tool, Tool::Freehand | Tool::Highlight) {
                            d.points.push((ix, iy));
                        }
                    }
                    canvas_c.queue_draw();
                }
            });
        }
        {
            let ed_rc = Rc::clone(&editor_state);
            let canvas_c = canvas.clone();
            let sync_btns = Rc::clone(&sync_editor_buttons);
            drag.connect_drag_end(move |_, _, _| {
                if let Some(ed) = ed_rc.borrow_mut().as_mut() {
                    if let Some(draft) = ed.draft.take() {
                        match draft.tool {
                            Tool::Crop => {
                                let _ = ed.apply_crop(draft.x1, draft.y1, draft.x2, draft.y2);
                            }
                            Tool::Freehand | Tool::Highlight => {
                                if draft.points.len() >= 2 {
                                    ed.annotations.push(draft);
                                }
                            }
                            Tool::Text => {}
                            _ => {
                                if (draft.x2 - draft.x1).hypot(draft.y2 - draft.y1) >= 4.0 {
                                    ed.annotations.push(draft);
                                }
                            }
                        }
                    }
                }
                sync_btns();
                canvas_c.queue_draw();
            });
        }
        canvas.add_controller(drag);
    }

    // Undo & Clear
    let undo_action: Rc<dyn Fn()> = {
        let ed_rc = Rc::clone(&editor_state);
        let canvas_c = canvas.clone();
        let sync_btns = Rc::clone(&sync_editor_buttons);
        Rc::new(move || {
            if let Some(ed) = ed_rc.borrow_mut().as_mut() {
                if ed.undo() {
                    canvas_c.queue_draw();
                }
            }
            sync_btns();
        })
    };
    {
        let u = Rc::clone(&undo_action);
        btn_undo.connect_clicked(move |_| u());
    }
    {
        let ed_rc = Rc::clone(&editor_state);
        let canvas_c = canvas.clone();
        let sync_btns = Rc::clone(&sync_editor_buttons);
        btn_clear.connect_clicked(move |_| {
            if let Some(ed) = ed_rc.borrow_mut().as_mut() {
                ed.clear_annotations();
                canvas_c.queue_draw();
            }
            sync_btns();
        });
    }

    // Theme Switcher
    let apply_theme: Rc<dyn Fn(ThemeMode)> = {
        let cfg = Rc::clone(&cfg);
        let css = css_provider.clone();
        let active_th = Rc::clone(&active_theme);
        let icons = Rc::clone(&theme_icons);
        let canvas = canvas.clone();
        Rc::new(move |mode: ThemeMode| {
            let th = Theme::get(mode);
            th.apply_adwaita();
            css.load_from_string(&th.to_gtk_css());
            *active_th.borrow_mut() = th.clone();
            cfg.borrow_mut().theme = mode;
            cfg.borrow().save();
            for ic in icons.borrow().iter() {
                ic.set_theme(&th);
            }
            canvas.queue_draw();
        })
    };

    // Register App Actions
    let reg = |name: &str, cb: Box<dyn Fn() + 'static>| {
        let act = gio::SimpleAction::new(name, None);
        act.connect_activate(move |_, _| cb());
        app.add_action(&act);
    };
    {
        let f = Rc::clone(&start_capture_action);
        reg("new_capture", Box::new(move || f()));
    }
    {
        let f = Rc::clone(&open_image_action);
        reg("open_image", Box::new(move || f()));
    }
    {
        let f = Rc::clone(&quick_save_action);
        reg("quick_save", Box::new(move || f()));
    }
    {
        let f = Rc::clone(&save_as_action);
        reg("save_as", Box::new(move || f()));
    }
    {
        let f = Rc::clone(&copy_image_action);
        reg("copy_image", Box::new(move || f()));
    }
    {
        let f = Rc::clone(&choose_save_dir_action);
        reg("choose_save_dir", Box::new(move || f()));
    }
    {
        let w = window.clone();
        reg("quit", Box::new(move || w.close()));
    }

    // Parameterized actions: set_area & set_format
    {
        let act = gio::SimpleAction::new("set_area", Some(glib::VariantTy::STRING));
        let dd = dd_area.clone();
        act.connect_activate(move |_, param| {
            if let Some(s) = param.and_then(|v| v.get::<String>()) {
                if let Ok(idx) = s.parse::<u32>() {
                    dd.set_selected(idx.min(4));
                }
            }
        });
        app.add_action(&act);
    }
    {
        let act = gio::SimpleAction::new("set_format", Some(glib::VariantTy::STRING));
        let cfg_c = Rc::clone(&cfg);
        let toast_fn = Rc::clone(&show_toast);
        act.connect_activate(move |_, param| {
            if let Some(s) = param.and_then(|v| v.get::<String>()) {
                let fmt = match s.as_str() {
                    "jpg" => SaveFormat::Jpeg,
                    "webp" => SaveFormat::Webp,
                    _ => SaveFormat::Png,
                };
                cfg_c.borrow_mut().default_format = fmt;
                cfg_c.borrow().save();
                toast_fn(&format!("Default format set to {}", fmt.label()));
            }
        });
        app.add_action(&act);
    }
    for (id, mode) in [
        ("theme_frost", ThemeMode::FrostLight),
        ("theme_elegance", ThemeMode::DarkElegance),
        ("theme_mocha", ThemeMode::CatppuccinMocha),
        ("theme_sepia", ThemeMode::WarmSepia),
        ("theme_tokyo", ThemeMode::TokyoNight),
        ("theme_nord", ThemeMode::Nord),
    ] {
        let f = Rc::clone(&apply_theme);
        reg(id, Box::new(move || f(mode)));
    }
    {
        let win_c = window.clone();
        reg(
            "about",
            Box::new(move || {
                let dlg = adw::AboutDialog::builder()
                    .application_name("QuickShot Studio")
                    .application_icon(APP_ID)
                    .version("2.5.0 (libadwaita • Spectacle Parity)")
                    .developer_name("Shay Kadosh")
                    .copyright("© 2026 Shay Kadosh. All Rights Reserved.")
                    .license_type(gtk::License::MitX11)
                    .comments(
                        "• All 5 Spectacle capture modes (Full Screen, Current Screen, Region, Active Window, Under Cursor)\n\
                         • Interactive fullscreen region selector with 8 resize handles & arrow-key nudging\n\
                         • Delay countdown with progress bar + Cancel & On Click mode\n\
                         • Cairo + PangoCairo annotation studio: Arrow, Rect, Pen, Highlight, Hebrew RTL Text, Blur & Crop\n\
                         • Multi-format export (PNG, JPEG, WebP) + Open Containing Folder banner",
                    )
                    .build();
                dlg.present(Some(&win_c));
            }),
        );
    }

    // Keyboard Shortcuts (English + Hebrew Layout Safe!)
    {
        let kc = EventControllerKey::new();
        let start_cap = Rc::clone(&start_capture_action);
        let cancel_cap = Rc::clone(&cancel_active_capture);
        let active_cap = Rc::clone(&active_capture);
        let open_img = Rc::clone(&open_image_action);
        let quick_save = Rc::clone(&quick_save_action);
        let save_as = Rc::clone(&save_as_action);
        let copy_img = Rc::clone(&copy_image_action);
        let undo_fn = Rc::clone(&undo_action);
        let ed_rc = Rc::clone(&editor_state);
        let canvas_c = canvas.clone();
        let win_c = window.clone();
        let text_entry_c = text_entry.clone();

        kc.connect_key_pressed(move |_, key, _, mods| {
            if text_entry_c.has_focus() {
                return glib::Propagation::Proceed;
            }
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            let ch = key.to_unicode();

            if ctrl && matches!(ch, Some('n' | 'N' | 'מ')) {
                start_cap();
                return glib::Propagation::Stop;
            }
            if ctrl && matches!(ch, Some('o' | 'O' | 'ם')) {
                open_img();
                return glib::Propagation::Stop;
            }
            if ctrl && matches!(ch, Some('s' | 'S' | 'ד')) {
                if shift {
                    save_as();
                } else {
                    quick_save();
                }
                return glib::Propagation::Stop;
            }
            if ctrl && matches!(ch, Some('c' | 'C' | 'ב')) {
                copy_img();
                return glib::Propagation::Stop;
            }
            if ctrl && matches!(ch, Some('z' | 'Z' | 'ז')) {
                undo_fn();
                return glib::Propagation::Stop;
            }
            if ctrl && matches!(ch, Some('q' | 'Q' | '/')) {
                win_c.close();
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::Escape {
                if active_cap.borrow().is_some() {
                    cancel_cap();
                    return glib::Propagation::Stop;
                }
                let cleared_draft = ed_rc
                    .borrow_mut()
                    .as_mut()
                    .and_then(|ed| ed.draft.take())
                    .is_some();
                if cleared_draft {
                    canvas_c.queue_draw();
                } else {
                    win_c.close();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(kc);
    }

    // Temp cleanup on close
    {
        let last_temp = Rc::clone(&last_temp);
        let active_cap = Rc::clone(&active_capture);
        window.connect_close_request(move |_| {
            if let Some(mut ac) = active_cap.borrow_mut().take() {
                ac.cancel.store(true, Ordering::Release);
                if let Some(src) = ac.countdown_source.take() {
                    src.remove();
                }
            }
            if let Some(path) = last_temp.borrow_mut().take() {
                cleanup_temp_file(&path);
            }
            glib::Propagation::Proceed
        });
    }

    // Exact Spectacle startup capture: grab full desktop BEFORE displaying window!
    if loaded_cfg.capture_on_launch && !skip_startup_capture {
        let opts = CaptureOptions {
            area: CaptureArea::FullScreen,
            on_click: false,
            include_pointer: loaded_cfg.include_pointer,
            include_decorations: true,
            include_shadow: true,
            capture_popup_only: false,
        };
        let (init_tx, init_rx) = mpsc::channel::<anyhow::Result<PathBuf>>();
        let cancel = Arc::new(AtomicBool::new(false));
        let hold_guard = RefCell::new(Some(app.hold()));
        spawn_capture(opts, cancel, init_tx);

        let load_img = Rc::clone(&load_image_path);
        let win_c = window.clone();
        let toast_fn = Rc::clone(&show_toast);
        glib::timeout_add_local(Duration::from_millis(35), move || match init_rx.try_recv() {
            Ok(Ok(path)) => {
                load_img(path, None, true);
                win_c.present();
                let _ = hold_guard.borrow_mut().take();
                glib::ControlFlow::Break
            }
            Ok(Err(err)) => {
                win_c.present();
                toast_fn(&format!("Startup capture skipped: {err}"));
                let _ = hold_guard.borrow_mut().take();
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => {
                win_c.present();
                let _ = hold_guard.borrow_mut().take();
                glib::ControlFlow::Break
            }
        });
    } else {
        window.present();
    }
}

fn main() {
    mem_opt::configure_allocator();
    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "cairo");
    }

    let skip_startup_capture = std::env::args()
        .skip(1)
        .any(|a| a == "--launch-only" || a == "-l");

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(move |app| build_ui(app, skip_startup_capture));
    let empty: [&str; 0] = [];
    app.run_with_args(&empty);
}
