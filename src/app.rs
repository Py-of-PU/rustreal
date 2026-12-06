use std::path::PathBuf;

use crate::cpp::Severity;
use crate::editor::EditorState;
use crate::icons::IconSet;
use crate::project::{self, Project, ProjectFormat, RecentStore};
use crate::startup::{StartupAction, StartupState};
use crate::theme::{self, *};

enum Screen {
    Startup,
    Editor,
}

pub struct RustrealApp {
    icons: IconSet,
    screen: Screen,
    startup: StartupState,
    editor: Option<EditorState>,
    toast: Option<(String, Severity, f64)>,
    frames: u64,
    screenshot_requested: bool,
    boot_done: bool,
}

impl RustrealApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let icons = IconSet::load(&cc.egui_ctx);
        let mut app = Self {
            icons,
            screen: Screen::Startup,
            startup: StartupState::new(),
            editor: None,
            toast: None,
            frames: 0,
            screenshot_requested: false,
            boot_done: false,
        };
        if let Some(path) = std::env::args().nth(1) {
            let path = PathBuf::from(path);
            if path.exists() {
                app.open_project(path);
            }
        }
        app
    }

    fn open_project(&mut self, path: PathBuf) {
        match Project::open(&path) {
            Ok(project) => {
                let mut recent = RecentStore::load();
                recent.touch(&project);
                self.startup.refresh();
                let note = project.map_import_note.clone();
                let mut editor = EditorState::new(project);
                editor.log(Severity::Note, format!("Opened {}", path.display()));
                if let Some(note) = note {
                    editor.log(Severity::Note, note);
                }
                self.editor = Some(editor);
                self.screen = Screen::Editor;
            }
            Err(err) => self.notify(format!("Could not open project: {err}"), Severity::Error),
        }
    }

    fn create_project(
        &mut self,
        name: String,
        location: PathBuf,
        template: String,
        format: ProjectFormat,
    ) {
        if let Err(err) = std::fs::create_dir_all(&location) {
            self.notify(format!("Could not create folder: {err}"), Severity::Error);
            return;
        }
        match Project::create(&name, &location, &template, format) {
            Ok(project) => {
                let mut recent = RecentStore::load();
                recent.touch(&project);
                self.startup.show_new = false;
                self.startup.new_name.clear();
                self.startup.refresh();
                let mut editor = EditorState::new(project);
                editor.log(
                    Severity::Note,
                    format!(
                        "Created project “{}” from {} template ({})",
                        name,
                        template,
                        format.label()
                    ),
                );
                self.editor = Some(editor);
                self.screen = Screen::Editor;
                self.notify("Project created".to_string(), Severity::Note);
            }
            Err(err) => {
                self.startup.error = Some(err.clone());
                self.notify(err, Severity::Error);
            }
        }
    }

    fn notify(&mut self, text: String, level: Severity) {
        self.toast = Some((text, level, 4.0));
    }

    fn handle_startup_action(&mut self, action: StartupAction) {
        match action {
            StartupAction::None => {}
            StartupAction::Open(path) => self.open_project(path),
            StartupAction::Create {
                name,
                location,
                template,
                format,
            } => self.create_project(name, location, template, format),
            StartupAction::Browse => {
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("Project folder or new project location")
                    .set_directory(project::projects_root())
                    .pick_folder()
                {
                    let has_uproject = std::fs::read_dir(&folder)
                        .map(|entries| {
                            entries.flatten().any(|entry| {
                                entry.path().extension().and_then(|ext| ext.to_str())
                                    == Some("uproject")
                            })
                        })
                        .unwrap_or(false);
                    let has_rrpf = std::fs::read_dir(&folder)
                        .map(|entries| {
                            entries.flatten().any(|entry| {
                                entry.path().extension().and_then(|ext| ext.to_str())
                                    == Some("rrpf")
                            })
                        })
                        .unwrap_or(false);
                    if has_uproject || has_rrpf {
                        self.open_project(folder);
                    } else {
                        self.startup.new_location = folder.to_string_lossy().to_string();
                        self.startup.show_new = true;
                    }
                }
            }
            StartupAction::OpenFile => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Open rustreal or Unreal project")
                    .add_filter("rustreal project", &["rrpf"])
                    .add_filter("Unreal project", &["uproject"])
                    .pick_file()
                {
                    self.open_project(path);
                }
            }
            StartupAction::ImportUnreal => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Import Unreal Engine project")
                    .add_filter("Unreal project", &["uproject"])
                    .pick_file()
                {
                    self.open_project(path);
                }
            }
        }
    }
}

impl RustrealApp {
    /// Debug screenshot: `RR_SCREENSHOT=/tmp/shot.png`.
    fn dev_screenshot(&mut self, ctx: &egui::Context) {
        let Ok(path) = std::env::var("RR_SCREENSHOT").or_else(|_| std::env::var("US_SCREENSHOT"))
        else {
            return;
        };
        if self.screenshot_requested {
            return;
        }
        self.frames += 1;
        if self.frames < 8 {
            ctx.request_repaint();
            return;
        }
        self.screenshot_requested = true;
        ctx.request_screenshot(move |image| {
            let width = image.width();
            let mut buffer = image::RgbaImage::new(width as u32, image.height() as u32);
            for (index, pixel) in image.pixels().iter().enumerate() {
                let x = (index % width) as u32;
                let y = (index / width) as u32;
                buffer.put_pixel(
                    x,
                    y,
                    image::Rgba([pixel.r(), pixel.g(), pixel.b(), pixel.a()]),
                );
            }
            let _ = buffer.save(&path);
            std::process::exit(0);
        });
        ctx.request_repaint();
    }
}

impl eframe::App for RustrealApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.boot_done {
            self.boot_done = true;
            crate::appicon::install_dock_icon();
        }
        self.dev_screenshot(&ctx);
        match self.screen {
            Screen::Startup => {
                let action = self.startup.ui(ui, &self.icons);
                self.handle_startup_action(action);
            }
            Screen::Editor => {
                let mut exit = false;
                let mut open_request = None;
                if let Some(editor) = &mut self.editor {
                    editor.ui(ui, &self.icons);
                    exit = editor.exit_requested;
                    open_request = editor.open_request.take();
                }
                if let Some(path) = open_request {
                    if let Some(editor) = &mut self.editor {
                        editor.save();
                    }
                    self.open_project(path);
                } else if exit {
                    if let Some(editor) = &mut self.editor {
                        editor.save();
                    }
                    self.editor = None;
                    self.startup.refresh();
                    self.screen = Screen::Startup;
                }
            }
        }

        if let Some((text, level, ttl)) = &mut self.toast {
            let color = match level {
                Severity::Error | Severity::Fatal => ERR,
                Severity::Warning => WARN,
                _ => OK,
            };
            egui::Area::new(egui::Id::unique("toast"))
                .anchor(egui::Align2::CENTER_BOTTOM, egui::Vec2::new(0.0, -28.0))
                .order(egui::Order::Foreground)
                .show(&ctx, |ui| {
                    egui::Frame::new()
                        .fill(BG_TOOLBAR)
                        .stroke(egui::Stroke::new(1.0, color))
                        .corner_radius(3)
                        .inner_margin(egui::Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(text.as_str())
                                    .size(BODY)
                                    .color(TEXT_BRIGHT),
                            );
                        });
                });
            *ttl -= ctx.input(|input| input.stable_dt) as f64;
            if *ttl <= 0.0 {
                self.toast = None;
            } else {
                ctx.request_repaint();
            }
        }
    }
}
