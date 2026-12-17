//! The dnSpy-style dark and light themes of the original program, as an egui style and a palette of the brushes
//! the app draws with itself (panes, tree, timeline, status bar).

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Dark,
    Light,
}

/// The brushes of one theme, named as the original's `Dark.xaml` and `Light.xaml` name them.
#[derive(Clone, Copy)]
pub struct Palette {
    pub window: Color32,
    pub text: Color32,
    pub gray: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub popup: Color32,
    pub popup_border: Color32,
    pub menu_open: Color32,
    pub separator: Color32,
    pub glyph: Color32,
    pub status: Color32,
    pub tool: Color32,
    pub tool_border: Color32,
    pub title_active: Color32,
    pub title_inactive: Color32,
    pub grip_active: Color32,
    pub grip_inactive: Color32,
    pub document: Color32,
    pub tree: Color32,
    pub tree_hover: Color32,
    pub tree_selected: Color32,
    pub tree_selected_inactive: Color32,
    pub tree_selected_inactive_fg: Color32,
    pub tick: Color32,
    pub button: Color32,
    pub button_border: Color32,
    pub button_hover: Color32,
    pub field: Color32,
    pub field_border: Color32,
    pub field_hover_border: Color32,
    pub check: Color32,
    pub check_border: Color32,
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Palette {
    pub const DARK: Palette = Palette {
        window: c(0x2D2D30),
        text: c(0xF1F1F1),
        gray: c(0x999999),
        border: c(0x3F3F46),
        accent: c(0x007ACC),
        popup: c(0x1B1B1C),
        popup_border: c(0x333337),
        menu_open: c(0x1B1B1C),
        separator: c(0x333337),
        glyph: c(0x999999),
        status: c(0x007ACC),
        tool: c(0x252526),
        tool_border: c(0x3F3F46),
        title_active: c(0x007ACC),
        title_inactive: c(0x2D2D30),
        grip_active: c(0x59A8DE),
        grip_inactive: c(0x46464A),
        document: c(0x1E1E1E),
        tree: c(0x252526),
        tree_hover: c(0x3E3E40),
        tree_selected: c(0x3399FF),
        tree_selected_inactive: c(0x3F3F46),
        tree_selected_inactive_fg: c(0xF1F1F1),
        tick: c(0x78787F),
        button: c(0x3F3F46),
        button_border: c(0x555558),
        button_hover: c(0x4F4F56),
        field: c(0x333337),
        field_border: c(0x3F3F46),
        field_hover_border: c(0x5A5A5E),
        check: c(0x333337),
        check_border: c(0x6D6D70),
    };

    pub const LIGHT: Palette = Palette {
        window: c(0xEEEEF2),
        text: c(0x1E1E1E),
        gray: c(0xA2A4A5),
        border: c(0xCCCEDB),
        accent: c(0x007ACC),
        popup: c(0xF6F6F6),
        popup_border: c(0xCCCEDB),
        menu_open: c(0xF6F6F6),
        separator: c(0xCCCEDB),
        glyph: c(0x717171),
        status: c(0x007ACC),
        tool: c(0xF5F5F5),
        tool_border: c(0xCCCEDB),
        title_active: c(0x007ACC),
        title_inactive: c(0xEEEEF2),
        grip_active: c(0x59A8DE),
        grip_inactive: c(0xB4B4B8),
        document: c(0xFFFFFF),
        tree: c(0xF5F5F5),
        tree_hover: c(0xE5E5E5),
        tree_selected: c(0x3399FF),
        tree_selected_inactive: c(0xCCCEDB),
        tree_selected_inactive_fg: c(0x1E1E1E),
        tick: c(0xA6A8B2),
        button: c(0xECECF0),
        button_border: c(0xACACAC),
        button_hover: c(0xC9DEF5),
        field: c(0xFFFFFF),
        field_border: c(0xCCCEDB),
        field_hover_border: c(0x9A9A9E),
        check: c(0xFFFFFF),
        check_border: c(0x9A9A9E),
    };

    pub fn of(theme: Theme) -> &'static Palette {
        match theme {
            Theme::Dark => &Palette::DARK,
            Theme::Light => &Palette::LIGHT,
        }
    }

    /// The palette in force, as `apply` stored it.
    pub fn get(ctx: &egui::Context) -> Palette {
        ctx.data(|d| d.get_temp::<Palette>(egui::Id::NULL))
            .unwrap_or(Palette::DARK)
    }
}

/// Puts a theme's visuals, fonts and spacing on the context and remembers its palette.
pub fn apply(ctx: &egui::Context, theme: Theme) {
    let p = *Palette::of(theme);
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL, p));
    let mut v = if theme == Theme::Dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let flat = CornerRadius::ZERO;
    v.override_text_color = Some(p.text);
    v.panel_fill = p.tool;
    v.window_fill = p.popup;
    v.window_stroke = Stroke::new(1.0, p.popup_border);
    v.window_corner_radius = flat;
    v.menu_corner_radius = flat;
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow {
        offset: [2, 3],
        blur: 6,
        spread: 0,
        color: Color32::from_black_alpha(90),
    };
    v.extreme_bg_color = p.field;
    v.faint_bg_color = p.tool;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.tree_selected;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.slider_trailing_fill = true;
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.tool;
    w.noninteractive.weak_bg_fill = p.tool;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.bg_fill = p.button;
    w.inactive.weak_bg_fill = p.button;
    w.inactive.bg_stroke = Stroke::new(1.0, p.button_border);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.bg_fill = p.button_hover;
    w.hovered.weak_bg_fill = p.button_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p.field_hover_border);
    w.hovered.fg_stroke = Stroke::new(1.0, p.text);
    w.active.bg_fill = p.accent;
    w.active.weak_bg_fill = p.accent;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    w.open.bg_fill = p.menu_open;
    w.open.weak_bg_fill = p.menu_open;
    w.open.bg_stroke = Stroke::new(1.0, p.popup_border);
    for s in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        s.corner_radius = flat;
        s.expansion = 0.0;
    }
    ctx.set_visuals(v);

    ctx.all_styles_mut(|style| {
        // Segoe UI 9 pt is 12 px
        style.text_styles = [
            (
                TextStyle::Small,
                FontId::new(10.5, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(12.5, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(12.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Heading,
                FontId::new(15.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(11.5, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 2.0);
        style.spacing.interact_size = egui::vec2(22.0, 22.0);
        style.spacing.menu_margin = Margin::same(2);
        style.spacing.window_margin = Margin::same(6);
        style.spacing.scroll.bar_width = 10.0;
        style.spacing.scroll.floating = false;
        style.spacing.scroll.foreground_color = false;
        style.spacing.indent = 16.0;
        style.interaction.tooltip_delay = 0.5;
    });
}
