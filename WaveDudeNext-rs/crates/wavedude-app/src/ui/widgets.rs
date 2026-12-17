//! Small widgets in the original's look: flat icon buttons, menu entries with an icon column, pane headers.

use crate::icons::{self, Icon};
use crate::theme::Palette;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Response, Sense, Ui, Vec2};

/// A flat square button showing an icon, with a tooltip; highlighted on hover and while `on`.
pub fn icon_button(ui: &mut Ui, icon: &Icon, tip: &str, enabled: bool, on: bool) -> Response {
    let tip = crate::i18n::tr(tip);
    let tip = tip.as_str();
    let p = Palette::get(ui.ctx());
    let size = Vec2::new(icon.size().x.max(14.0) + 8.0, 22.0).max(Vec2::splat(22.0));
    let (rect, r) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        if on {
            ui.painter().rect_filled(rect, 0.0, p.accent);
        } else if r.hovered() && enabled {
            ui.painter().rect_filled(rect, 0.0, p.button_hover);
        }
        let colour = if !enabled {
            p.gray.gamma_multiply(0.6)
        } else if on {
            Color32::WHITE
        } else {
            p.text
        };
        icon.paint(ui, rect, colour);
    }
    if tip.is_empty() {
        r
    } else {
        r.on_hover_text(tip)
    }
}

/// A button with an icon and a label, as the project toolbar has.
pub fn text_icon_button(
    ui: &mut Ui,
    icon: &Icon,
    badge: bool,
    text: &str,
    tip: &str,
    drop_down: bool,
) -> Response {
    let p = Palette::get(ui.ctx());
    let (text, tip) = (crate::i18n::tr(text), crate::i18n::tr(tip));
    let (text, tip) = (text.as_str(), tip.as_str());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(12.5), p.text);
    let arrow = if drop_down { 14.0 } else { 0.0 };
    let width = 6.0 + 16.0 + 4.0 + galley.size().x + 6.0 + arrow;
    let (rect, r) = ui.allocate_exact_size(Vec2::new(width, 23.0), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, 0.0, p.button_hover);
    }
    let ic = Rect::from_min_size(
        Pos2::new(rect.left() + 6.0, rect.center().y - 8.0),
        Vec2::splat(16.0),
    );
    icon.paint(ui, ic, p.text);
    if badge {
        icons::PLUS_BADGE.paint(ui, ic, p.text);
    }
    ui.painter().galley(
        Pos2::new(ic.right() + 4.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.text,
    );
    if drop_down {
        let a = Rect::from_center_size(
            Pos2::new(rect.right() - 9.0, rect.center().y),
            icons::DROP_DOWN.size(),
        );
        icons::DROP_DOWN.paint(ui, a, p.text);
    }
    if tip.is_empty() {
        r
    } else {
        r.on_hover_text(tip)
    }
}

/// An entry of a menu: the icon (or a check mark, when `checked` is given and true) in the icon column, the text, the
/// shortcut at the right.
pub fn menu_item(
    ui: &mut Ui,
    icon: Option<&Icon>,
    text: &str,
    shortcut: &str,
    enabled: bool,
    checked: Option<bool>,
) -> Response {
    let text = crate::i18n::tr(text);
    let text = text.as_str();
    let p = Palette::get(ui.ctx());
    let tint = if enabled {
        p.glyph
    } else {
        p.gray.gamma_multiply(0.5)
    };
    let blank = icons::BLANK;
    let img = match (checked, icon) {
        (Some(true), _) => icons::CHECK.image_sized(Vec2::splat(12.0), p.accent),
        (Some(false), _) => blank.image(tint),
        (None, Some(i)) => i.image(tint),
        (None, None) => blank.image(tint),
    };
    let mut b = egui::Button::image_and_text(img, text)
        .frame(false)
        .gap(8.0);
    if !shortcut.is_empty() {
        b = b.shortcut_text(shortcut);
    }
    ui.add_enabled(enabled, b)
}

/// A submenu entry with an icon.
pub fn sub_menu<R>(
    ui: &mut Ui,
    icon: Option<&Icon>,
    text: &str,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let text = crate::i18n::tr(text);
    let text = text.as_str();
    let p = Palette::get(ui.ctx());
    let blank = icons::BLANK;
    let img = icon.unwrap_or(&blank).image(p.glyph);
    egui::containers::menu::SubMenuButton::from_button(
        egui::Button::image_and_text(img, text)
            .frame(false)
            .gap(8.0),
    )
    .ui(ui, content)
    .1
    .map(|r| r.inner)
}

/// A pane's header: the title on the active pane's accent, with its grip and buttons.
/// Returns true when the close button was pressed.
pub fn pane_header(ui: &mut Ui, title: &str, active: bool) -> bool {
    let title_key = title;
    let title = crate::i18n::tr(title);
    let title = title.as_str();
    let p = Palette::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    let (bg, fg, grip) = if active {
        (p.title_active, Color32::WHITE, p.grip_active)
    } else {
        (p.title_inactive, p.text, p.grip_inactive)
    };
    ui.painter().rect_filled(rect, 0.0, bg);
    let galley = ui
        .painter()
        .layout_no_wrap(title.to_string(), FontId::proportional(12.5), fg);
    let tw = galley.size().x;
    ui.painter().galley(
        Pos2::new(rect.left() + 4.0, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    // the dotted grip between the title and the buttons
    let (x0, x1) = (rect.left() + 4.0 + tw + 8.0, rect.right() - 44.0);
    let mut x = x0;
    while x + 3.0 < x1 {
        for (dy, dx) in [(-2.0, 0.0), (0.0, 2.0)] {
            let r = Rect::from_min_size(
                Pos2::new((x + dx).round(), (rect.center().y + dy).round()),
                Vec2::splat(1.0),
            );
            ui.painter().rect_filled(r, 0.0, grip);
        }
        x += 4.0;
    }
    let btn = |x: f32| {
        Rect::from_center_size(
            Pos2::new(rect.right() - x, rect.center().y),
            Vec2::new(20.0, 20.0),
        )
    };
    let (drop_r, close_r) = (btn(32.0), btn(12.0));
    let mut closed = false;
    for (r, icon, is_close) in [
        (drop_r, &icons::DROP_DOWN, false),
        (close_r, &icons::CLOSE, true),
    ] {
        let resp = ui.interact(
            r,
            ui.scope_id().with(("pane-btn", title_key, is_close)),
            Sense::click(),
        );
        if resp.hovered() {
            ui.painter().rect_filled(
                r,
                0.0,
                if active {
                    p.accent.gamma_multiply(1.4)
                } else {
                    p.button_hover
                },
            );
        }
        icon.paint(ui, r, fg);
        if is_close && resp.clicked() {
            closed = true;
        }
    }
    closed
}

/// Paints text turned a quarter counter-clockwise (reading bottom to top), centred on `centre`.
pub fn rotated_text(ui: &Ui, centre: Pos2, text: &str, font: FontId, colour: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, colour);
    let size = galley.size();
    // a text shape turns about its top-left corner, which then ends up at the bottom of the turned text
    let pos = Pos2::new(centre.x - size.y / 2.0, centre.y + size.x / 2.0);
    ui.painter().add(
        egui::epaint::TextShape::new(pos, galley, colour).with_angle(-std::f32::consts::FRAC_PI_2),
    );
}

/// A turning ring: a faint track with an arc going round it. With a `progress` (0 to 1) the arc also stays as long
/// as the share done, so that the ring says how far a run is as well as that it is alive. Asks for repaints.
pub fn spinner(ui: &Ui, centre: Pos2, radius: f32, colour: Color32, progress: Option<f32>) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let width = (radius / 5.0).max(1.5);
    ui.painter().circle_stroke(
        centre,
        radius,
        egui::Stroke::new(width, colour.gamma_multiply(0.25)),
    );
    let arc = |from: f32, sweep: f32, stroke: egui::Stroke| {
        let n = ((sweep.abs() / TAU) * 48.0).ceil().max(2.0) as usize;
        let points: Vec<Pos2> = (0..=n)
            .map(|k| {
                let a = from + sweep * k as f32 / n as f32;
                centre + Vec2::new(a.cos(), a.sin()) * radius
            })
            .collect();
        ui.painter().add(egui::Shape::line(points, stroke));
    };
    let t = ui.input(|i| i.time) as f32;
    match progress {
        Some(p) => {
            arc(
                -FRAC_PI_2,
                TAU * p.clamp(0.0, 1.0),
                egui::Stroke::new(width, colour.gamma_multiply(0.55)),
            );
            arc(t * TAU * 0.9, TAU * 0.2, egui::Stroke::new(width, colour));
        }
        None => arc(t * TAU * 0.9, TAU * 0.28, egui::Stroke::new(width, colour)),
    }
    ui.ctx().request_repaint();
}
