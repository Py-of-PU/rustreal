use egui::{
    Color32, CornerRadius, FontFamily, FontId, Response, RichText, Sense, Stroke, TextStyle, Ui,
    Vec2,
};

pub const BG_APP: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
pub const BG_PANEL: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1B);
pub const BG_HEADER: Color32 = Color32::from_rgb(0x22, 0x22, 0x22);
pub const BG_TOOLBAR: Color32 = Color32::from_rgb(0x25, 0x25, 0x25);
pub const BG_VIEWPORT: Color32 = Color32::from_rgb(0x10, 0x10, 0x10);
pub const BG_HOVER: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x2C);
pub const BG_ACTIVE: Color32 = Color32::from_rgb(0x35, 0x35, 0x35);
pub const BORDER: Color32 = Color32::from_rgb(0x0A, 0x0A, 0x0A);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2A);
pub const ACCENT: Color32 = Color32::from_rgb(0x3E, 0x7B, 0xF2);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(0x2A, 0x51, 0x9E);
pub const SELECTED: Color32 = Color32::from_rgb(0x2C, 0x53, 0x96);
pub const TEXT: Color32 = Color32::from_rgb(0xC6, 0xC6, 0xC6);
pub const TEXT_BRIGHT: Color32 = Color32::from_rgb(0xEC, 0xEC, 0xEC);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x8A, 0x8A, 0x8A);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x5E, 0x5E, 0x5E);
pub const OK: Color32 = Color32::from_rgb(0x5A, 0xB5, 0x6A);
pub const WARN: Color32 = Color32::from_rgb(0xD6, 0xA0, 0x44);
pub const ERR: Color32 = Color32::from_rgb(0xE0, 0x5A, 0x5A);

pub const SMALL: f32 = 11.0;
pub const BODY: f32 = 12.0;
pub const TAB_HEIGHT: f32 = 24.0;
pub const TOOLBAR_HEIGHT: f32 = 28.0;
pub const ROW_HEIGHT: f32 = 22.0;
pub const CONTROL_HEIGHT: f32 = 20.0;

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_PANEL;
        visuals.window_fill = BG_HEADER;
        visuals.extreme_bg_color = BG_VIEWPORT;
        visuals.faint_bg_color = BG_HEADER;
        visuals.override_text_color = Some(TEXT);
        visuals.window_stroke = Stroke::new(1.0, BORDER);
        visuals.window_corner_radius = CornerRadius::same(2);
        visuals.menu_corner_radius = CornerRadius::same(2);
        visuals.selection.bg_fill = SELECTED;
        visuals.selection.stroke = Stroke::new(1.0, TEXT_BRIGHT);
        visuals.hyperlink_color = ACCENT;
        visuals.warn_fg_color = WARN;
        visuals.error_fg_color = ERR;

        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = BG_PANEL;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_DIM);
        widgets.noninteractive.corner_radius = CornerRadius::same(2);

        widgets.inactive.bg_fill = BG_HEADER;
        widgets.inactive.weak_bg_fill = BG_HEADER;
        widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SOFT);
        widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        widgets.inactive.corner_radius = CornerRadius::same(2);

        widgets.hovered.bg_fill = BG_HOVER;
        widgets.hovered.weak_bg_fill = BG_HOVER;
        widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_BRIGHT);
        widgets.hovered.corner_radius = CornerRadius::same(2);

        widgets.active.bg_fill = BG_ACTIVE;
        widgets.active.weak_bg_fill = BG_ACTIVE;
        widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_DIM);
        widgets.active.fg_stroke = Stroke::new(1.0, TEXT_BRIGHT);
        widgets.active.corner_radius = CornerRadius::same(2);

        widgets.open.bg_fill = BG_HOVER;
        widgets.open.weak_bg_fill = BG_HOVER;
        widgets.open.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.open.fg_stroke = Stroke::new(1.0, TEXT_BRIGHT);

        style.visuals = visuals;
        style.spacing.item_spacing = Vec2::new(6.0, 3.0);
        style.spacing.button_padding = Vec2::new(6.0, 2.0);
        style.spacing.menu_margin = egui::Margin::same(4);
        style.spacing.indent = 12.0;
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.interact_size.y = CONTROL_HEIGHT;
        style.spacing.window_margin = egui::Margin::same(6);

        for (text_style, size) in [
            (TextStyle::Small, SMALL),
            (TextStyle::Body, BODY),
            (TextStyle::Button, BODY),
            (TextStyle::Heading, 16.0),
            (TextStyle::Monospace, 11.5),
        ] {
            let font = FontId::new(size, font_family(text_style.clone()));
            style.text_styles.insert(text_style, font);
        }
    });
}

fn font_family(style: TextStyle) -> FontFamily {
    match style {
        TextStyle::Monospace => FontFamily::Monospace,
        _ => FontFamily::Proportional,
    }
}

pub fn accent_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).size(BODY))
        .fill(ACCENT)
        .stroke(Stroke::new(1.0, ACCENT))
        .corner_radius(CornerRadius::same(2))
}

pub fn tool_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(TEXT).size(BODY))
        .fill(BG_HEADER)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(2))
}

/// One compact panel toolbar row, matching the atelier panel chrome.
pub fn toolbar(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(BG_PANEL)
        .inner_margin(egui::Margin::symmetric(4, 2))
        .show(ui, |ui| {
            ui.set_height(TOOLBAR_HEIGHT - 4.0);
            ui.horizontal_centered(add_contents);
        });
    divider(ui);
}

/// Clickable tree/list row with selection and hover highlight.
pub fn list_row(
    ui: &mut Ui,
    selected: bool,
    hovered_hint: Option<&str>,
    content: impl FnOnce(&mut Ui),
) -> Response {
    let height = ROW_HEIGHT;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(2), SELECTED);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(2), BG_HOVER);
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(4.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    content(&mut child);
    if let Some(hint) = hovered_hint {
        response.clone().on_hover_text(hint);
    }
    response
}

pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, BORDER);
}
