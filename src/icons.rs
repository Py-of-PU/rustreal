use egui::{Color32, ColorImage, TextureHandle, TextureOptions, Ui, Vec2};
use std::collections::BTreeMap;

macro_rules! icon_list {
    ($($name:literal),* $(,)?) => {
        pub const NAMES: &[&str] = &[$($name),*];
        fn raw(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../assets/icons/", $name, ".png"))),)*
                _ => None,
            }
        }
    };
}

icon_list![
    "add",
    "box",
    "character",
    "cone",
    "cpp",
    "cube",
    "eye",
    "folder",
    "gear",
    "level",
    "light",
    "material",
    "pause",
    "play",
    "save",
    "sequence",
    "sphere",
    "trash",
];

pub struct IconSet {
    textures: BTreeMap<&'static str, TextureHandle>,
}

impl IconSet {
    pub fn load(ctx: &egui::Context) -> Self {
        let mut textures = BTreeMap::new();
        for name in NAMES {
            let Some(bytes) = raw(name) else { continue };
            let Ok(image) = image::load_from_memory(bytes) else {
                continue;
            };
            let rgba = image.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            let handle = ctx.load_texture(format!("icon/{name}"), color, TextureOptions::LINEAR);
            textures.insert(*name, handle);
        }
        if let Ok(image) = image::load_from_memory(crate::appicon::APP_ICON_PNG) {
            let resized = image::imageops::resize(
                &image.to_rgba8(),
                128,
                128,
                image::imageops::FilterType::Lanczos3,
            );
            let color = ColorImage::from_rgba_unmultiplied([128, 128], resized.as_raw());
            textures.insert(
                "app",
                ctx.load_texture("icon/app", color, TextureOptions::LINEAR),
            );
        }
        Self { textures }
    }

    pub fn get(&self, name: &str) -> Option<&TextureHandle> {
        self.textures.get(name)
    }

    /// Row icon: drawn when the texture exists, otherwise an empty slot.
    pub fn show(&self, ui: &mut Ui, name: &str, size: f32, tint: Color32) {
        if let Some(texture) = self.get(name) {
            ui.add(
                egui::Image::new(egui::load::SizedTexture::new(
                    texture.id(),
                    Vec2::splat(size),
                ))
                .tint(tint),
            );
        } else {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
            ui.painter().rect_filled(rect, 2, tint.gamma_multiply(0.15));
        }
    }

    pub fn button(
        &self,
        ui: &mut Ui,
        name: &str,
        size: f32,
        tint: Color32,
        tip: &str,
        selected: bool,
    ) -> egui::Response {
        let padding = 4.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::splat(size + padding * 2.0), egui::Sense::click());
        let fill = if selected {
            crate::theme::SELECTED
        } else if response.hovered() {
            crate::theme::BG_HOVER
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 3, fill);
        if let Some(texture) = self.get(name) {
            let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(size));
            ui.painter().image(
                texture.id(),
                icon_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                tint,
            );
        }
        response.on_hover_text(tip)
    }
}
