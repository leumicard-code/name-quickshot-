// ============================================================================
// capture.rs — Spectacle-Class Capture Backend + Pure GIO XDG Portal Fallback
// (Zero Tokio, Zero ashpd — minimal binary & low RAM)
// ============================================================================

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use gtk::gio;
use gtk::gio::prelude::FileExt;
use gtk::glib;
use gtk::glib::prelude::*;

use crate::config::{CaptureArea, SaveFormat};

#[derive(Clone, Copy, Debug)]
pub struct CaptureOptions {
    pub area: CaptureArea,
    pub on_click: bool,
    pub include_pointer: bool,
    pub include_decorations: bool,
    pub include_shadow: bool,
    pub capture_popup_only: bool,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self {
            area: CaptureArea::FullScreen,
            on_click: false,
            include_pointer: true,
            include_decorations: true,
            include_shadow: true,
            capture_popup_only: false,
        }
    }
}

pub fn capture_temp_dir() -> PathBuf {
    if Path::new("/.flatpak-info").exists() {
        dirs::home_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join(".cache")
            .join("quickshot")
            .join("tmp")
    } else {
        std::env::temp_dir()
    }
}

pub fn temp_output_path() -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = capture_temp_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("quickshot_{ts}.png"))
}

pub fn default_screenshot_filename(format: SaveFormat) -> String {
    let stamp = glib::DateTime::now_local()
        .and_then(|dt| dt.format("%Y%m%d_%H%M%S"))
        .map(|s| s.to_string())
        .unwrap_or_else(|_| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs().to_string())
                .unwrap_or_else(|_| "0".to_string())
        });
    format!("Screenshot_{stamp}.{}", format.extension())
}

/// Maps `CaptureOptions` to exact KDE Spectacle CLI flags.
/// For `RectangularRegion`, captures the full screen cleanly so QuickShot's
/// native interactive region overlay handles drawing, move, resize & keyboard tuning.
pub fn build_spectacle_args(opts: &CaptureOptions, output_path: &Path) -> Vec<String> {
    let mut args = vec!["-b".to_string(), "-n".to_string()];

    let mode_flag = match opts.area {
        CaptureArea::FullScreen | CaptureArea::RectangularRegion => "-f",
        CaptureArea::CurrentScreen => "-m",
        CaptureArea::ActiveWindow => "-a",
        CaptureArea::WindowUnderCursor => {
            if opts.capture_popup_only {
                "-t"
            } else {
                "-u"
            }
        }
    };
    args.push(mode_flag.to_string());

    if opts.include_pointer {
        args.push("-p".to_string());
    }
    if opts.area.is_window_mode() {
        if !opts.include_decorations {
            args.push("-e".to_string());
        }
        if !opts.include_shadow {
            args.push("-S".to_string());
        }
    }
    if opts.on_click && opts.area != CaptureArea::RectangularRegion {
        args.push("-w".to_string());
    }

    args.push("-o".to_string());
    args.push(output_path.to_string_lossy().to_string());
    args
}

pub fn spawn_capture(
    opts: CaptureOptions,
    cancel: Arc<AtomicBool>,
    tx: mpsc::Sender<Result<PathBuf>>,
) {
    std::thread::spawn(move || {
        let res = match capture_with_spectacle(&opts, &cancel) {
            Ok(Some(path)) => Ok(path),
            Ok(None) => capture_with_portal(&opts, &cancel),
            Err(err) => Err(err),
        };
        let _ = tx.send(res);
    });
}

fn capture_with_spectacle(opts: &CaptureOptions, cancel: &AtomicBool) -> Result<Option<PathBuf>> {
    let output_path = temp_output_path();
    let args = build_spectacle_args(opts, &output_path);
    let in_flatpak = Path::new("/.flatpak-info").exists();

    let mut cmd = if in_flatpak {
        let mut c = Command::new("flatpak-spawn");
        c.args(["--host", "spectacle"]).args(&args);
        c
    } else {
        let mut c = Command::new("spectacle");
        c.args(&args);
        c
    };

    let mut child = match cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err).context("Failed to launch spectacle"),
    };

    loop {
        if cancel.load(Ordering::Acquire) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&output_path);
            bail!("Capture cancelled");
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() && in_flatpak && status.code() == Some(127) {
                    let _ = std::fs::remove_file(&output_path);
                    return Ok(None);
                }
                if status.success() {
                    // Spectacle 6.x may exit slightly before its D-Bus helper finishes flushing
                    let deadline = std::time::Instant::now() + Duration::from_secs(3);
                    let mut last_size: Option<u64> = None;
                    while std::time::Instant::now() < deadline {
                        if cancel.load(Ordering::Acquire) {
                            let _ = std::fs::remove_file(&output_path);
                            bail!("Capture cancelled");
                        }
                        if let Ok(meta) = std::fs::metadata(&output_path) {
                            let len = meta.len();
                            if len > 0 {
                                if last_size == Some(len) {
                                    return Ok(Some(output_path));
                                }
                                last_size = Some(len);
                            }
                        }
                        std::thread::sleep(Duration::from_millis(35));
                    }
                    if last_size.unwrap_or(0) > 0 {
                        return Ok(Some(output_path));
                    }
                }
                let _ = std::fs::remove_file(&output_path);
                bail!("Capture cancelled");
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(err) => {
                let _ = std::fs::remove_file(&output_path);
                return Err(err).context("Error waiting for spectacle");
            }
        }
    }
}

fn capture_with_portal(_opts: &CaptureOptions, cancel: &Arc<AtomicBool>) -> Result<PathBuf> {
    let ctx = glib::MainContext::new();
    let _guard = ctx
        .acquire()
        .map_err(|_| anyhow!("Failed to acquire worker GLib MainContext"))?;

    let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .context("Failed to connect to session D-Bus for XDG Screenshot Portal")?;

    let token = format!(
        "quickshot_{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1)
    );
    let sender = conn
        .unique_name()
        .map(|s| s.trim_start_matches(':').replace('.', "_"))
        .unwrap_or_else(|| "app".to_string());
    let expected_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");

    let main_loop = glib::MainLoop::new(Some(&ctx), false);
    let outcome: Arc<std::sync::Mutex<Option<Result<PathBuf>>>> =
        Arc::new(std::sync::Mutex::new(None));

    let _sub = {
        let loop_cb = main_loop.clone();
        let outcome_cb = Arc::clone(&outcome);
        conn.subscribe_to_signal(
            Some("org.freedesktop.portal.Desktop"),
            Some("org.freedesktop.portal.Request"),
            Some("Response"),
            Some(&expected_path),
            None,
            gio::DBusSignalFlags::NONE,
            move |sig| {
                let code = sig.parameters.child_value(0).get::<u32>().unwrap_or(1);
                let res = if code == 0 {
                    let results = sig.parameters.child_value(1);
                    let dict = glib::VariantDict::new(Some(&results));
                    match dict.lookup::<String>("uri") {
                        Ok(Some(uri)) => gio::File::for_uri(&uri)
                            .path()
                            .ok_or_else(|| anyhow!("Portal returned non-local URI: {uri}")),
                        _ => Err(anyhow!("Portal response missing URI")),
                    }
                } else {
                    Err(anyhow!("Capture cancelled"))
                };
                if let Ok(mut g) = outcome_cb.lock() {
                    *g = Some(res);
                }
                loop_cb.quit();
            },
        )
    };

    let options = glib::VariantDict::new(None);
    options.insert("handle_token", token.as_str());
    options.insert("modal", true);
    options.insert("interactive", false);
    let call_params = glib::Variant::tuple_from_iter(["".to_variant(), options.end()]);

    let call_res = conn.call_sync(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Screenshot",
        "Screenshot",
        Some(&call_params),
        None,
        gio::DBusCallFlags::NONE,
        15_000,
        gio::Cancellable::NONE,
    );

    if let Err(err) = call_res {
        return Err(err).context("Failed to call XDG Screenshot Portal");
    }

    let cancel_source = {
        let cancel_c = Arc::clone(cancel);
        let loop_c = main_loop.clone();
        let outcome_c = Arc::clone(&outcome);
        let src = glib::timeout_source_new(
            Duration::from_millis(200),
            None,
            glib::Priority::DEFAULT,
            move || {
                if cancel_c.load(Ordering::Acquire) {
                    if let Ok(mut g) = outcome_c.lock() {
                        *g = Some(Err(anyhow!("Capture cancelled")));
                    }
                    loop_c.quit();
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            },
        );
        src.attach(Some(&ctx));
        src
    };

    main_loop.run();
    cancel_source.destroy();

    outcome
        .lock()
        .ok()
        .and_then(|mut g| g.take())
        .unwrap_or_else(|| Err(anyhow!("Capture cancelled")))
}

/// Opens the containing folder and selects `file_path` using `FileManager1`,
/// falling back cleanly to `xdg-open <parent_dir>`.
pub fn open_containing_folder(file_path: &Path) {
    let uri = glib::filename_to_uri(file_path, None).ok();
    if let (Some(uri), Ok(conn)) = (
        uri,
        gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE),
    ) {
        let params =
            glib::Variant::tuple_from_iter([vec![uri.as_str()].to_variant(), "".to_variant()]);
        if conn
            .call_sync(
                Some("org.freedesktop.FileManager1"),
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1",
                "ShowItems",
                Some(&params),
                None,
                gio::DBusCallFlags::NONE,
                3_000,
                gio::Cancellable::NONE,
            )
            .is_ok()
        {
            return;
        }
    }

    if let Some(parent) = file_path.parent() {
        let _ = Command::new("xdg-open").arg(parent).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectacle_args_cover_all_five_modes_and_options() {
        let out = Path::new("/tmp/test_shot.png");

        let full = build_spectacle_args(&CaptureOptions::default(), out);
        assert!(full.contains(&"-f".to_string()));
        assert!(full.contains(&"-p".to_string()));
        assert!(!full.contains(&"-e".to_string()));

        let region = build_spectacle_args(
            &CaptureOptions {
                area: CaptureArea::RectangularRegion,
                on_click: true, // must be suppressed for region overlay pre-capture
                ..Default::default()
            },
            out,
        );
        assert!(region.contains(&"-f".to_string()));
        assert!(!region.contains(&"-w".to_string()));

        let cur_scr = build_spectacle_args(
            &CaptureOptions {
                area: CaptureArea::CurrentScreen,
                include_pointer: false,
                on_click: true,
                ..Default::default()
            },
            out,
        );
        assert!(cur_scr.contains(&"-m".to_string()));
        assert!(cur_scr.contains(&"-w".to_string()));
        assert!(!cur_scr.contains(&"-p".to_string()));

        let active_win = build_spectacle_args(
            &CaptureOptions {
                area: CaptureArea::ActiveWindow,
                include_decorations: false,
                include_shadow: false,
                ..Default::default()
            },
            out,
        );
        assert!(active_win.contains(&"-a".to_string()));
        assert!(active_win.contains(&"-e".to_string()));
        assert!(active_win.contains(&"-S".to_string()));

        let popup = build_spectacle_args(
            &CaptureOptions {
                area: CaptureArea::WindowUnderCursor,
                capture_popup_only: true,
                ..Default::default()
            },
            out,
        );
        assert!(popup.contains(&"-t".to_string()));

        let parent_win = build_spectacle_args(
            &CaptureOptions {
                area: CaptureArea::WindowUnderCursor,
                capture_popup_only: false,
                ..Default::default()
            },
            out,
        );
        assert!(parent_win.contains(&"-u".to_string()));
    }
}
