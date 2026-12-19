use std::sync::Arc;

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Frame, Galley, Id, Pos2, Rect, Response, Role, Sense, Shape,
    Stroke, TextFormat, TextStyle, Ui, Vec2, WidgetInfo, pos2, vec2,
};

pub const BG: Color32 = Color32::BLACK;
pub const PANEL: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
pub const TEXT: Color32 = Color32::WHITE;
pub const SUBTLE: Color32 = Color32::from_rgb(0xB3, 0xB3, 0xB3);
pub const ACCENT: Color32 = Color32::from_rgb(0x1E, 0xD7, 0x60);
pub const HOVER: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2A);
pub const SELECTED: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x3A);
const FIELD: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
const TRACK: Color32 = Color32::from_rgb(0x4D, 0x4D, 0x4D);
const DISABLED: Color32 = Color32::from_rgb(0x53, 0x53, 0x53);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(14.5)),
            (TextStyle::Button, FontId::proportional(14.5)),
            (TextStyle::Heading, FontId::proportional(26.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(14.0, 6.0);
        s.spacing.interact_size.y = 30.0;

        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = HOVER;
        v.window_corner_radius = CornerRadius::same(8);
        v.menu_corner_radius = CornerRadius::same(8);
        v.extreme_bg_color = FIELD;
        v.text_edit_bg_color = Some(FIELD);
        v.weak_text_color = Some(Color32::from_rgb(0xA7, 0xA7, 0xA7));
        v.hyperlink_color = SUBTLE;
        v.selection.bg_fill = SELECTED;
        v.selection.stroke.color = ACCENT;
        v.interact_cursor = Some(CursorIcon::PointingHand);

        let w = &mut v.widgets;
        w.noninteractive.fg_stroke.color = TEXT;
        w.noninteractive.bg_stroke.color = HOVER;
        for (state, fill) in [
            (&mut w.inactive, HOVER),
            (&mut w.hovered, SELECTED),
            (&mut w.active, TRACK),
            (&mut w.open, SELECTED),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.fg_stroke.color = TEXT;
            state.corner_radius = CornerRadius::same(16);
        }
        // Keyboard focus is drawn with the hovered style, so it needs an outline to be visible.
        w.hovered.bg_stroke = Stroke::new(1.0, SUBTLE);
    });
}

/// Rounded dark area on the black background; `fill` stretches it to the remaining height.
pub fn card<R>(ui: &mut Ui, fill: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(PANEL)
        .corner_radius(8)
        .inner_margin(12)
        .show(ui, |ui| {
            if fill {
                ui.set_min_size(ui.available_size());
            } else {
                ui.set_min_width(ui.available_width());
            }
            add(ui)
        })
        .inner
}

/// One line of text cut with "…" at `max_width`.
pub fn line(ui: &Ui, text: &str, size: f32, color: Color32, max_width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(FontId::proportional(size), color));
    job.wrap = TextWrapping::truncate_at_width(max_width.max(0.0));
    ui.painter().layout_job(job)
}

pub fn focus_ring(ui: &Ui, rect: Rect, radius: u8) {
    ui.painter()
        .rect_stroke(rect, radius, Stroke::new(2.0, TEXT), egui::StrokeKind::Inside);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Pause,
    Prev,
    Next,
    Plus,
    Minus,
    Speaker,
    Home,
    Search,
    Clock,
    Bars,
}

/// Icons are drawn as shapes: the bundled emoji font lacks some media glyphs and renders others unevenly.
pub fn paint_icon(ui: &Ui, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) / 2.0;
    let p = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    let stroke = Stroke::new((s * 0.16).max(1.5), color);
    let painter = ui.painter();
    let fill = |pts: Vec<Pos2>| Shape::convex_polygon(pts, color, Stroke::NONE);
    let bar = |x0: f32, x1: f32, y0: f32, y1: f32| Rect::from_min_max(p(x0, y0), p(x1, y1));
    match icon {
        Icon::Play => {
            painter.add(fill(vec![p(-0.5, -0.7), p(0.75, 0.0), p(-0.5, 0.7)]));
        }
        Icon::Pause => {
            painter.rect_filled(bar(-0.5, -0.15, -0.65, 0.65), 1, color);
            painter.rect_filled(bar(0.15, 0.5, -0.65, 0.65), 1, color);
        }
        Icon::Prev => {
            painter.rect_filled(bar(-0.65, -0.45, -0.6, 0.6), 1, color);
            painter.add(fill(vec![p(0.6, -0.6), p(0.6, 0.6), p(-0.45, 0.0)]));
        }
        Icon::Next => {
            painter.rect_filled(bar(0.45, 0.65, -0.6, 0.6), 1, color);
            painter.add(fill(vec![p(-0.6, -0.6), p(0.45, 0.0), p(-0.6, 0.6)]));
        }
        Icon::Plus => {
            painter.line_segment([p(-0.6, 0.0), p(0.6, 0.0)], stroke);
            painter.line_segment([p(0.0, -0.6), p(0.0, 0.6)], stroke);
        }
        Icon::Minus => {
            painter.circle_stroke(c, s * 0.8, Stroke::new(stroke.width * 0.7, color));
            painter.line_segment([p(-0.4, 0.0), p(0.4, 0.0)], stroke);
        }
        Icon::Speaker => {
            painter.rect_filled(bar(-0.75, -0.4, -0.25, 0.25), 0, color);
            painter.add(fill(vec![p(-0.4, -0.25), p(0.0, -0.6), p(0.0, 0.6), p(-0.4, 0.25)]));
            for r in [0.35, 0.65] {
                let arc = (-3..=3)
                    .map(|i| {
                        let a = i as f32 * 0.22;
                        p(0.1 + r * a.cos(), r * a.sin())
                    })
                    .collect();
                painter.add(Shape::line(arc, Stroke::new(stroke.width * 0.8, color)));
            }
        }
        Icon::Home => {
            let house = vec![p(-0.6, 0.65), p(-0.6, -0.1), p(0.0, -0.65), p(0.6, -0.1), p(0.6, 0.65)];
            painter.add(Shape::closed_line(house, stroke));
        }
        Icon::Search => {
            painter.circle_stroke(p(-0.15, -0.15), s * 0.45, stroke);
            painter.line_segment([p(0.18, 0.18), p(0.65, 0.65)], stroke);
        }
        Icon::Clock => {
            painter.circle_stroke(c, s * 0.7, Stroke::new(stroke.width * 0.8, color));
            painter.line_segment([c, p(0.0, -0.45)], Stroke::new(stroke.width * 0.8, color));
            painter.line_segment([c, p(0.3, 0.0)], Stroke::new(stroke.width * 0.8, color));
        }
        Icon::Bars => {
            for (x, h) in [(-0.55, 0.5), (-0.1, 0.9), (0.35, 0.65)] {
                painter.rect_filled(bar(x, x + 0.25, 0.7 - h * 1.4, 0.7), 0, color);
            }
        }
    }
}

/// Icon-only button with a screen-reader name and a hover tooltip carrying the same words.
pub fn icon_button(ui: &mut Ui, rect: Rect, id: Id, icon: Icon, label: &str, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let color = if !enabled {
        DISABLED
    } else if resp.hovered() || resp.has_focus() {
        TEXT
    } else {
        SUBTLE
    };
    if resp.has_focus() {
        focus_ring(ui, rect, 4);
    }
    let shrink = if resp.is_pointer_button_down_on() { 0.3 } else { 0.25 };
    paint_icon(ui, rect.shrink(rect.width() * shrink), icon, color);
    resp.on_hover_text(label)
}

/// The white circular play/pause button of the player bar.
pub fn play_button(ui: &mut Ui, size: f32, playing: bool, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), sense);
    let label = if playing { "Pause" } else { "Play" };
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let r = if !enabled {
        size / 2.0
    } else if resp.is_pointer_button_down_on() {
        size / 2.0 - 2.0
    } else if resp.hovered() {
        size / 2.0 + 1.0
    } else {
        size / 2.0
    };
    ui.painter()
        .circle_filled(rect.center(), r, if enabled { TEXT } else { DISABLED });
    if resp.has_focus() {
        ui.painter()
            .circle_stroke(rect.center(), size / 2.0 + 3.0, Stroke::new(2.0, ACCENT));
    }
    let glyph = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.4));
    let icon = if playing { Icon::Pause } else { Icon::Play };
    // The play triangle's visual centre sits left of its box, so nudge it.
    let glyph = if playing { glyph } else { glyph.translate(vec2(size * 0.03, 0.0)) };
    paint_icon(ui, glyph, icon, BG);
    resp.on_hover_text(format!("{label} (Space)"))
}

/// Thin progress/volume bar: white fill that turns green with a knob on hover, drag or focus.
/// Arrow keys move it by `step` while focused.
pub fn bar(ui: &mut Ui, value: &mut f32, max: f32, step: f32, width: f32, enabled: bool, label: &str) -> Response {
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(width, 16.0), sense);
    let max = max.max(f32::EPSILON);
    if resp.is_pointer_button_down_on()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        *value = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) * max;
        resp.mark_changed();
    }
    if resp.has_focus() {
        let delta = ui.input(|i| {
            f32::from(i.key_pressed(egui::Key::ArrowRight)) - f32::from(i.key_pressed(egui::Key::ArrowLeft))
        });
        if delta != 0.0 {
            *value = (*value + delta * step).clamp(0.0, max);
            resp.mark_changed();
        }
    }
    let v = *value as f64;
    resp.widget_info(|| WidgetInfo::slider(enabled, v, label));

    let lit = enabled && (resp.hovered() || resp.is_pointer_button_down_on() || resp.has_focus());
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 4.0));
    let x = track.left() + track.width() * (*value / max).clamp(0.0, 1.0);
    let painter = ui.painter();
    painter.rect_filled(track, 2, TRACK);
    let done = Rect::from_min_max(track.min, pos2(x, track.max.y));
    let fill = match (enabled, lit) {
        (false, _) => DISABLED,
        (true, true) => ACCENT,
        (true, false) => TEXT,
    };
    painter.rect_filled(done, 2, fill);
    if lit {
        painter.circle_filled(pos2(x, track.center().y), 6.0, TEXT);
    }
    if resp.has_focus() {
        focus_ring(ui, rect.expand(2.0), 4);
    }
    resp.on_hover_text(label)
}

/// Square with the playlist's initial; the hue comes from the id so each playlist keeps its colour.
pub fn avatar(ui: &Ui, rect: Rect, id: i64, name: &str) {
    let hue = (id as f32 * 0.618_034).fract();
    let color: Color32 = egui::ecolor::Hsva::new(hue, 0.5, 0.42, 1.0).into();
    ui.painter().rect_filled(rect, 4, color);
    let initial = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        FontId::proportional(rect.height() * 0.45),
        TEXT,
    );
}
