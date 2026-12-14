//! Small vector icons drawn with the egui painter, on Lucide's 24×24 grid,
//! so the UI does not depend on emoji glyphs being present in a font.

use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
pub enum Icon {
    Clipboard,
    Search,
    Star,
    StarFilled,
    Trash,
    Copy,
    Close,
    Image,
    Text,
    More,
    Check,
    Enter,
    Pin,
    Inbox,
}

struct Pen<'a> {
    p: &'a Painter,
    o: Pos2,
    s: f32,
    stroke: Stroke,
}

impl Pen<'_> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.o.x + x * self.s, self.o.y + y * self.s)
    }
    fn line(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::line(v, self.stroke));
    }
    fn closed(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::closed_line(v, self.stroke));
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let rect = Rect::from_min_max(self.pt(x, y), self.pt(x + w, y + h));
        self.p.rect_stroke(rect, r * self.s, self.stroke, StrokeKind::Middle);
    }
    fn circle(&self, x: f32, y: f32, r: f32) {
        self.p.circle_stroke(self.pt(x, y), r * self.s, self.stroke);
    }
    fn dot(&self, x: f32, y: f32) {
        self.p.circle_filled(self.pt(x, y), self.stroke.width * 0.6, self.stroke.color);
    }
    fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) {
        let n = 14;
        let v: Vec<(f32, f32)> = (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        self.line(&v);
    }
}

fn star_points(cx: f32, cy: f32, outer: f32, inner: f32) -> Vec<(f32, f32)> {
    (0..10)
        .map(|i| {
            let r = if i % 2 == 0 { outer } else { inner };
            let a = -TAU / 4.0 + i as f32 * TAU / 10.0;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Paint `icon` centered in `rect`.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let size = rect.width().min(rect.height());
    let s = size / 24.0;
    let o = rect.center() - egui::vec2(size / 2.0, size / 2.0);
    let width = (2.0 * s).clamp(1.2, 2.6);
    let pen = Pen { p: painter, o, s, stroke: Stroke::new(width, color) };

    match icon {
        Icon::Clipboard => {
            pen.rect(8.0, 2.0, 8.0, 4.0, 1.0);
            pen.line(&[(16.0, 4.0), (18.0, 4.0)]);
            pen.arc(18.0, 6.0, 2.0, -TAU / 4.0, 0.0);
            pen.line(&[(20.0, 6.0), (20.0, 20.0)]);
            pen.arc(18.0, 20.0, 2.0, 0.0, TAU / 4.0);
            pen.line(&[(18.0, 22.0), (6.0, 22.0)]);
            pen.arc(6.0, 20.0, 2.0, TAU / 4.0, TAU / 2.0);
            pen.line(&[(4.0, 20.0), (4.0, 6.0)]);
            pen.arc(6.0, 6.0, 2.0, TAU / 2.0, TAU * 0.75);
            pen.line(&[(6.0, 4.0), (8.0, 4.0)]);
            pen.line(&[(12.0, 11.0), (16.0, 11.0)]);
            pen.line(&[(12.0, 16.0), (16.0, 16.0)]);
            pen.dot(8.0, 11.0);
            pen.dot(8.0, 16.0);
        }
        Icon::Search => {
            pen.circle(11.0, 11.0, 7.0);
            pen.line(&[(21.0, 21.0), (16.2, 16.2)]);
        }
        Icon::Star => pen.closed(&star_points(12.0, 12.5, 10.0, 4.4)),
        Icon::StarFilled => {
            let pts: Vec<Pos2> = star_points(12.0, 12.5, 10.0, 4.4).iter().map(|&(x, y)| pen.pt(x, y)).collect();
            // A star is not convex: fill it as a fan of triangles from the center.
            let c = pen.pt(12.0, 12.5);
            for i in 0..pts.len() {
                let tri = vec![c, pts[i], pts[(i + 1) % pts.len()]];
                painter.add(Shape::convex_polygon(tri, color, Stroke::NONE));
            }
            painter.add(Shape::closed_line(pts, Stroke::new(width * 0.6, color)));
        }
        Icon::Trash => {
            pen.line(&[(3.0, 6.0), (21.0, 6.0)]);
            pen.line(&[(19.0, 6.0), (19.0, 20.0), (17.0, 22.0), (7.0, 22.0), (5.0, 20.0), (5.0, 6.0)]);
            pen.line(&[(8.0, 6.0), (8.0, 4.0), (10.0, 2.0), (14.0, 2.0), (16.0, 4.0), (16.0, 6.0)]);
            pen.line(&[(10.0, 11.0), (10.0, 17.0)]);
            pen.line(&[(14.0, 11.0), (14.0, 17.0)]);
        }
        Icon::Copy => {
            pen.rect(8.0, 8.0, 14.0, 14.0, 2.0);
            pen.line(&[(4.0, 16.0), (2.0, 14.0), (2.0, 4.0), (4.0, 2.0), (14.0, 2.0), (16.0, 4.0)]);
        }
        Icon::Close => {
            pen.line(&[(18.0, 6.0), (6.0, 18.0)]);
            pen.line(&[(6.0, 6.0), (18.0, 18.0)]);
        }
        Icon::Image => {
            pen.rect(3.0, 3.0, 18.0, 18.0, 2.0);
            pen.circle(9.0, 9.0, 2.0);
            pen.line(&[(21.0, 15.0), (16.0, 10.0), (5.0, 21.0)]);
        }
        Icon::Text => {
            pen.line(&[(4.0, 6.0), (20.0, 6.0)]);
            pen.line(&[(4.0, 12.0), (20.0, 12.0)]);
            pen.line(&[(4.0, 18.0), (14.0, 18.0)]);
        }
        Icon::More => {
            for x in [5.0, 12.0, 19.0] {
                painter.circle_filled(pen.pt(x, 12.0), 1.6 * s.max(0.7), color);
            }
        }
        Icon::Check => pen.line(&[(20.0, 6.0), (9.0, 17.0), (4.0, 12.0)]),
        Icon::Enter => {
            pen.line(&[(9.0, 10.0), (4.0, 15.0), (9.0, 20.0)]);
            pen.line(&[(20.0, 4.0), (20.0, 11.0), (16.0, 15.0), (4.0, 15.0)]);
        }
        Icon::Pin => {
            pen.line(&[(12.0, 17.0), (12.0, 22.0)]);
            pen.closed(&[(9.0, 3.0), (15.0, 3.0), (15.0, 10.0), (18.0, 14.0), (18.0, 17.0), (6.0, 17.0), (6.0, 14.0), (9.0, 10.0)]);
        }
        Icon::Inbox => {
            pen.closed(&[(5.5, 5.0), (18.5, 5.0), (22.0, 12.0), (22.0, 18.0), (20.0, 20.0), (4.0, 20.0), (2.0, 18.0), (2.0, 12.0)]);
            pen.line(&[(22.0, 12.0), (16.0, 12.0), (14.0, 15.0), (10.0, 15.0), (8.0, 12.0), (2.0, 12.0)]);
        }
    }
}

/// A clickable square icon button with a hover background. Returns the response.
pub fn button(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32, hover_bg: Color32, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, 6.0, hover_bg);
        }
        paint(p, rect.shrink(size * 0.22), icon, color);
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}
