use std::path::PathBuf;

use egui::{Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Vec2};

use crate::icons::IconSet;
use crate::project::{self, ProjectFormat, RecentEntry, RecentStore, TEMPLATES, VERSION};
use crate::theme::{self, *};

pub struct StartupState {
    pub projects: Vec<RecentEntry>,
    pub recent: RecentStore,
    pub search: String,
    pub show_new: bool,
    pub new_name: String,
    pub new_location: String,
    pub new_template: String,
    pub new_format: ProjectFormat,
    pub error: Option<String>,
    pub delete_confirm: Option<PathBuf>,
}

pub enum StartupAction {
    None,
    Open(PathBuf),
    Create {
        name: String,
        location: PathBuf,
        template: String,
        format: ProjectFormat,
    },
    Browse,
    OpenFile,
    ImportUnreal,
}

impl StartupState {
    pub fn new() -> Self {
        let recent = RecentStore::load();
        let mut state = Self {
            projects: project::list_projects(&project::projects_root()),
            recent,
            search: String::new(),
            show_new: false,
            new_name: String::new(),
            new_location: project::projects_root().to_string_lossy().to_string(),
            new_template: TEMPLATES[1].to_string(),
            new_format: ProjectFormat::Rrpf,
            error: None,
            delete_confirm: None,
        };
        state.merge_recent();
        state.sync_recent_times();
        state
    }

    fn merge_recent(&mut self) {
        for entry in self.recent.projects.clone() {
            if self
                .projects
                .iter()
                .any(|project| project.path == entry.path)
            {
                continue;
            }
            if PathBuf::from(&entry.path).exists() {
                self.projects.push(entry);
            }
        }
        self.projects
            .sort_by(|a, b| b.last_opened.cmp(&a.last_opened));
    }

    fn sync_recent_times(&mut self) {
        for entry in &mut self.projects {
            if let Some(recent) = self
                .recent
                .projects
                .iter()
                .find(|recent| recent.path == entry.path)
            {
                if !recent.format.is_empty() {
                    entry.format = recent.format.clone();
                }
            }
        }
    }

    pub fn refresh(&mut self) {
        self.projects = project::list_projects(&project::projects_root());
        self.recent = RecentStore::load();
        self.merge_recent();
        self.sync_recent_times();
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, icons: &IconSet) -> StartupAction {
        let ctx = ui.ctx().clone();
        let mut action = StartupAction::None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_APP))
            .show(ui, |ui| {
                self.top_bar(ui, icons);
                self.browser(ui, icons, &mut action);
            });

        if self.show_new {
            self.new_project_window(&ctx, icons, &mut action);
        }
        if let Some(path) = self.delete_confirm.clone() {
            self.delete_window(&ctx, &path);
        }
        action
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 52.0));
        ui.allocate_rect(rect, Sense::hover());
        ui.painter().rect_filled(rect, 0, BG_APP);
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, BORDER),
        );
        let mut bar = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(16.0, 8.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        let logo = Rect::from_min_size(bar.cursor().min, Vec2::splat(32.0));
        if let Some(texture) = icons.get("app") {
            bar.painter().image(
                texture.id(),
                logo,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        bar.add_space(38.0);
        bar.vertical(|ui| {
            ui.label(
                RichText::new("rustreal")
                    .size(16.0)
                    .color(TEXT_BRIGHT)
                    .strong(),
            );
            ui.label(
                RichText::new(format!("Rust editor · {VERSION}"))
                    .size(10.0)
                    .color(TEXT_FAINT),
            );
        });
        bar.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "{} project{}",
                    self.projects.len(),
                    if self.projects.len() == 1 { "" } else { "s" }
                ))
                .size(SMALL)
                .color(TEXT_FAINT),
            );
        });
        ui.advance_cursor_after_rect(rect);
    }

    fn browser(&mut self, ui: &mut egui::Ui, icons: &IconSet, action: &mut StartupAction) {
        let mut main_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(
                    ui.available_rect_before_wrap()
                        .shrink2(Vec2::new(18.0, 12.0)),
                )
                .layout(Layout::top_down(Align::Min)),
        );

        main_ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Projects")
                        .size(22.0)
                        .color(TEXT_BRIGHT)
                        .strong(),
                );
                ui.label(
                    RichText::new(
                        "Unreal Engine projects and binary .rrpf projects on this computer",
                    )
                    .size(SMALL)
                    .color(TEXT_DIM),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(accent_button("+ New Project")).clicked() {
                    self.show_new = true;
                    self.error = None;
                }
                if ui.add(theme::tool_button("Import .uproject…")).clicked() {
                    *action = StartupAction::ImportUnreal;
                }
                if ui.add(theme::tool_button("Open Project…")).clicked() {
                    *action = StartupAction::OpenFile;
                }
            });
        });
        main_ui.add_space(10.0);

        // Compact atelier-style toolbar.
        theme::toolbar(&mut main_ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search projects")
                    .desired_width(260.0)
                    .margin(Vec2::new(4.0, 2.0)),
            );
            if ui.add(theme::tool_button("Refresh")).clicked() {
                self.refresh();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("RRPF = single binary file")
                        .size(10.0)
                        .color(TEXT_FAINT),
                );
            });
        });
        main_ui.add_space(8.0);

        let query = self.search.to_lowercase();
        let filtered: Vec<RecentEntry> = self
            .projects
            .iter()
            .filter(|entry| {
                query.is_empty()
                    || entry.name.to_lowercase().contains(&query)
                    || entry.path.to_lowercase().contains(&query)
                    || entry.format.to_lowercase().contains(&query)
            })
            .cloned()
            .collect();

        if filtered.is_empty() {
            self.empty_state(&mut main_ui, icons);
            return;
        }

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut main_ui, |ui| {
                let card_width = 236.0;
                let spacing = 12.0;
                let columns = ((ui.available_width() + spacing) / (card_width + spacing))
                    .floor()
                    .max(1.0) as usize;
                let mut index = 0;
                while index < filtered.len() {
                    ui.horizontal(|ui| {
                        for _ in 0..columns {
                            if index >= filtered.len() {
                                break;
                            }
                            let entry = filtered[index].clone();
                            index += 1;
                            if let Some(clicked) = self.project_card(ui, &entry, icons) {
                                *action = clicked;
                            }
                        }
                    });
                    ui.add_space(spacing);
                }
            });
    }

    fn project_card(
        &mut self,
        ui: &mut egui::Ui,
        entry: &RecentEntry,
        icons: &IconSet,
    ) -> Option<StartupAction> {
        let mut action = None;
        let width = 236.0;
        let height = 186.0;
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
        let hovered = response.hovered();
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(3),
            if hovered { BG_HEADER } else { BG_PANEL },
        );
        ui.painter().rect_stroke(
            rect,
            3,
            Stroke::new(1.0, if hovered { ACCENT_DIM } else { BORDER }),
            egui::StrokeKind::Inside,
        );

        let thumb = Rect::from_min_size(rect.min + Vec2::splat(1.0), Vec2::new(width - 2.0, 104.0));
        let (top, bottom) = template_colors(&entry.template);
        paint_gradient(ui.painter(), thumb, top, bottom);
        icon_centered(
            ui,
            thumb,
            icons,
            if entry.format.eq_ignore_ascii_case("RRPF") {
                "save"
            } else {
                template_icon(&entry.template)
            },
            34.0,
            Color32::from_white_alpha(220),
        );

        // Format badge.
        let badge = Rect::from_min_size(
            thumb.left_top() + Vec2::new(8.0, 8.0),
            Vec2::new(54.0, 18.0),
        );
        ui.painter()
            .rect_filled(badge, 2, Color32::from_black_alpha(160));
        ui.painter().text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            if entry.format.is_empty() {
                "Unreal"
            } else {
                &entry.format
            },
            egui::FontId::proportional(9.0),
            if entry.format.eq_ignore_ascii_case("RRPF") {
                Color32::from_rgb(0x8A, 0xB8, 0xFF)
            } else {
                TEXT_DIM
            },
        );

        ui.painter().text(
            rect.min + Vec2::new(10.0, 112.0),
            egui::Align2::LEFT_TOP,
            &entry.name,
            egui::FontId::proportional(13.0),
            TEXT_BRIGHT,
        );
        ui.painter().text(
            rect.min + Vec2::new(10.0, 132.0),
            egui::Align2::LEFT_TOP,
            format!(
                "{}  ·  {}",
                entry.template,
                project::format_stamp(entry.last_opened)
            ),
            egui::FontId::proportional(SMALL),
            TEXT_DIM,
        );
        ui.painter().text(
            rect.min + Vec2::new(10.0, 150.0),
            egui::Align2::LEFT_TOP,
            shorten(&entry.path, 34),
            egui::FontId::proportional(10.0),
            TEXT_FAINT,
        );

        if hovered {
            let open = Rect::from_min_size(
                rect.min + Vec2::new(width - 84.0, 108.0),
                Vec2::new(74.0, 20.0),
            );
            ui.painter().rect_filled(open, 2, ACCENT);
            ui.painter().text(
                open.center(),
                egui::Align2::CENTER_CENTER,
                "Open",
                egui::FontId::proportional(SMALL),
                Color32::WHITE,
            );
        }

        if response.clicked() {
            action = Some(StartupAction::Open(PathBuf::from(&entry.path)));
        }
        response.context_menu(|ui| {
            if ui.button("Open").clicked() {
                action = Some(StartupAction::Open(PathBuf::from(&entry.path)));
                ui.close();
            }
            if ui.button("Show in Finder").clicked() {
                let _ = std::process::Command::new("open").arg(&entry.path).spawn();
                ui.close();
            }
            if ui.button("Delete Project…").clicked() {
                self.delete_confirm = Some(PathBuf::from(&entry.path));
                ui.close();
            }
        });
        action
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        let height = (ui.available_height() - 12.0).max(220.0);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let painter = ui.painter().clone();
        painter.rect_filled(rect, 4, BG_PANEL);
        painter.rect_stroke(rect, 4, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
        let center = egui::pos2(rect.center().x, rect.center().y - 30.0);
        icon_centered(
            ui,
            Rect::from_center_size(center + Vec2::new(0.0, -34.0), Vec2::splat(48.0)),
            icons,
            "level",
            42.0,
            TEXT_FAINT,
        );
        painter.text(
            center + Vec2::new(0.0, 36.0),
            egui::Align2::CENTER_CENTER,
            "No projects yet",
            egui::FontId::proportional(15.0),
            TEXT_BRIGHT,
        );
        painter.text(
            center + Vec2::new(0.0, 58.0),
            egui::Align2::CENTER_CENTER,
            "Create a binary .rrpf project or import an existing .uproject",
            egui::FontId::proportional(SMALL),
            TEXT_DIM,
        );
        let button_rect =
            Rect::from_center_size(center + Vec2::new(0.0, 98.0), Vec2::new(150.0, 28.0));
        let response = ui.interact(button_rect, ui.scope_id().with("empty_new"), Sense::click());
        painter.rect_filled(
            button_rect,
            3,
            if response.hovered() {
                ACCENT
            } else {
                ACCENT_DIM
            },
        );
        painter.text(
            button_rect.center(),
            egui::Align2::CENTER_CENTER,
            "+ New Project",
            egui::FontId::proportional(BODY),
            Color32::WHITE,
        );
        if response.clicked() {
            self.show_new = true;
        }
    }

    fn new_project_window(
        &mut self,
        ctx: &egui::Context,
        icons: &IconSet,
        action: &mut StartupAction,
    ) {
        let mut open = true;
        egui::Window::new("New Project")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(620.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add_space(2.0);
                ui.label(RichText::new("Project name").size(SMALL).color(TEXT_DIM));
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_name)
                        .hint_text("MyProject")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(6.0);
                ui.label(RichText::new("Location").size(SMALL).color(TEXT_DIM));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_location)
                            .desired_width(ui.available_width() - 82.0),
                    );
                    if ui.add(theme::tool_button("Browse…")).clicked() {
                        *action = StartupAction::Browse;
                    }
                });

                ui.add_space(10.0);
                ui.label(RichText::new("Project format").size(SMALL).color(TEXT_DIM));
                ui.horizontal(|ui| {
                    for format in ProjectFormat::ALL {
                        let selected = self.new_format == format;
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::new(292.0, 62.0), Sense::click());
                        ui.painter().rect_filled(
                            rect,
                            3,
                            if selected { SELECTED } else { BG_PANEL },
                        );
                        ui.painter().rect_stroke(
                            rect,
                            3,
                            Stroke::new(1.0, if selected { ACCENT } else { BORDER }),
                            egui::StrokeKind::Inside,
                        );
                        icon_centered(
                            ui,
                            Rect::from_min_size(rect.min + Vec2::new(8.0, 12.0), Vec2::splat(28.0)),
                            icons,
                            if format == ProjectFormat::Rrpf {
                                "save"
                            } else {
                                "level"
                            },
                            22.0,
                            if selected { Color32::WHITE } else { TEXT_DIM },
                        );
                        ui.painter().text(
                            rect.min + Vec2::new(46.0, 10.0),
                            egui::Align2::LEFT_TOP,
                            format.label(),
                            egui::FontId::proportional(12.0),
                            if selected { TEXT_BRIGHT } else { TEXT },
                        );
                        ui.painter().text(
                            rect.min + Vec2::new(46.0, 28.0),
                            egui::Align2::LEFT_TOP,
                            if format == ProjectFormat::Rrpf {
                                "Single binary file: map, scripts, animations, images"
                            } else {
                                "UE-compatible folder: .uproject, Content, GVAS"
                            },
                            egui::FontId::proportional(9.0),
                            if selected {
                                Color32::from_white_alpha(210)
                            } else {
                                TEXT_FAINT
                            },
                        );
                        if response.clicked() {
                            self.new_format = format;
                        }
                    }
                });

                ui.add_space(10.0);
                ui.label(RichText::new("Template").size(SMALL).color(TEXT_DIM));
                ui.horizontal(|ui| {
                    for name in TEMPLATES {
                        let selected = self.new_template == name;
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::new(190.0, 84.0), Sense::click());
                        ui.painter().rect_filled(
                            rect,
                            3,
                            if selected { SELECTED } else { BG_PANEL },
                        );
                        ui.painter().rect_stroke(
                            rect,
                            3,
                            Stroke::new(1.0, if selected { ACCENT } else { BORDER }),
                            egui::StrokeKind::Inside,
                        );
                        let (top, bottom) = template_colors(name);
                        paint_gradient(
                            ui.painter(),
                            Rect::from_min_size(
                                rect.min + Vec2::splat(6.0),
                                Vec2::new(178.0, 48.0),
                            ),
                            top,
                            bottom,
                        );
                        icon_centered(
                            ui,
                            Rect::from_min_size(
                                rect.min + Vec2::splat(6.0),
                                Vec2::new(178.0, 48.0),
                            ),
                            icons,
                            template_icon(name),
                            24.0,
                            Color32::WHITE,
                        );
                        ui.painter().text(
                            rect.min + Vec2::new(8.0, 62.0),
                            egui::Align2::LEFT_TOP,
                            name,
                            egui::FontId::proportional(12.0),
                            if selected { TEXT_BRIGHT } else { TEXT },
                        );
                        if response.clicked() {
                            self.new_template = name.to_string();
                        }
                    }
                });

                if let Some(error) = &self.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(error).size(SMALL).color(ERR));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(theme::accent_button("Create Project")).clicked() {
                        let name = self.new_name.trim().to_string();
                        if name.is_empty() {
                            self.error = Some("Project name is required".to_string());
                        } else {
                            *action = StartupAction::Create {
                                name,
                                location: PathBuf::from(self.new_location.trim()),
                                template: self.new_template.clone(),
                                format: self.new_format,
                            };
                        }
                    }
                    if ui.add(theme::tool_button("Cancel")).clicked() {
                        self.show_new = false;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let preview = if self.new_name.trim().is_empty() {
                            self.new_location.clone()
                        } else if self.new_format == ProjectFormat::Rrpf {
                            format!(
                                "{}/{}.rrpf",
                                self.new_location.trim_end_matches('/'),
                                self.new_name.trim()
                            )
                        } else {
                            format!(
                                "{}/{}",
                                self.new_location.trim_end_matches('/'),
                                self.new_name.trim()
                            )
                        };
                        ui.label(RichText::new(preview).size(10.0).color(TEXT_FAINT));
                    });
                });
            });
        if !open {
            self.show_new = false;
        }
    }

    fn delete_window(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        let mut open = true;
        egui::Window::new("Delete Project")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("This project will be deleted permanently:")
                        .size(BODY)
                        .color(TEXT),
                );
                ui.label(
                    RichText::new(path.to_string_lossy())
                        .size(SMALL)
                        .color(WARN),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(accent_button("Delete")).clicked() {
                        if path.is_dir() {
                            let _ = std::fs::remove_dir_all(path);
                        } else {
                            let _ = std::fs::remove_file(path);
                        }
                        self.delete_confirm = None;
                        self.refresh();
                    }
                    if ui.add(tool_button("Cancel")).clicked() {
                        self.delete_confirm = None;
                    }
                });
            });
        if !open {
            self.delete_confirm = None;
        }
    }
}

fn icon_centered(
    ui: &mut egui::Ui,
    rect: Rect,
    icons: &IconSet,
    name: &str,
    size: f32,
    tint: Color32,
) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_center_size(
                rect.center(),
                Vec2::splat(size * 1.5),
            ))
            .layout(Layout::centered_and_justified(egui::Direction::TopDown)),
    );
    icons.show(&mut child, name, size, tint);
}

fn template_icon(template: &str) -> &'static str {
    match template {
        "Third Person" => "character",
        "Archviz" => "material",
        _ => "level",
    }
}

fn template_colors(template: &str) -> (Color32, Color32) {
    match template {
        "Third Person" => (
            Color32::from_rgb(0x2A, 0x3B, 0x5E),
            Color32::from_rgb(0x18, 0x22, 0x38),
        ),
        "Archviz" => (
            Color32::from_rgb(0x5A, 0x40, 0x2E),
            Color32::from_rgb(0x2A, 0x1E, 0x16),
        ),
        _ => (
            Color32::from_rgb(0x2E, 0x3A, 0x4E),
            Color32::from_rgb(0x17, 0x1C, 0x26),
        ),
    }
}

fn paint_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    let base = mesh.vertices.len() as u32;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_top(),
        uv: egui::Pos2::ZERO,
        color: top,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_top(),
        uv: egui::Pos2::ZERO,
        color: top,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_bottom(),
        uv: egui::Pos2::ZERO,
        color: bottom,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_bottom(),
        uv: egui::Pos2::ZERO,
        color: bottom,
    });
    mesh.indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    painter.add(egui::Shape::mesh(mesh));
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let tail: String = text
        .chars()
        .rev()
        .take(max.saturating_sub(2))
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("…{tail}")
}
