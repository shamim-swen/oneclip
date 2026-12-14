//! Native glue: menu bar icon, global hotkey, popup show/hide and auto-paste.
//! Everything macOS-specific lives in `mac`; other platforms get a plain window (dev preview).

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};

pub const WINDOW_TITLE: &str = "OneClip";

/// State shared between the native event handlers and the UI.
#[derive(Default)]
pub struct Shared {
    pub visible: AtomicBool,
    /// Bumped every time the popup opens, so the UI can reset itself.
    pub open_seq: AtomicU64,
    /// When the popup was last hidden / shown (unix millis).
    pub last_hide: AtomicI64,
    pub last_show: AtomicI64,
    pub auto_paste: AtomicBool,
    pub launch_at_login: AtomicBool,
}

impl Shared {
    pub fn mark_shown(&self) {
        self.visible.store(true, Ordering::SeqCst);
        self.open_seq.fetch_add(1, Ordering::SeqCst);
        self.last_show.store(crate::store::now_ms(), Ordering::SeqCst);
    }
    pub fn mark_hidden(&self) {
        self.visible.store(false, Ordering::SeqCst);
        self.last_hide.store(crate::store::now_ms(), Ordering::SeqCst);
    }
}

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub enum Anchor {
    /// Drop down from the menu bar icon.
    MenuBar,
    /// Open next to the mouse pointer (hotkey).
    Cursor,
}

pub use imp::*;

#[cfg(target_os = "macos")]
mod imp {
    use super::{Anchor, Shared, WINDOW_TITLE};
    use eframe::egui;
    use global_hotkey::{
        hotkey::{Code, HotKey, Modifiers},
        GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    };
    use objc2::{rc::Retained, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSEvent, NSScreen, NSWindow, NSWindowCollectionBehavior};
    use objc2_foundation::{NSPoint, NSRect};
    use std::{
        ffi::c_void,
        sync::{atomic::Ordering, Arc},
        thread,
        time::Duration,
    };
    use tray_icon::{
        menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    const TRAY_PNG: &[u8] = include_bytes!("../assets/tray.png");

    /// Keeps native objects alive for the lifetime of the app.
    pub struct Platform {
        _tray: TrayIcon,
        _hotkey: GlobalHotKeyManager,
        auto_paste_item: CheckMenuItem,
        login_item: CheckMenuItem,
    }

    impl Platform {
        /// Keep the menu bar checkboxes in sync with the in-app settings.
        pub fn set_auto_paste(&self, on: bool) {
            self.auto_paste_item.set_checked(on);
        }
        pub fn set_launch_at_login(&self, on: bool) {
            self.login_item.set_checked(on);
        }
    }

    fn tray_icon() -> Icon {
        let img = image::load_from_memory(TRAY_PNG).expect("tray png").to_rgba8();
        let (w, h) = img.dimensions();
        Icon::from_rgba(img.into_raw(), w, h).expect("icon")
    }

    fn popup_window(mtm: MainThreadMarker) -> Option<Retained<NSWindow>> {
        let app = NSApplication::sharedApplication(mtm);
        app.windows().to_vec().into_iter().find(|w| w.title().to_string() == WINDOW_TITLE)
    }

    fn contains(r: NSRect, p: NSPoint) -> bool {
        p.x >= r.origin.x && p.x <= r.origin.x + r.size.width && p.y >= r.origin.y && p.y <= r.origin.y + r.size.height
    }

    /// Move the popup under the menu bar icon or next to the cursor (AppKit coords, y up).
    fn place(w: &NSWindow, anchor: Anchor, mtm: MainThreadMarker) {
        let mouse = NSEvent::mouseLocation();
        let screens = NSScreen::screens(mtm).to_vec();
        let screen = screens.into_iter().find(|s| contains(s.frame(), mouse)).or_else(|| NSScreen::mainScreen(mtm));
        let Some(screen) = screen else { return };
        let vf = screen.visibleFrame();
        let size = w.frame().size;
        let (x, top) = match anchor {
            Anchor::MenuBar => (mouse.x - size.width / 2.0, vf.origin.y + vf.size.height - 6.0),
            Anchor::Cursor => (mouse.x - 30.0, mouse.y - 10.0),
        };
        let margin = 8.0;
        let x = x.clamp(vf.origin.x + margin, (vf.origin.x + vf.size.width - size.width - margin).max(vf.origin.x));
        let top = top.clamp(vf.origin.y + size.height + margin, vf.origin.y + vf.size.height - 4.0);
        w.setFrameTopLeftPoint(NSPoint::new(x, top));
    }

    /// Show the popup and give it keyboard focus. Must run on the main thread.
    pub fn show(ctx: &egui::Context, shared: &Shared, anchor: Anchor) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let app = NSApplication::sharedApplication(mtm);
        let win = popup_window(mtm);
        if let Some(w) = &win {
            // Follow the user to whatever Space / full-screen app is active.
            w.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary,
            );
            place(w, anchor, mtm);
        }
        app.unhide(None);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        if let Some(w) = &win {
            w.makeKeyAndOrderFront(None);
        }
        shared.mark_shown();
        ctx.request_repaint();
    }

    /// Hide the popup. Hiding the whole app hands focus back to the app you were in.
    pub fn hide(shared: &Shared) {
        shared.mark_hidden();
        if let Some(mtm) = MainThreadMarker::new() {
            NSApplication::sharedApplication(mtm).hide(None);
        }
    }

    pub fn is_active() -> bool {
        MainThreadMarker::new().is_some_and(|mtm| NSApplication::sharedApplication(mtm).isActive())
    }

    fn toggle(ctx: &egui::Context, shared: &Shared, anchor: Anchor) {
        if shared.visible.load(Ordering::SeqCst) && is_active() {
            hide(shared);
        } else if crate::store::now_ms() - shared.last_hide.load(Ordering::SeqCst) > 300 {
            // (A click on the icon can first blur-close the popup; don't reopen it straight away.)
            show(ctx, shared, anchor);
        }
    }

    // ---- Auto-paste (needs Accessibility permission) ----

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventCreateKeyboardEvent(source: *const c_void, keycode: u16, keydown: bool) -> *mut c_void;
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
        fn CGEventPost(tap: u32, event: *mut c_void);
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    pub fn accessibility_trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    pub fn open_accessibility_settings() {
        let _ = std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .spawn();
    }

    /// Hide, wait for the previous app to get focus back, then send ⌘V to it.
    pub fn hide_and_paste(shared: &Shared) {
        hide(shared);
        thread::spawn(|| {
            thread::sleep(Duration::from_millis(180));
            const KEY_V: u16 = 9;
            const FLAG_CMD: u64 = 0x0010_0000;
            const HID_TAP: u32 = 0;
            unsafe {
                for down in [true, false] {
                    let ev = CGEventCreateKeyboardEvent(std::ptr::null(), KEY_V, down);
                    if ev.is_null() {
                        return;
                    }
                    CGEventSetFlags(ev, FLAG_CMD);
                    CGEventPost(HID_TAP, ev);
                    CFRelease(ev);
                }
            }
        });
    }

    pub fn quit() -> ! {
        std::process::exit(0)
    }

    pub fn setup(ctx: &egui::Context, shared: Arc<Shared>) -> Platform {
        // Global hotkey: ⌘⇧V opens the popup next to the mouse pointer.
        let hotkey = GlobalHotKeyManager::new().expect("hotkey manager");
        let _ = hotkey.register(HotKey::new(Some(Modifiers::META | Modifiers::SHIFT), Code::KeyV));
        {
            let (ctx, shared) = (ctx.clone(), shared.clone());
            // AppKit delivers these on the main thread, so we can touch windows directly.
            GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
                if ev.state == HotKeyState::Pressed {
                    toggle(&ctx, &shared, Anchor::Cursor);
                }
            }));
        }

        // Right-click menu.
        let open = MenuItem::new("Open OneClip  (⌘⇧V)", true, None);
        let auto_paste =
            CheckMenuItem::new("Paste automatically", true, shared.auto_paste.load(Ordering::SeqCst), None);
        let login =
            CheckMenuItem::new("Open at login", true, shared.launch_at_login.load(Ordering::SeqCst), None);
        let clear = MenuItem::new("Clear history (keeps starred)", true, None);
        let quit_item = MenuItem::new("Quit OneClip", true, None);
        let menu = Menu::new();
        let _ = menu.append_items(&[
            &open,
            &PredefinedMenuItem::separator(),
            &auto_paste,
            &login,
            &clear,
            &PredefinedMenuItem::separator(),
            &quit_item,
        ]);
        {
            let (ctx, shared) = (ctx.clone(), shared.clone());
            let ids = (open.id().clone(), auto_paste.id().clone(), clear.id().clone(), quit_item.id().clone());
            let login_id = login.id().clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |ev: MenuEvent| {
                if ev.id == ids.0 {
                    show(&ctx, &shared, Anchor::MenuBar);
                } else if ev.id == ids.1 {
                    let on = !shared.auto_paste.load(Ordering::SeqCst);
                    shared.auto_paste.store(on, Ordering::SeqCst);
                    crate::settings::save_auto_paste(on);
                    if on && !accessibility_trusted() {
                        open_accessibility_settings();
                    }
                    ctx.request_repaint();
                } else if ev.id == ids.2 {
                    if let Ok(store) = crate::store::Store::open(&crate::db_path()) {
                        let _ = store.clear();
                    }
                    ctx.request_repaint();
                } else if ev.id == ids.3 {
                    quit();
                } else if ev.id == login_id {
                    let on = !shared.launch_at_login.load(Ordering::SeqCst);
                    shared.launch_at_login.store(on, Ordering::SeqCst);
                    crate::settings::save_launch_at_login(on);
                    crate::login::set_enabled(on);
                    ctx.request_repaint();
                }
            })));
        }

        // Menu bar icon: left click toggles the popup, right click shows the menu.
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_menu_on_right_click(true)
            .with_tooltip("OneClip — clipboard history")
            .with_icon(tray_icon())
            .with_icon_as_template(true) // macOS draws it white on dark menu bars, black on light ones
            .build()
            .expect("tray");
        {
            let (ctx, shared) = (ctx.clone(), shared.clone());
            TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Down, .. } = ev {
                    toggle(&ctx, &shared, Anchor::MenuBar);
                }
            }));
        }

        Platform { _tray: tray, _hotkey: hotkey, auto_paste_item: auto_paste, login_item: login }
    }
}

/// Dev preview on non-macOS: the popup is just an ordinary window.
#[cfg(not(target_os = "macos"))]
#[allow(dead_code)]
mod imp {
    use super::{Anchor, Shared};
    use eframe::egui;
    use std::sync::Arc;

    pub struct Platform;
    impl Platform {
        pub fn set_auto_paste(&self, _on: bool) {}
        pub fn set_launch_at_login(&self, _on: bool) {}
    }
    pub fn setup(_ctx: &egui::Context, shared: Arc<Shared>) -> Platform {
        shared.mark_shown();
        Platform
    }
    pub fn show(ctx: &egui::Context, shared: &Shared, _anchor: Anchor) {
        shared.mark_shown();
        ctx.request_repaint();
    }
    pub fn hide(shared: &Shared) {
        // Keep the preview window on screen.
        let _ = shared;
    }
    pub fn hide_and_paste(shared: &Shared) {
        hide(shared)
    }
    pub fn is_active() -> bool {
        true
    }
    pub fn accessibility_trusted() -> bool {
        true
    }
    pub fn open_accessibility_settings() {}
    pub fn quit() -> ! {
        std::process::exit(0)
    }
}
