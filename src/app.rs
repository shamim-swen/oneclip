use crate::{
    icons::{self, Icon},
    platform::{self, Platform, Shared},
    store::{now_ms, Filter, Item, Kind, Store},
};
use arboard::{Clipboard, ImageData};
use chrono::{Datelike, Local, TimeZone};
use eframe::egui::{
    self, text::LayoutJob, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Key, Margin, Modifiers, Pos2,
    Rect, Sense, Shape, Stroke, StrokeKind, TextFormat, Vec2,
};
use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};

pub const HISTORY_LIMIT: i64 = 500;
/// Every row has the same height, so only the rows on screen are built.
const ROW_H: f32 = 54.0;
const ROW_GAP: f32 = 2.0;
/// Extra rows kept loaded above and below the visible ones.
const WIN_PAD: usize = 25;
/// Size of the big preview shown when hovering an image.
const PREVIEW_PX: u32 = 480;
const WIDTH: f32 = 400.0;
const PAD: f32 = 14.0;

// ---------------------------------------------------------------- colors

#[derive(Clone, Copy)]
struct Pal {
    bg: Color32,
    field: Color32,
    hover: Color32,
    selected: Color32,
    border: Color32,
    text: Color32,
    muted: Color32,
    faint: Color32,
    accent: Color32,
    accent_soft: Color32,
    star: Color32,
    danger: Color32,
    danger_soft: Color32,
    tile: Color32,
}

fn pal(dark: bool) -> Pal {
    let accent = if dark { Color32::from_rgb(0x7A, 0x96, 0xFF) } else { Color32::from_rgb(0x3D, 0x63, 0xF5) };
    if dark {
        Pal {
            bg: Color32::from_rgb(0x1C, 0x1C, 0x21),
            field: Color32::from_rgb(0x27, 0x27, 0x2E),
            hover: Color32::from_rgb(0x26, 0x26, 0x2D),
            selected: Color32::from_rgb(0x26, 0x2D, 0x4A),
            border: Color32::from_rgb(0x33, 0x33, 0x3B),
            text: Color32::from_rgb(0xEE, 0xEE, 0xF2),
            muted: Color32::from_rgb(0x93, 0x93, 0x9E),
            faint: Color32::from_rgb(0x5E, 0x5E, 0x69),
            accent,
            accent_soft: Color32::from_rgba_unmultiplied(0x7A, 0x96, 0xFF, 38),
            star: Color32::from_rgb(0xFF, 0xC8, 0x3D),
            danger: Color32::from_rgb(0xFF, 0x66, 0x66),
            danger_soft: Color32::from_rgba_unmultiplied(0xFF, 0x66, 0x66, 36),
            tile: Color32::from_rgb(0x2C, 0x2C, 0x34),
        }
    } else {
        Pal {
            bg: Color32::from_rgb(0xF8, 0xF8, 0xFA),
            field: Color32::from_rgb(0xEC, 0xEC, 0xF1),
            hover: Color32::from_rgb(0xEE, 0xEE, 0xF3),
            selected: Color32::from_rgb(0xE2, 0xE8, 0xFF),
            border: Color32::from_rgb(0xDD, 0xDD, 0xE4),
            text: Color32::from_rgb(0x1C, 0x1C, 0x22),
            muted: Color32::from_rgb(0x6C, 0x6C, 0x78),
            faint: Color32::from_rgb(0xA8, 0xA8, 0xB3),
            accent,
            accent_soft: Color32::from_rgba_unmultiplied(0x3D, 0x63, 0xF5, 30),
            star: Color32::from_rgb(0xF0, 0xA8, 0x00),
            danger: Color32::from_rgb(0xE5, 0x3E, 0x3E),
            danger_soft: Color32::from_rgba_unmultiplied(0xE5, 0x3E, 0x3E, 28),
            tile: Color32::from_rgb(0xE6, 0xE6, 0xEC),
        }
    }
}

// ---------------------------------------------------------------- time

fn local(ms: i64) -> Option<chrono::DateTime<Local>> {
    Local.timestamp_millis_opt(ms).single()
}

/// "just now" (first minute), "1 min ago", "9 min ago", "3 hr ago", then the clock time / date.
pub fn rel_time(ms: i64, now: i64) -> String {
    let s = (now - ms).max(0) / 1000;
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=21599 => format!("{} hr ago", s / 3600),
        _ => match (local(ms), local(now)) {
            (Some(t), Some(n)) if t.date_naive() == n.date_naive() => t.format("%H:%M").to_string(),
            (Some(t), Some(n)) if t.year() == n.year() => t.format("%-d %b, %H:%M").to_string(),
            (Some(t), _) => t.format("%-d %b %Y").to_string(),
            _ => String::new(),
        },
    }
}

/// Section header for the day an item was copied.
pub fn day_label(ms: i64, now: i64) -> String {
    let (Some(t), Some(n)) = (local(ms), local(now)) else { return String::new() };
    let days = (n.date_naive() - t.date_naive()).num_days();
    match days {
        ..=0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => t.format("%A").to_string(),
        _ if t.year() == n.year() => t.format("%A, %-d %B").to_string(),
        _ => t.format("%-d %B %Y").to_string(),
    }
}

fn full_time(ms: i64) -> String {
    local(ms).map(|t| t.format("%A, %-d %B %Y at %H:%M:%S").to_string()).unwrap_or_default()
}

/// One-line preview: collapse whitespace, cap length.
fn one_line(t: &str, max: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in t.chars() {
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
        if out.len() >= max {
            break;
        }
    }
    out
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

// ---------------------------------------------------------------- app


enum Action {
    Paste(usize),
    Copy(usize),
    Star(usize),
    Delete(usize),
    Clear,
}

pub struct App {
    store: Store,
    clip: Option<Clipboard>,
    shared: Arc<Shared>,
    platform: Platform,

    query: String,
    filter: Filter,
    /// Only a window of rows is in memory: `window[i]` is row `win_start + i`.
    window: Vec<Item>,
    win_start: usize,
    win_stale: bool,
    /// Rows matching the current search + filter.
    matching: usize,
    total: i64,
    version: (i64, i64, i64),
    last_poll: Instant,
    dirty: bool,
    thumbs: HashMap<i64, Option<egui::TextureHandle>>,
    hover_preview: Option<(i64, egui::TextureHandle)>,
    scroll_y: f32,
    view_h: f32,
    scroll_target: Option<f32>,

    selected: usize,
    scroll_to_selected: bool,
    scroll_to_top: bool,
    seen_open_seq: u64,
    had_focus: bool,
    frame_no: u64,
    confirm_clear_until: Option<Instant>,
    toast: Option<(String, Instant)>,
    asked_accessibility: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, store: Store, shared: Arc<Shared>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let platform = platform::setup(&cc.egui_ctx, shared.clone());
        Self {
            store,
            clip: Clipboard::new().ok(),
            shared,
            platform,
            query: String::new(),
            filter: Filter::All,
            window: vec![],
            win_start: 0,
            win_stale: true,
            matching: 0,
            total: 0,
            version: (-1, -1, -1),
            last_poll: Instant::now() - Duration::from_secs(10),
            dirty: true,
            thumbs: HashMap::new(),
            hover_preview: None,
            scroll_y: 0.0,
            view_h: 400.0,
            scroll_target: None,
            selected: 0,
            scroll_to_selected: false,
            scroll_to_top: false,
            seen_open_seq: 0,
            had_focus: false,
            frame_no: 0,
            confirm_clear_until: None,
            toast: None,
            asked_accessibility: false,
        }
    }

    fn refresh(&mut self) {
        if !self.dirty && self.last_poll.elapsed() < Duration::from_millis(350) {
            return;
        }
        self.last_poll = Instant::now();
        let v = self.store.version().unwrap_or_default();
        if !self.dirty && v == self.version {
            return;
        }
        self.version = v;
        self.dirty = false;
        self.matching = self.store.count_matching(&self.query, self.filter).unwrap_or(0);
        self.total = self.store.count().unwrap_or(0);
        self.selected = self.selected.min(self.matching.saturating_sub(1));
        self.win_stale = true;
    }

    /// Make sure rows `range` are loaded. Rows far outside the view are dropped,
    /// together with their thumbnails, so memory stays flat however long the history is.
    fn ensure_window(&mut self, range: std::ops::Range<usize>) {
        let end = range.end.min(self.matching);
        let covered = !self.win_stale && range.start >= self.win_start && end <= self.win_start + self.window.len();
        if covered {
            return;
        }
        let start = range.start.saturating_sub(WIN_PAD);
        let limit = (end - range.start.min(end)) + 2 * WIN_PAD;
        self.window = self.store.page(&self.query, self.filter, start, limit).unwrap_or_default();
        self.win_start = start;
        self.win_stale = false;
        let live: std::collections::HashSet<i64> = self.window.iter().map(|i| i.id).collect();
        self.thumbs.retain(|id, _| live.contains(id));
        if self.hover_preview.as_ref().is_some_and(|(id, _)| !live.contains(id)) {
            self.hover_preview = None;
        }
    }

    /// Row `idx` of the current list, from the loaded window or straight from the database.
    fn item_at(&self, idx: usize) -> Option<Item> {
        if !self.win_stale && idx >= self.win_start {
            if let Some(it) = self.window.get(idx - self.win_start) {
                return Some(it.clone());
            }
        }
        self.store.page(&self.query, self.filter, idx, 1).ok()?.into_iter().next()
    }

    /// Drop everything that only matters while the popup is on screen.
    fn release_memory(&mut self) {
        self.window = vec![];
        self.window.shrink_to_fit();
        self.win_stale = true;
        self.thumbs.clear();
        self.hover_preview = None;
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn texture(ctx: &egui::Context, name: String, img: &image::DynamicImage) -> egui::TextureHandle {
        let rgba = img.to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
        ctx.load_texture(name, ci, egui::TextureOptions::LINEAR)
    }

    fn thumb(&mut self, ctx: &egui::Context, id: i64) -> Option<egui::TextureHandle> {
        if !self.thumbs.contains_key(&id) {
            let t = self
                .store
                .thumb(id)
                .ok()
                .flatten()
                .and_then(|png| image::load_from_memory(&png).ok())
                .map(|img| Self::texture(ctx, format!("thumb-{id}"), &img));
            self.thumbs.insert(id, t);
        }
        self.thumbs.get(&id).cloned().flatten()
    }

    /// One larger image, decoded only while you hover it.
    fn preview(&mut self, ctx: &egui::Context, id: i64) -> Option<egui::TextureHandle> {
        if self.hover_preview.as_ref().map(|(i, _)| *i) != Some(id) {
            let img = image::load_from_memory(&self.store.image(id).ok()?).ok()?;
            let tex = Self::texture(ctx, format!("preview-{id}"), &img.thumbnail(PREVIEW_PX, PREVIEW_PX));
            self.hover_preview = Some((id, tex));
        }
        self.hover_preview.as_ref().map(|(_, t)| t.clone())
    }

    /// Put an item back on the system clipboard.
    fn copy_back(&mut self, it: &Item) -> bool {
        let Some(clip) = self.clip.as_mut() else { return false };
        match it.kind {
            Kind::Text => self.store.text(it.id).is_ok_and(|t| clip.set_text(t).is_ok()),
            Kind::Image => {
                let Ok(png) = self.store.image(it.id) else { return false };
                let Ok(img) = image::load_from_memory(&png) else { return false };
                let rgba = img.to_rgba8();
                clip.set_image(ImageData {
                    width: rgba.width() as usize,
                    height: rgba.height() as usize,
                    bytes: Cow::Owned(rgba.into_raw()),
                })
                .is_ok()
            }
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Paste(i) => {
                let Some(it) = self.item_at(i) else { return };
                if !self.copy_back(&it) {
                    self.toast("Couldn't copy that item");
                    return;
                }
                if self.shared.auto_paste.load(Ordering::SeqCst) {
                    if platform::accessibility_trusted() {
                        platform::hide_and_paste(&self.shared);
                        self.release_memory();
                    } else {
                        // Copied anyway; ask once for the permission auto-paste needs.
                        if !self.asked_accessibility {
                            self.asked_accessibility = true;
                            platform::open_accessibility_settings();
                        }
                        self.toast("Copied — allow OneClip in Accessibility to auto-paste");
                    }
                } else {
                    platform::hide(&self.shared);
                    self.release_memory();
                }
            }
            Action::Copy(i) => {
                if let Some(it) = self.item_at(i) {
                    if self.copy_back(&it) {
                        self.toast("Copied to clipboard");
                    }
                }
            }
            Action::Star(i) => {
                if let Some(it) = self.item_at(i) {
                    let on = !it.starred;
                    let _ = self.store.set_star(it.id, on);
                    self.toast(if on { "Starred — kept when you clear" } else { "Unstarred" });
                    self.dirty = true;
                }
            }
            Action::Delete(i) => {
                if let Some(it) = self.item_at(i) {
                    let _ = self.store.delete(it.id);
                    self.toast("Deleted");
                    self.dirty = true;
                }
            }
            Action::Clear => {
                let before = self.total;
                let _ = self.store.clear();
                self.dirty = true;
                self.refresh();
                let removed = (before - self.total).max(0);
                self.toast(format!("Cleared {removed} item{}", if removed == 1 { "" } else { "s" }));
                self.selected = 0;
            }
        }
    }

    fn on_open(&mut self) {
        self.release_memory();
        self.query.clear();
        self.filter = Filter::All;
        self.selected = 0;
        self.scroll_to_top = true;
        self.had_focus = false;
        self.confirm_clear_until = None;
        self.dirty = true;
    }

    /// Keyboard shortcuts. Runs before the search box so it can't swallow them.
    fn keys(&mut self, ctx: &egui::Context) -> Option<Action> {
        let n = self.matching;
        let mut act = None;
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) && n > 0 {
                self.selected = (self.selected + 1).min(n - 1);
                self.scroll_to_selected = true;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                self.selected = self.selected.saturating_sub(1);
                self.scroll_to_selected = true;
            }
            if i.consume_key(Modifiers::NONE, Key::PageDown) && n > 0 {
                self.selected = (self.selected + 8).min(n - 1);
                self.scroll_to_selected = true;
            }
            if i.consume_key(Modifiers::NONE, Key::PageUp) {
                self.selected = self.selected.saturating_sub(8);
                self.scroll_to_selected = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::Enter) && n > 0 {
                act = Some(Action::Copy(self.selected));
            } else if i.consume_key(Modifiers::NONE, Key::Enter) && n > 0 {
                act = Some(Action::Paste(self.selected));
            }
            if i.consume_key(Modifiers::COMMAND, Key::Backspace) && n > 0 {
                act = Some(Action::Delete(self.selected));
            }
            if i.consume_key(Modifiers::COMMAND, Key::S) && n > 0 {
                act = Some(Action::Star(self.selected));
            }
            let digits = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
            for (d, k) in digits.iter().enumerate() {
                if i.consume_key(Modifiers::COMMAND, *k) && d < n {
                    act = Some(Action::Paste(d));
                }
            }
            let order = [Filter::All, Filter::Text, Filter::Images, Filter::Starred];
            let pos = order.iter().position(|f| *f == self.filter).unwrap_or(0);
            if i.consume_key(Modifiers::SHIFT, Key::Tab) {
                self.filter = order[(pos + 3) % 4];
                self.dirty = true;
                self.selected = 0;
            } else if i.consume_key(Modifiers::NONE, Key::Tab) {
                self.filter = order[(pos + 1) % 4];
                self.dirty = true;
                self.selected = 0;
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                if self.query.is_empty() {
                    platform::hide(&self.shared);
                } else {
                    self.query.clear();
                    self.dirty = true;
                    self.selected = 0;
                }
            }
        });
        act
    }

    // ------------------------------------------------------------ header

    fn header(&mut self, ui: &mut egui::Ui, p: Pal, act: &mut Option<Action>) {
        // Title row
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            ui.painter().rect_filled(r, 7.0, p.accent);
            icons::paint(ui.painter(), r.shrink(4.5), Icon::Clipboard, Color32::WHITE);
            ui.label(egui::RichText::new("OneClip").size(15.0).strong().color(p.text));

            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icons::button(ui, Icon::Close, 26.0, p.muted, p.field, "Close  esc").clicked() {
                    platform::hide(&self.shared);
                    self.release_memory();
                }
                let more = icons::button(ui, Icon::More, 26.0, p.muted, p.field, "Settings");
                self.settings_menu(&more, p);

                let confirming = self.confirm_clear_until.is_some_and(|t| t > Instant::now());
                let (label, fg, bg) = if confirming {
                    ("Clear all?", p.danger, p.danger_soft)
                } else {
                    ("Clear", p.muted, Color32::TRANSPARENT)
                };
                let clear = pill_button(ui, Some(Icon::Trash), label, fg, bg, p.field, 26.0);
                let clear = clear.on_hover_text(if confirming {
                    "Click again to delete everything except starred items"
                } else {
                    "Clear history (starred items are kept)"
                });
                if clear.clicked() {
                    if confirming {
                        *act = Some(Action::Clear);
                        self.confirm_clear_until = None;
                    } else {
                        self.confirm_clear_until = Some(Instant::now() + Duration::from_secs(3));
                    }
                }
                if confirming {
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                }
            });
        });
        ui.add_space(10.0);
        self.search_box(ui, p);
        ui.add_space(10.0);
        self.filter_tabs(ui, p);
    }

    fn settings_menu(&mut self, anchor: &egui::Response, p: Pal) {
        let shared = self.shared.clone();
        let mut quit = false;
        let mut changed = None;
        let mut login_changed = None;
        egui::Popup::menu(anchor).show(|ui| {
            ui.set_min_width(230.0);
            let mut on = shared.auto_paste.load(Ordering::SeqCst);
            if ui.checkbox(&mut on, "Paste automatically").changed() {
                changed = Some(on);
            }
            ui.label(egui::RichText::new("Click or ↵ pastes into the app you were using.").size(11.0).color(p.muted));
            if on && !platform::accessibility_trusted() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new("Needs Accessibility permission.").size(11.0).color(p.danger));
                if ui.button("Open Accessibility settings…").clicked() {
                    platform::open_accessibility_settings();
                }
            }
            ui.separator();
            let mut login = shared.launch_at_login.load(Ordering::SeqCst);
            if ui.checkbox(&mut login, "Open at login").changed() {
                login_changed = Some(login);
            }
            ui.label(egui::RichText::new("Runs quietly in the menu bar after you log in.").size(11.0).color(p.muted));
            ui.separator();
            ui.label(egui::RichText::new("Open anywhere: ⌘⇧V").size(12.0).color(p.muted));
            ui.label(
                egui::RichText::new(format!("Keeps the last {HISTORY_LIMIT} items + all starred"))
                    .size(12.0)
                    .color(p.muted),
            );
            ui.separator();
            if ui.button("Quit OneClip").clicked() {
                quit = true;
            }
        });
        if let Some(on) = changed {
            shared.auto_paste.store(on, Ordering::SeqCst);
            crate::settings::save_auto_paste(on);
            self.platform.set_auto_paste(on);
            if on && !platform::accessibility_trusted() {
                platform::open_accessibility_settings();
            }
        }
        if let Some(on) = login_changed {
            shared.launch_at_login.store(on, Ordering::SeqCst);
            crate::settings::save_launch_at_login(on);
            self.platform.set_launch_at_login(on);
            if !crate::login::set_enabled(on) && on {
                self.toast("Move OneClip.app into Applications first");
            }
        }
        if quit {
            platform::quit();
        }
    }

    fn search_box(&mut self, ui: &mut egui::Ui, p: Pal) {
        let h = 36.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
        let bg_idx = ui.painter().add(Shape::Noop);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(Pos2::new(rect.left() + 18.0, rect.center().y), Vec2::splat(16.0)),
            Icon::Search,
            p.muted,
        );

        let right_w = if self.query.is_empty() { 56.0 } else { 32.0 };
        let text_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 34.0, rect.top()),
            Pos2::new(rect.right() - right_w, rect.bottom()),
        );
        let edit = egui::TextEdit::singleline(&mut self.query)
            .id_salt("search")
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .hint_text(egui::RichText::new("Search clipboard…").color(p.faint))
            .font(FontId::proportional(14.0))
            .text_color(p.text)
            .align(Align2::LEFT_CENTER)
            .desired_width(text_rect.width());
        let resp = place(ui, text_rect, edit);
        if resp.changed() {
            self.dirty = true;
            self.selected = 0;
            self.scroll_to_top = true;
        }
        // Typing always goes to search, unless a menu is open.
        if !resp.has_focus() && !egui::Popup::is_any_open(ui.ctx()) {
            resp.request_focus();
        }

        let focused = resp.has_focus();
        ui.painter().set(
            bg_idx,
            egui::epaint::RectShape::new(
                rect,
                10.0,
                p.field,
                Stroke::new(1.0, if focused { p.accent.gamma_multiply(0.55) } else { p.border }),
                StrokeKind::Inside,
            ),
        );

        if self.query.is_empty() {
            let k = Rect::from_center_size(Pos2::new(rect.right() - 30.0, rect.center().y), Vec2::new(40.0, 20.0));
            keycap(ui.painter(), k, "⌘⇧V", p);
        } else {
            let r = Rect::from_center_size(Pos2::new(rect.right() - 18.0, rect.center().y), Vec2::splat(22.0));
            if place(ui, r, |ui: &mut egui::Ui| icons::button(ui, Icon::Close, 22.0, p.muted, p.hover, "Clear search")).clicked()
            {
                self.query.clear();
                self.dirty = true;
                self.selected = 0;
            }
        }
    }

    fn filter_tabs(&mut self, ui: &mut egui::Ui, p: Pal) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (f, label, icon) in [
                (Filter::All, "All", None),
                (Filter::Text, "Text", Some(Icon::Text)),
                (Filter::Images, "Images", Some(Icon::Image)),
                (Filter::Starred, "Starred", Some(Icon::Star)),
            ] {
                let on = self.filter == f;
                let (fg, bg) = if on { (p.accent, p.accent_soft) } else { (p.muted, Color32::TRANSPARENT) };
                let icon = if on && f == Filter::Starred { Some(Icon::StarFilled) } else { icon };
                if pill_button(ui, icon, label, fg, bg, p.field, 26.0).clicked() && !on {
                    self.filter = f;
                    self.dirty = true;
                    self.selected = 0;
                    self.scroll_to_top = true;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.label(egui::RichText::new("tab ⇥").size(11.0).color(p.faint))
                    .on_hover_text("Tab / Shift+Tab switches filters");
            });
        });
    }

    // ------------------------------------------------------------ list

    fn list(&mut self, ui: &mut egui::Ui, p: Pal, act: &mut Option<Action>) {
        if self.matching == 0 {
            self.empty_state(ui, p);
            return;
        }
        let now = now_ms();
        let pointer_moved = ui.ctx().input(|i| i.pointer.delta() != Vec2::ZERO);
        let step = ROW_H + ROW_GAP;

        // Sticky day label for the top visible row ("TODAY", "YESTERDAY", …).
        if self.filter != Filter::Starred {
            let first = (self.scroll_y.max(0.0) / step) as usize;
            let day = self.item_at(first.min(self.matching - 1)).map(|it| day_label(it.time, now)).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(day.to_uppercase()).size(10.5).strong().color(p.faint));
            });
            ui.add_space(2.0);
        }

        // Keep the keyboard selection on screen.
        if self.scroll_to_selected {
            self.scroll_to_selected = false;
            let top = self.selected as f32 * step;
            let bottom = top + ROW_H;
            if top < self.scroll_y {
                self.scroll_target = Some(top);
            } else if bottom > self.scroll_y + self.view_h {
                self.scroll_target = Some(bottom - self.view_h);
            }
        }
        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if self.scroll_to_top {
            self.scroll_to_top = false;
            self.scroll_target = None;
            scroll = scroll.vertical_scroll_offset(0.0);
        } else if let Some(y) = self.scroll_target.take() {
            scroll = scroll.vertical_scroll_offset(y);
        }

        let out = ui
            .scope(|ui| {
                ui.spacing_mut().item_spacing.y = ROW_GAP;
                scroll.show_rows(ui, ROW_H, self.matching, |ui, range| {
                    self.ensure_window(range.clone());
                    for idx in range {
                        match self.item_at_loaded(idx) {
                            Some(it) => self.row(ui, p, idx, &it, now, pointer_moved, act),
                            None => {
                                ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::hover());
                            }
                        }
                    }
                })
            })
            .inner;
        self.scroll_y = out.state.clamped_offset().y;
        self.view_h = out.inner_rect.height();
    }

    /// Like `item_at`, but never touches the database (used while drawing).
    fn item_at_loaded(&self, idx: usize) -> Option<Item> {
        idx.checked_sub(self.win_start).and_then(|i| self.window.get(i)).cloned()
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, ui: &mut egui::Ui, p: Pal, idx: usize, it: &Item, now: i64, pointer_moved: bool, act: &mut Option<Action>) {
        let is_img = it.kind == Kind::Image;
        let h = ROW_H;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        if resp.hovered() && pointer_moved && self.selected != idx {
            self.selected = idx;
        }
        let selected = self.selected == idx;
        let hovered = resp.hovered() || ui.rect_contains_pointer(rect);

        // Background
        let painter = ui.painter().clone();
        if selected {
            painter.rect_filled(rect, 9.0, p.selected);
            let bar = Rect::from_min_size(Pos2::new(rect.left(), rect.top() + 12.0), Vec2::new(3.0, h - 24.0));
            painter.rect_filled(bar, 2.0, p.accent);
        } else if hovered {
            painter.rect_filled(rect, 9.0, p.hover);
        }

        // Left tile: thumbnail or type icon
        let tile_size = if is_img { 44.0 } else { 32.0 };
        let tile = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.center().y - tile_size / 2.0),
            Vec2::splat(tile_size),
        );
        let tex = if is_img { self.thumb(ui.ctx(), it.id) } else { None };
        match &tex {
            Some(tex) => {
                painter.rect_filled(tile, 7.0, p.tile);
                let sz = tex.resolution_vec2();
                let fit = (tile.width() / sz.x).min(tile.height() / sz.y);
                let r = Rect::from_center_size(tile.center(), sz * fit);
                egui::Image::new(tex).corner_radius(6.0).paint_at(ui, r);
            }
            None => {
                painter.rect_filled(tile, 8.0, if selected { p.accent_soft } else { p.tile });
                let icon = if is_img { Icon::Image } else { Icon::Text };
                icons::paint(&painter, tile.shrink(8.0), icon, if selected { p.accent } else { p.muted });
            }
        }

        // Right side: actions on hover, otherwise ⌘N + star
        let actions_w = 3.0 * 26.0 + 8.0;
        let text_left = tile.right() + 12.0;
        let text_right = rect.right() - if hovered { actions_w } else { 44.0 };

        // Title + meta
        let (title, meta) = match it.kind {
            Kind::Text => {
                let mut meta = format!("{} chars", thousands(it.chars.max(0) as usize));
                if it.lines > 1 {
                    meta.push_str(&format!(" · {} lines", thousands(it.lines as usize)));
                }
                (one_line(&it.preview, 300), meta)
            }
            Kind::Image => (
                "Image".to_string(),
                if it.width > 0 { format!("{} × {} px", it.width, it.height) } else { "Image".into() },
            ),
        };
        let mut job = LayoutJob::single_section(
            title,
            TextFormat { font_id: FontId::proportional(13.5), color: p.text, ..Default::default() },
        );
        job.wrap.max_width = (text_right - text_left).max(20.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('…');
        let title_g = painter.layout_job(job);
        let meta_y = rect.center().y + 3.0;
        painter.galley(Pos2::new(text_left, meta_y - 3.0 - title_g.size().y), title_g, p.text);

        let mut x = text_left;
        if it.starred {
            let r = Rect::from_min_size(Pos2::new(x, meta_y + 1.0), Vec2::splat(11.0));
            icons::paint(&painter, r, Icon::StarFilled, p.star);
            x += 15.0;
        }
        let time_txt = rel_time(it.time, now);
        let tr = painter.text(Pos2::new(x, meta_y), Align2::LEFT_TOP, &time_txt, FontId::proportional(11.5), p.muted);
        painter.text(
            Pos2::new(tr.right() + 6.0, meta_y),
            Align2::LEFT_TOP,
            format!("·  {meta}"),
            FontId::proportional(11.5),
            p.faint,
        );

        if hovered {
            let mut bx = rect.right() - 8.0 - 26.0;
            let cy = rect.center().y;
            let buttons = [
                (Icon::Trash, "Delete  ⌘⌫", p.danger, Action::Delete(idx)),
                (Icon::Copy, "Copy without pasting  ⌘↵", p.muted, Action::Copy(idx)),
                (
                    if it.starred { Icon::StarFilled } else { Icon::Star },
                    if it.starred { "Unstar  ⌘S" } else { "Star — keep forever  ⌘S" },
                    if it.starred { p.star } else { p.muted },
                    Action::Star(idx),
                ),
            ];
            for (icon, tip, color, a) in buttons {
                let r = Rect::from_center_size(Pos2::new(bx + 13.0, cy), Vec2::splat(26.0));
                let hover_bg = if icon == Icon::Trash { p.danger_soft } else { p.field };
                if place(ui, r, |ui: &mut egui::Ui| icons::button(ui, icon, 26.0, color, hover_bg, tip)).clicked() {
                    *act = Some(a);
                }
                bx -= 28.0;
            }
        } else if idx < 9 {
            let k = Rect::from_center_size(Pos2::new(rect.right() - 24.0, rect.center().y), Vec2::new(28.0, 20.0));
            keycap(&painter, k, &format!("⌘{}", idx + 1), p);
        }

        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let resp = match it.kind {
            Kind::Text => {
                let full = it.preview.clone();
                let total = it.chars;
                let time = full_time(it.time);
                resp.on_hover_ui_at_pointer(move |ui| {
                    ui.set_max_width(320.0);
                    let preview: String = full.chars().take(700).collect();
                    let more = total > 700;
                    ui.label(egui::RichText::new(preview + if more { "…" } else { "" }).size(12.5));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(time).size(11.0).weak());
                })
            }
            Kind::Image => match (resp.hovered()).then(|| self.preview(ui.ctx(), it.id)).flatten().or(tex) {
                Some(tex) => {
                    let time = full_time(it.time);
                    resp.on_hover_ui_at_pointer(move |ui| {
                        let sz = tex.resolution_vec2();
                        let fit = (240.0 / sz.x).min(240.0 / sz.y).min(1.0);
                        ui.add(egui::Image::new(&tex).fit_to_exact_size(sz * fit).corner_radius(6.0));
                        ui.label(egui::RichText::new(time).size(11.0).weak());
                    })
                }
                None => resp,
            },
        };
        if resp.clicked() && act.is_none() {
            *act = Some(Action::Paste(idx));
        }
        if resp.secondary_clicked() {
            *act = Some(Action::Copy(idx));
        }
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, p: Pal) {
        let r = ui.available_rect_before_wrap();
        let c = Pos2::new(r.center().x, r.top() + r.height() * 0.38);
        let painter = ui.painter();
        painter.circle_filled(c, 34.0, p.field);
        let searching = !self.query.trim().is_empty();
        let icon = if searching { Icon::Search } else if self.filter == Filter::Starred { Icon::Star } else { Icon::Clipboard };
        icons::paint(painter, Rect::from_center_size(c, Vec2::splat(30.0)), icon, p.muted);
        let (title, sub) = if searching {
            (format!("No results for “{}”", one_line(&self.query, 40)), "Try a different word, or press esc to clear.".to_string())
        } else {
            match self.filter {
                Filter::Starred => ("No starred items".into(), "Star things you reuse — they survive Clear.".into()),
                Filter::Images => ("No images yet".into(), "Copy a screenshot or image and it shows up here.".into()),
                Filter::Text => ("No text yet".into(), "Copy some text and it shows up here.".into()),
                Filter::All => ("Your clipboard history is empty".into(), "Copy anything — it'll appear here.".into()),
            }
        };
        painter.text(c + Vec2::new(0.0, 54.0), Align2::CENTER_CENTER, title, FontId::proportional(14.5), p.text);
        painter.text(c + Vec2::new(0.0, 76.0), Align2::CENTER_CENTER, sub, FontId::proportional(12.0), p.muted);
    }

    fn footer(&self, ui: &mut egui::Ui, p: Pal) {
        let r = ui.max_rect();
        ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, p.border));
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for (k, label) in [("↵", "Paste"), ("⌘↵", "Copy"), ("⌘S", "Star"), ("⌘⌫", "Delete")] {
                let w = 10.0 + 8.0 * k.chars().count() as f32;
                let (kr, _) = ui.allocate_exact_size(Vec2::new(w.max(20.0), 18.0), Sense::hover());
                keycap(ui.painter(), kr, k, p);
                ui.label(egui::RichText::new(label).size(11.0).color(p.muted));
                ui.add_space(4.0);
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let shown = self.matching as i64;
                let txt = if shown == self.total { format!("{} items", self.total) } else { format!("{shown} of {}", self.total) };
                ui.label(egui::RichText::new(txt).size(11.0).color(p.faint));
            });
        });
    }

    fn toast_ui(&mut self, ctx: &egui::Context, p: Pal) {
        let Some((msg, t)) = &self.toast else { return };
        let age = t.elapsed().as_secs_f32();
        let life = 2.2;
        if age > life {
            self.toast = None;
            return;
        }
        let alpha = ((life - age) / 0.3).min(1.0).min(age / 0.12);
        ctx.request_repaint();
        egui::Area::new(egui::Id::unique("oneclip-toast"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -46.0))
            .interactable(false)
            .show(ctx, |ui| {
                let bg = if ui.visuals().dark_mode { Color32::from_rgb(0xEE, 0xEE, 0xF2) } else { Color32::from_rgb(0x22, 0x22, 0x28) };
                let fg = if ui.visuals().dark_mode { Color32::from_rgb(0x1C, 0x1C, 0x21) } else { Color32::WHITE };
                egui::Frame::NONE
                    .fill(bg.gamma_multiply(alpha))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::symmetric(14, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            icons::paint(ui.painter(), r, Icon::Check, p.accent.gamma_multiply(alpha));
                            ui.label(egui::RichText::new(msg.as_str()).size(12.5).color(fg.gamma_multiply(alpha)));
                        });
                    });
            });
    }
}

// ---------------------------------------------------------------- widgets

/// Add a widget at an exact spot without moving the parent's layout cursor.
fn place(ui: &mut egui::Ui, rect: Rect, widget: impl egui::Widget) -> egui::Response {
    ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(Align::Center)))
        .add(widget)
}

fn keycap(painter: &egui::Painter, r: Rect, text: &str, p: Pal) {
    painter.rect(r, 5.0, p.field, Stroke::new(1.0, p.border), StrokeKind::Inside);
    painter.text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(10.5), p.muted);
}

/// Rounded "pill" button with an optional leading icon.
fn pill_button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    fg: Color32,
    bg: Color32,
    hover_bg: Color32,
    h: f32,
) -> egui::Response {
    let font = FontId::proportional(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, fg);
    let icon_w = if icon.is_some() { 18.0 } else { 0.0 };
    let w = galley.size().x + icon_w + 20.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let p = ui.painter();
    let fill = if bg != Color32::TRANSPARENT { bg } else if resp.hovered() { hover_bg } else { Color32::TRANSPARENT };
    p.rect_filled(rect, h / 2.0, fill);
    let mut x = rect.left() + 10.0;
    if let Some(icon) = icon {
        icons::paint(p, Rect::from_min_size(Pos2::new(x, rect.center().y - 7.0), Vec2::splat(14.0)), icon, fg);
        x += icon_w;
    }
    p.galley(Pos2::new(x, rect.center().y - galley.size().y / 2.0), galley, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn setup_fonts(ctx: &egui::Context) {
    // Use the native macOS UI font (San Francisco) when it's there; egui's
    // system-font fallback still covers Bangla, CJK, emoji, etc.
    let mut fonts = egui::FontDefinitions::default();
    for path in ["/System/Library/Fonts/SFNS.ttf"] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("system-ui".into(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "system-ui".into());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn apply_style(ctx: &egui::Context, p: Pal) {
    ctx.global_style_mut(|s| {
        s.visuals.panel_fill = p.bg;
        s.visuals.window_fill = p.bg;
        s.visuals.window_stroke = Stroke::new(1.0, p.border);
        s.visuals.window_corner_radius = CornerRadius::same(10);
        s.visuals.menu_corner_radius = CornerRadius::same(10);
        s.visuals.selection.bg_fill = p.accent.gamma_multiply(0.35);
        s.visuals.selection.stroke = Stroke::new(1.0, p.accent);
        s.visuals.text_cursor.stroke = Stroke::new(1.5, p.accent);
        s.visuals.override_text_color = None;
        s.spacing.button_padding = Vec2::new(8.0, 4.0);
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.scroll.floating = true;
        s.spacing.scroll.bar_width = 6.0;
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frame_no += 1;

        // Menu bar app: start hidden once the window exists.
        #[cfg(target_os = "macos")]
        if self.frame_no == 3 {
            platform::hide(&self.shared);
        }

        // Closing the window only hides it; quit from the menu.
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            platform::hide(&self.shared);
        }

        let seq = self.shared.open_seq.load(Ordering::SeqCst);
        if seq != self.seen_open_seq {
            self.seen_open_seq = seq;
            self.on_open();
        }

        // Behave like a popover: clicking anywhere else closes it.
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if focused {
            self.had_focus = true;
        } else if cfg!(target_os = "macos")
            && self.had_focus
            && self.shared.visible.load(Ordering::SeqCst)
            && now_ms() - self.shared.last_show.load(Ordering::SeqCst) > 400
        {
            self.had_focus = false;
            platform::hide(&self.shared);
        }

        // Popup is closed: let go of rows and textures.
        if cfg!(target_os = "macos") && !self.shared.visible.load(Ordering::SeqCst) && !self.window.is_empty() {
            self.release_memory();
        }

        self.refresh();
        ctx.request_repaint_after(Duration::from_millis(1000));

        let p = pal(ctx.global_style().visuals.dark_mode);
        apply_style(&ctx, p);

        let mut act = self.keys(&ctx);

        egui::Panel::top("header")
            .frame(egui::Frame::NONE.fill(p.bg).inner_margin(Margin { left: PAD as i8, right: PAD as i8, top: 14, bottom: 8 }))
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.header(ui, p, &mut act));

        egui::Panel::bottom("footer")
            .frame(egui::Frame::NONE.fill(p.bg).inner_margin(Margin::symmetric(PAD as i8, 0)))
            .exact_size(32.0)
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.footer(ui, p));

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(p.bg).inner_margin(Margin { left: 8, right: 8, top: 0, bottom: 0 }))
            .show(ui, |ui| self.list(ui, p, &mut act));

        self.toast_ui(&ctx, p);

        if let Some(a) = act {
            self.apply(a);
        }
    }
}

pub const WINDOW_SIZE: [f32; 2] = [WIDTH, 560.0];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_times() {
        let now = 1_800_000_000_000;
        assert_eq!(rel_time(now - 3_000, now), "just now");
        assert_eq!(rel_time(now - 42_000, now), "just now");
        assert_eq!(rel_time(now - 61_000, now), "1 min ago");
        assert_eq!(rel_time(now - 9 * 60_000, now), "9 min ago");
        assert_eq!(rel_time(now - 3 * 3_600_000, now), "3 hr ago");
        assert_eq!(day_label(now, now), "Today");
        assert_eq!(day_label(now - 86_400_000, now), "Yesterday");
    }

    #[test]
    fn previews() {
        assert_eq!(one_line("  a\n\n  b\tc ", 100), "a b c");
        assert_eq!(thousands(1234567), "1,234,567");
        assert_eq!(thousands(12), "12");
    }
}
