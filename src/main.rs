mod app;
mod icons;
mod login;
mod platform;
mod settings;
mod store;

use arboard::{Clipboard, ImageData};
use eframe::egui;
use std::{io::Cursor, path::PathBuf, sync::Arc, thread, time::Duration};
use store::Store;

pub fn db_path() -> PathBuf {
    settings::data_dir().join("history.db")
}

fn encode_png(img: &ImageData) -> Option<Vec<u8>> {
    let buf = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.to_vec())?;
    let mut out = Vec::new();
    buf.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
    Some(out)
}

// Poll the system clipboard and store new content (arboard has no change-count API).
fn spawn_watcher(path: PathBuf, ctx: egui::Context) {
    thread::spawn(move || {
        let store = Store::open(&path).expect("open db");
        let Ok(mut cb) = Clipboard::new() else { return };
        let mut last = String::new();
        loop {
            thread::sleep(Duration::from_millis(400));
            if let Ok(t) = cb.get_text() {
                let h = format!("t{:x}", md5::compute(&t));
                if h == last {
                    continue;
                }
                last = h;
                let _ = store.add_text(&t);
            } else if let Ok(img) = cb.get_image() {
                let h = format!("i{:x}", md5::compute(&img.bytes));
                if h == last {
                    continue;
                }
                last = h;
                if let Some(png) = encode_png(&img) {
                    let _ = store.add_image(&png);
                }
            } else {
                continue;
            }
            let _ = store.trim(app::HISTORY_LIMIT);
            ctx.request_repaint();
        }
    });
}

/// `ONECLIP_DEMO=1` fills an empty history with sample items (for screenshots / UI work).
fn seed_demo(store: &Store) {
    if store.count().unwrap_or(0) > 0 {
        return;
    }
    let now = store::now_ms();
    let min = 60_000;
    let samples: &[(&str, i64)] = &[
        ("A Rust rewrite with a few UI fixes:\n- grouped by day\n- keyboard first", 26 * 60 * min),
        ("https://github.com/tauri-apps/tray-icon", 25 * 60 * min),
        ("sm-next-navigation-1.0.0.zip now contains the readme and the license file", 23 * min),
        ("Create the plugin in such a way that it integrates with Bricks Builder", 23 * min),
        ("If you'd rather keep the plugin download on your own site, use a release zip", 22 * min),
        ("Additional Information", 12 * min),
        ("I checked my plugin using the Plugin Check tool and fixed every warning.", 11 * min),
        ("SM Next Navigation", 10 * min),
        ("SM Next Navigation is a lightweight plugin for instant page loads.", 10 * min - 20_000),
        ("SM Next Navigation is a small, lightweight plugin that makes WordPress feel like an app.", 9 * min),
        ("আমি কাল ক্লায়েন্টকে আপডেট পাঠাব", 4 * min),
        ("app for apple silicon", 5_000),
    ];
    for (text, ago) in samples {
        let _ = store.add_text(text);
        let _ = store.debug_set_time(text, now - ago);
    }
    // A generated gradient image.
    let (w, h) = (320u32, 200u32);
    let img = image::RgbaImage::from_fn(w, h, |x, y| {
        image::Rgba([(90 + x * 120 / w) as u8, (110 + y * 60 / h) as u8, 240, 255])
    });
    let mut png = Vec::new();
    let _ = img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png);
    let _ = store.add_image(&png);
    let _ = store.debug_set_latest_time(now - 2 * min);
    if let Ok(items) = store.page("SM Next Navigation", store::Filter::All, 0, 1) {
        let _ = store.set_star(items[0].id, true);
    }
    // ONECLIP_DEMO=2000 → also add that many older items, to test scrolling.
    let extra: i64 = std::env::var("ONECLIP_DEMO").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    for i in 0..extra {
        let t = format!("Older clipboard entry #{} — lorem ipsum dolor sit amet", extra - i);
        let _ = store.add_text(&t);
        let _ = store.debug_set_time(&t, now - 3 * 3_600_000 - i * 17 * min);
    }
}

fn main() -> eframe::Result<()> {
    // Only one OneClip at a time (e.g. started at login and again by hand).
    let lock = std::fs::File::create(settings::data_dir().join("oneclip.lock")).ok();
    if let Some(f) = &lock {
        if let Err(std::fs::TryLockError::WouldBlock) = f.try_lock() {
            return Ok(());
        }
    }

    let path = db_path();
    let store = Store::open(&path).expect("open db");
    if std::env::var_os("ONECLIP_DEMO").is_some() {
        seed_demo(&store);
    }

    let shared = Arc::new(platform::Shared::default());
    shared.auto_paste.store(settings::load_auto_paste(), std::sync::atomic::Ordering::SeqCst);
    shared.launch_at_login.store(login::sync_at_startup(), std::sync::atomic::Ordering::SeqCst);

    let vp = egui::ViewportBuilder::default()
        .with_title(platform::WINDOW_TITLE)
        .with_inner_size(app::WINDOW_SIZE)
        .with_resizable(false)
        .with_always_on_top()
        .with_minimize_button(false)
        .with_maximize_button(false);
    // macOS: a rounded, shadowed panel with no title bar or traffic lights.
    #[cfg(target_os = "macos")]
    let vp = vp
        .with_titlebar_shown(false)
        .with_title_shown(false)
        .with_titlebar_buttons_shown(false)
        .with_fullsize_content_view(true);
    #[cfg(not(target_os = "macos"))]
    let vp = vp.with_decorations(false);

    let opts = eframe::NativeOptions { viewport: vp, ..Default::default() };
    let result = eframe::run_native(
        platform::WINDOW_TITLE,
        opts,
        Box::new(move |cc| {
            if let Ok(t) = std::env::var("ONECLIP_THEME") {
                cc.egui_ctx.set_theme(if t == "light" { egui::Theme::Light } else { egui::Theme::Dark });
            }
            spawn_watcher(path, cc.egui_ctx.clone());
            Ok(Box::new(app::App::new(cc, store, shared)))
        }),
    );
    drop(lock);
    result
}
