use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use egui::{Align, Color32, Layout, Rect, RichText, Sense, Stroke, Vec2};

use crate::cpp::{self, Severity};
use crate::dock::{DockLayout, PanelId, Slot};
use crate::icons::IconSet;
use crate::project::{Project, ProjectFormat, VERSION};
use crate::scene::{Actor, ActorKind, AnimProperty, Scene, UiWidgetKind, Vec3};
use crate::theme::{self, *};
use crate::viewport::{self, ViewportState};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PlayState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Move,
    Rotate,
    Scale,
}

#[derive(Clone)]
pub struct LogLine {
    pub time: f32,
    pub level: Severity,
    pub text: String,
}

pub struct AnimationState {
    pub clip: usize,
    pub time: f32,
    pub playing: bool,
    pub base: Option<HashMap<u64, (Vec3, Vec3, Vec3)>>,
    pub new_name: String,
}

impl Default for AnimationState {
    fn default() -> Self {
        Self {
            clip: 0,
            time: 0.0,
            playing: false,
            base: None,
            new_name: String::new(),
        }
    }
}

pub struct EditorState {
    pub project: Project,
    pub selection: Vec<u64>,
    pub expanded: BTreeSet<String>,
    pub viewport: ViewportState,
    pub dock: DockLayout,
    pub log: Vec<LogLine>,
    pub search: String,
    pub prop_search: String,
    pub play: PlayState,
    pub sim_time: f32,
    pub clock: f32,
    pub fps: f32,
    pub rename: Option<(u64, String)>,
    pub history: Vec<Scene>,
    pub status: String,
    pub tool: Tool,
    pub show_about: bool,
    pub new_script_name: String,
    pub active_script: usize,
    pub exit_requested: bool,
    pub open_request: Option<PathBuf>,
    pub drag_panel: Option<PanelId>,
    pub close_panel: Option<PanelId>,
    pub anim: AnimationState,
    pub thumbs: HashMap<String, egui::TextureHandle>,
    pub ui_selection: Option<u64>,
    pub viewport_rect: Option<Rect>,
    pub ui_preview: bool,
    pub show_shortcuts: bool,
    pub play_process: Option<std::process::Child>,
    pub shader_index: usize,
}

impl EditorState {
    pub fn new(project: Project) -> Self {
        let mut state = Self {
            project,
            selection: Vec::new(),
            expanded: ["folder:Environment", "folder:Gameplay"]
                .iter()
                .map(|value| value.to_string())
                .collect(),
            viewport: ViewportState::default(),
            dock: DockLayout::default(),
            log: Vec::new(),
            search: String::new(),
            prop_search: String::new(),
            play: PlayState::Stopped,
            sim_time: 0.0,
            clock: 0.0,
            fps: 0.0,
            rename: None,
            history: Vec::new(),
            status: String::new(),
            tool: Tool::Select,
            show_about: false,
            new_script_name: String::new(),
            active_script: 0,
            exit_requested: false,
            open_request: None,
            drag_panel: None,
            close_panel: None,
            anim: AnimationState::default(),
            thumbs: HashMap::new(),
            ui_selection: None,
            viewport_rect: None,
            ui_preview: false,
            show_shortcuts: false,
            play_process: None,
            shader_index: 0,
        };
        state.selection = state
            .project
            .scene
            .actors
            .first()
            .map(|actor| actor.id)
            .into_iter()
            .collect();
        state.log(
            Severity::Note,
            format!(
                "Loaded {} project “{}” ({})",
                state.project.format.short(),
                state.project.name,
                state.project.template
            ),
        );
        let actors = state.project.scene.actors.len();
        state.log(
            Severity::Note,
            format!(
                "Scene contains {actors} actor{}",
                if actors == 1 { "" } else { "s" }
            ),
        );
        state
    }

    pub fn log(&mut self, level: Severity, text: impl Into<String>) {
        self.log.push(LogLine {
            time: self.clock,
            level,
            text: text.into(),
        });
        if self.log.len() > 400 {
            self.log.remove(0);
        }
    }

    fn snapshot(&mut self) {
        self.history.push(self.project.scene.clone());
        if self.history.len() > 40 {
            self.history.remove(0);
        }
    }

    pub fn save(&mut self) {
        if self.anim.base.is_some() {
            self.stop_animation();
        }
        match self.project.save() {
            Ok(()) => {
                self.log(Severity::Note, "Project saved");
                self.status = "Saved".to_string();
            }
            Err(err) => {
                self.log(Severity::Error, format!("Save failed: {err}"));
                self.status = "Save failed".to_string();
            }
        }
    }

    pub fn start_play(&mut self) {
        self.stop_animation();
        self.stop_play();
        if let Err(err) = self.project.save() {
            self.log(
                Severity::Error,
                format!("Play: could not save project: {err}"),
            );
            return;
        }
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(err) => {
                self.log(Severity::Error, format!("Play: current_exe failed: {err}"));
                return;
            }
        };
        match std::process::Command::new(exe)
            .arg("--play")
            .arg(&self.project.path)
            .spawn()
        {
            Ok(child) => {
                self.play_process = Some(child);
                self.play = PlayState::Playing;
                self.sim_time = 0.0;
                self.log(
                    Severity::Note,
                    "Play: launched Bevy game window in a separate process",
                );
            }
            Err(err) => self.log(Severity::Error, format!("Play: launch failed: {err}")),
        }
    }

    pub fn stop_play(&mut self) {
        if let Some(mut child) = self.play_process.take() {
            let _ = child.kill();
            let _ = child.wait();
            self.log(Severity::Note, "Play: stopped");
        }
        self.viewport.sim = None;
        self.play = PlayState::Stopped;
        self.sim_time = 0.0;
    }

    pub fn pause_play(&mut self) {
        let next = match self.play {
            PlayState::Playing => PlayState::Paused,
            PlayState::Paused => PlayState::Playing,
            PlayState::Stopped => PlayState::Stopped,
        };
        if next == self.play {
            return;
        }
        #[cfg(unix)]
        if let Some(child) = &self.play_process {
            let signal = if next == PlayState::Paused {
                libc::SIGSTOP
            } else {
                libc::SIGCONT
            };
            unsafe {
                libc::kill(child.id() as i32, signal);
            }
        }
        self.play = next;
        self.log(
            Severity::Note,
            if next == PlayState::Paused {
                "Play: game paused"
            } else {
                "Play: game resumed"
            },
        );
    }

    fn primary(&self) -> Option<u64> {
        self.selection.last().copied()
    }

    fn is_selected(&self, id: u64) -> bool {
        self.selection.contains(&id)
    }

    fn select_only(&mut self, id: u64) {
        self.selection.clear();
        self.selection.push(id);
    }

    fn toggle_selected(&mut self, id: u64) {
        if let Some(index) = self.selection.iter().position(|selected| *selected == id) {
            self.selection.remove(index);
        } else {
            self.selection.push(id);
        }
    }

    fn add_selected(&mut self, id: u64) {
        if !self.is_selected(id) {
            self.selection.push(id);
        }
    }

    fn select_all(&mut self) {
        self.selection = self
            .project
            .scene
            .actors
            .iter()
            .map(|actor| actor.id)
            .collect();
    }

    fn selected_actor(&self) -> Option<&Actor> {
        self.primary().and_then(|id| self.project.scene.find(id))
    }

    fn add_actor(&mut self, kind: ActorKind) {
        self.snapshot();
        let id = self.project.scene.add_actor(kind, None);
        let target = self.viewport.camera.eye() + self.viewport.camera.forward() * 8.0;
        let slot = (self.project.scene.actors.len() % 5) as f32 - 2.0;
        if let Some(actor) = self.project.scene.find_mut(id) {
            actor.position = Vec3::new(
                target.x + slot * 1.2,
                target.y.max(kind.default_height()),
                target.z + slot * 1.2,
            );
            if kind.is_directional_light() {
                actor.rotation = Vec3::new(-42.0, -35.0, 0.0);
                actor.position = Vec3::new(0.0, 8.0, 0.0);
            }
            if kind.is_sky() || kind == ActorKind::PostProcessVolume {
                actor.position = Vec3::new(0.0, 0.0, 0.0);
            }
            if kind.is_light() || kind.is_sky() {
                actor.folder = "Environment".to_string();
            }
        }
        if kind == ActorKind::Sky {
            self.project.scene.sky.enabled = true;
        }
        self.select_only(id);
        self.project.dirty = true;
        self.log(
            Severity::Note,
            format!("Added {} ({})", kind.label(), kind.ue_class()),
        );
    }

    fn add_mesh_actor(&mut self, mesh_name: &str) {
        let texture = self
            .project
            .meshes
            .iter()
            .find(|mesh| mesh.name == mesh_name)
            .and_then(|mesh| mesh.texture.clone())
            .unwrap_or_default();
        self.snapshot();
        let id = self.project.scene.add_actor(ActorKind::StaticMesh, None);
        if let Some(actor) = self.project.scene.find_mut(id) {
            actor.name = mesh_name.to_string();
            actor.mesh = mesh_name.to_string();
            actor.texture = texture;
        }
        self.select_only(id);
        self.project.dirty = true;
        self.log(
            Severity::Note,
            format!("Added StaticMeshActor from {mesh_name}"),
        );
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        let ctx = ui.ctx().clone();
        let dt = ctx.input(|input| input.stable_dt).clamp(0.0, 0.1);
        self.clock += dt;
        self.keyboard(&ctx);

        self.fps = self.fps * 0.9 + (1.0 / dt.max(0.0001)) * 0.1;

        if let Some(child) = &mut self.play_process {
            if let Ok(Some(_)) = child.try_wait() {
                self.play_process = None;
                self.play = PlayState::Stopped;
                self.log(Severity::Note, "Play: game window closed");
            }
        }

        if self.play == PlayState::Playing {
            if let Some(sim) = &mut self.viewport.sim {
                sim.step(&mut self.project.scene, dt);
                self.sim_time = sim.time;
            }
        }

        if self.anim.playing {
            self.step_animation(dt);
            ctx.request_repaint();
        }

        egui::Panel::top("menu_bar")
            .exact_size(26.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_APP)
                    .inner_margin(egui::Margin::symmetric(6, 2)),
            )
            .show(ui, |ui| self.menu_bar(ui, icons));

        egui::Panel::bottom("status_bar")
            .exact_size(22.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_APP)
                    .inner_margin(egui::Margin::symmetric(8, 1)),
            )
            .show(ui, |ui| self.status_bar(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_APP))
            .show(ui, |ui| self.dock_area(ui, icons));

        self.handle_dropped_files(&ctx);
        self.about_window(&ctx, icons);
        self.shortcuts_window(&ctx);
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let files = ctx.input(|input| input.raw.dropped_files.clone());
        if files.is_empty() {
            return;
        }
        let pointer = ctx.input(|input| input.pointer.hover_pos());
        let target = self.viewport_rect.and_then(|rect| {
            let pointer = pointer?;
            if !rect.contains(pointer) {
                return None;
            }
            viewport::pick_actor(rect, &self.viewport.camera, &self.project.scene, pointer)
        });

        for file in files {
            let path = file.path().to_path_buf();
            if crate::assets::supported_image_extension(&path) {
                match self.project.add_image(&path) {
                    Ok(name) => {
                        if let Some(id) = target {
                            if let Some(actor) = self.project.scene.find_mut(id) {
                                actor.texture = name.clone();
                                self.project.dirty = true;
                            }
                        }
                        self.log(Severity::Note, format!("Imported image {name}"));
                    }
                    Err(err) => self.log(Severity::Error, format!("Image import failed: {err}")),
                }
            } else if crate::assets::supported_mesh_extension(&path) {
                match self.project.add_mesh(&path) {
                    Ok(name) => {
                        if let Some(id) = target {
                            let texture = self
                                .project
                                .meshes
                                .iter()
                                .find(|mesh| mesh.name == name)
                                .and_then(|mesh| mesh.texture.clone())
                                .unwrap_or_default();
                            if let Some(actor) = self.project.scene.find_mut(id) {
                                actor.mesh = name.clone();
                                actor.texture = texture;
                                self.project.dirty = true;
                            }
                            self.select_only(id);
                        }
                        self.log(Severity::Note, format!("Imported 3D asset {name}"));
                    }
                    Err(err) => self.log(Severity::Error, format!("3D import failed: {err}")),
                }
            } else {
                self.log(
                    Severity::Warning,
                    format!("Unsupported dropped file: {}", path.display()),
                );
            }
        }
    }

    fn step_animation(&mut self, dt: f32) {
        let Some(duration) = self
            .project
            .scene
            .clip(self.anim.clip)
            .map(|clip| clip.duration)
        else {
            self.anim.playing = false;
            return;
        };
        self.anim.time += dt;
        if self.anim.time > duration.max(0.01) {
            self.anim.time = 0.0;
        }
        let time = self.anim.time;
        self.apply_animation_time(time);
    }

    fn apply_animation_time(&mut self, time: f32) {
        if let Some(base) = &self.anim.base {
            for (id, (position, rotation, scale)) in base {
                if let Some(actor) = self.project.scene.find_mut(*id) {
                    actor.position = *position;
                    actor.rotation = *rotation;
                    actor.scale = *scale;
                }
            }
        }
        if let Some(clip) = self.project.scene.clip(self.anim.clip).cloned() {
            clip.apply(&mut self.project.scene, time);
        }
    }

    fn start_animation(&mut self) {
        if self.project.scene.clip(self.anim.clip).is_none() {
            return;
        }
        if self.play != PlayState::Stopped {
            self.stop_play();
        }
        if self.anim.base.is_none() {
            self.anim.base = Some(
                self.project
                    .scene
                    .actors
                    .iter()
                    .map(|actor| (actor.id, (actor.position, actor.rotation, actor.scale)))
                    .collect(),
            );
        }
        self.anim.playing = true;
    }

    fn stop_animation(&mut self) {
        if let Some(base) = self.anim.base.take() {
            for (id, (position, rotation, scale)) in base {
                if let Some(actor) = self.project.scene.find_mut(id) {
                    actor.position = position;
                    actor.rotation = rotation;
                    actor.scale = scale;
                }
            }
        }
        self.anim.playing = false;
        self.anim.time = 0.0;
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        if ctx.input(|input| {
            input.modifiers.command && input.modifiers.shift && input.key_pressed(egui::Key::S)
        }) {
            self.save_copy_rrpf();
        } else if ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::S)) {
            self.save();
        }
        if typing {
            return;
        }
        if ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::Z)) {
            if let Some(scene) = self.history.pop() {
                self.selection.retain(|id| scene.find(*id).is_some());
                self.project.scene = scene;
                self.log(Severity::Note, "Undo");
            }
        }
        if ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::D)) {
            let selected = self.selection.clone();
            if !selected.is_empty() {
                self.snapshot();
                let mut copies = Vec::new();
                for id in selected {
                    if let Some(copy) = self.project.scene.duplicate(id) {
                        copies.push(copy);
                    }
                }
                if !copies.is_empty() {
                    self.selection = copies;
                }
                self.project.dirty = true;
            }
        }
        if ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::A)) {
            self.select_all();
        }
        if ctx.input(|input| input.modifiers.command && input.key_pressed(egui::Key::G)) {
            self.viewport.show_grid = !self.viewport.show_grid;
            self.log(
                Severity::Note,
                format!(
                    "Grid {}",
                    if self.viewport.show_grid { "on" } else { "off" }
                ),
            );
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.selection.clear();
            self.ui_selection = None;
            self.viewport.marquee = None;
        }
        if ctx.input(|input| input.key_pressed(egui::Key::H)) {
            let selected = self.selection.clone();
            if !selected.is_empty() {
                self.snapshot();
                for id in selected {
                    if let Some(actor) = self.project.scene.find_mut(id) {
                        actor.visible = !actor.visible;
                    }
                }
                self.project.dirty = true;
            }
        }
        if ctx.input(|input| input.key_pressed(egui::Key::F8)) {
            self.ui_preview = !self.ui_preview;
            if self.ui_preview {
                self.dock.set_active(PanelId::Viewport);
            }
        }
        if ctx.input(|input| {
            input.key_pressed(egui::Key::Delete) || input.key_pressed(egui::Key::Backspace)
        }) {
            if !self.selection.is_empty() {
                self.snapshot();
                let selected = self.selection.clone();
                for id in selected {
                    self.project.scene.remove(id);
                }
                self.selection.clear();
                self.project.dirty = true;
            }
        }
        if ctx.input(|input| input.key_pressed(egui::Key::F)) {
            if let Some(actor) = self.selected_actor() {
                let position = actor.position;
                self.viewport.camera.focus_on(position);
            }
        }
        let flying = ctx.input(|input| input.pointer.button_down(egui::PointerButton::Secondary));
        if !flying {
            if ctx.input(|input| input.key_pressed(egui::Key::Q)) {
                self.tool = Tool::Select;
            }
            if ctx.input(|input| input.key_pressed(egui::Key::W)) {
                self.tool = Tool::Move;
            }
            if ctx.input(|input| input.key_pressed(egui::Key::E)) {
                self.tool = Tool::Rotate;
            }
            if ctx.input(|input| input.key_pressed(egui::Key::R)) {
                self.tool = Tool::Scale;
            }
        }
        if ctx.input(|input| input.key_pressed(egui::Key::F5)) {
            if self.play == PlayState::Stopped {
                self.start_play();
            }
        }
        if ctx.input(|input| input.key_pressed(egui::Key::F6)) && self.play != PlayState::Stopped {
            self.pause_play();
        }
        if ctx.input(|input| input.key_pressed(egui::Key::F7)) {
            self.stop_play();
        }
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Save                       ⌘S").clicked() {
                    self.save();
                    ui.close();
                }
                ui.separator();
                if ui.button("Import Unreal Project…").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Import Unreal Engine project")
                        .add_filter("Unreal project", &["uproject"])
                        .pick_file()
                    {
                        self.open_request = Some(path);
                    }
                    ui.close();
                }
                if ui.button("Export to Unreal Project…").clicked() {
                    self.export_unreal();
                    ui.close();
                }
                if ui
                    .button(format!("Save a Copy as .rrpf ({VERSION})…   ⌘⇧S"))
                    .clicked()
                {
                    self.save_copy_rrpf();
                    ui.close();
                }
                ui.separator();
                if ui.button("Open Project Folder").clicked() {
                    let path = self.project.root_dir();
                    let _ = std::process::Command::new("open").arg(path).spawn();
                    ui.close();
                }
                if ui.button("Close Project").clicked() {
                    self.save();
                    self.exit_requested = true;
                    ui.close();
                }
            });

            ui.menu_button("Edit", |ui| {
                if ui.button("Undo                       ⌘Z").clicked() {
                    if let Some(scene) = self.history.pop() {
                        self.selection.retain(|id| scene.find(*id).is_some());
                        self.project.scene = scene;
                        self.log(Severity::Note, "Undo");
                    }
                    ui.close();
                }
                if ui.button("Duplicate                  ⌘D").clicked() {
                    let selected = self.selection.clone();
                    if !selected.is_empty() {
                        self.snapshot();
                        let mut copies = Vec::new();
                        for id in selected {
                            if let Some(copy) = self.project.scene.duplicate(id) {
                                copies.push(copy);
                            }
                        }
                        if !copies.is_empty() {
                            self.selection = copies;
                        }
                        self.project.dirty = true;
                    }
                    ui.close();
                }
                if ui.button("Delete                     Del").clicked() {
                    if !self.selection.is_empty() {
                        self.snapshot();
                        let selected = self.selection.clone();
                        for id in selected {
                            self.project.scene.remove(id);
                        }
                        self.selection.clear();
                        self.project.dirty = true;
                    }
                    ui.close();
                }
                ui.separator();
                let mut add = None;
                ui.menu_button("Add Actor", |ui| {
                    actor_menu(ui, icons, &mut add);
                });
                if let Some(kind) = add {
                    self.add_actor(kind);
                    ui.close();
                }
            });

            ui.menu_button("Actor", |ui| {
                let mut add = None;
                actor_menu(ui, icons, &mut add);
                if let Some(kind) = add {
                    self.add_actor(kind);
                    ui.close();
                }
            });

            ui.menu_button("Window", |ui| {
                for panel in PanelId::ALL {
                    let mut open = self.dock.has(panel);
                    if ui.checkbox(&mut open, panel.title()).changed() {
                        self.dock.toggle(panel);
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.viewport.show_grid, "Show Grid");
                ui.checkbox(&mut self.viewport.show_icons, "Show Actor Icons");
                ui.checkbox(&mut self.ui_preview, "UI Render Preview");
                ui.separator();
                if ui.button("Reset Layout").clicked() {
                    self.dock.reset();
                    ui.close();
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Shortcuts").clicked() {
                    self.show_shortcuts = true;
                    ui.close();
                }
                if ui.button("About rustreal").clicked() {
                    self.show_about = true;
                    ui.close();
                }
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = if self.project.dirty {
                    format!("{} •", self.project.name)
                } else {
                    self.project.name.clone()
                };
                ui.label(RichText::new(name).size(SMALL).color(TEXT_DIM));
                ui.label(
                    RichText::new(self.project.format.short())
                        .size(9.0)
                        .color(if self.project.format == ProjectFormat::Rrpf {
                            ACCENT
                        } else {
                            TEXT_FAINT
                        })
                        .strong(),
                );
                icons.show(ui, "folder", 12.0, TEXT_FAINT);
            });
        });
    }

    fn export_unreal(&mut self) {
        let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose a folder for the Unreal project")
            .pick_folder()
        else {
            return;
        };
        match self.project.export_unreal(&folder) {
            Ok(path) => {
                self.log(
                    Severity::Note,
                    format!("Exported Unreal project to {}", path.display()),
                );
                self.status = "Exported to Unreal".to_string();
            }
            Err(err) => {
                self.log(Severity::Error, format!("Export failed: {err}"));
                self.status = "Export failed".to_string();
            }
        }
    }

    fn save_copy_rrpf(&mut self) {
        let Some(mut path) = rfd::FileDialog::new()
            .set_title("Save rustreal project")
            .add_filter("rustreal project", &["rrpf"])
            .set_file_name(format!("{}.rrpf", self.project.name))
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("rrpf");
        }
        match self.project.export_rrpf(&path) {
            Ok(()) => {
                self.log(
                    Severity::Note,
                    format!("Saved binary project to {}", path.display()),
                );
                self.status = "RRPF copy saved".to_string();
            }
            Err(err) => self.log(Severity::Error, format!("RRPF save failed: {err}")),
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.label(
                RichText::new(format!("FPS {:.0}", self.fps))
                    .size(SMALL)
                    .color(TEXT_DIM),
            );
            ui.label(RichText::new("|").size(SMALL).color(TEXT_FAINT));
            ui.label(
                RichText::new(format!("Tris {}", self.viewport.stats.triangles))
                    .size(SMALL)
                    .color(TEXT_DIM),
            );
            ui.label(RichText::new("|").size(SMALL).color(TEXT_FAINT));
            let camera = self.viewport.stats.cam_pos;
            ui.label(
                RichText::new(format!(
                    "X {:.1}  Y {:.1}  Z {:.1}",
                    camera.x, camera.y, camera.z
                ))
                .size(SMALL)
                .color(TEXT_DIM),
            );
            ui.label(RichText::new("|").size(SMALL).color(TEXT_FAINT));
            ui.label(
                RichText::new(format!("Speed {:.1}", self.viewport.camera.speed))
                    .size(SMALL)
                    .color(TEXT_DIM),
            );
            if self.selection.len() > 1 {
                ui.label(RichText::new("|").size(SMALL).color(TEXT_FAINT));
                ui.label(
                    RichText::new(format!("Selected {}", self.selection.len()))
                        .size(SMALL)
                        .color(ACCENT),
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("rustreal {VERSION}"))
                        .size(SMALL)
                        .color(TEXT_FAINT),
                );
                if !self.status.is_empty() {
                    ui.label(RichText::new("|").size(SMALL).color(TEXT_FAINT));
                    ui.label(RichText::new(&self.status).size(SMALL).color(ACCENT));
                }
            });
        });
    }

    fn dock_area(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        let area = ui.max_rect();
        let mut dock = self.dock.clone();

        let has_right = !dock.panels(Slot::Right).is_empty();
        let right_width = if has_right { dock.right_width } else { 0.0 };
        let bottom_height = dock
            .bottom_height
            .clamp(90.0, (area.height() - 180.0).max(90.0));

        let columns = Rect::from_min_max(
            area.min,
            egui::pos2(
                area.max.x,
                (area.max.y - bottom_height - 1.0).max(area.min.y + 120.0),
            ),
        );
        ui.painter().rect_filled(area, 0, BG_APP);

        let left_rect = Rect::from_min_max(
            columns.min,
            egui::pos2(
                (columns.min.x + dock.left_width).min(columns.max.x - 220.0),
                columns.max.y,
            ),
        );
        let right_rect = if has_right {
            Rect::from_min_max(
                egui::pos2(
                    (columns.max.x - right_width).max(left_rect.max.x + 180.0),
                    columns.min.y,
                ),
                columns.max,
            )
        } else {
            Rect::from_min_max(columns.max, columns.max)
        };
        let center_rect = Rect::from_min_max(
            egui::pos2(left_rect.max.x + 1.0, columns.min.y),
            egui::pos2(right_rect.min.x - 1.0, columns.max.y),
        );
        let bottom_rect = Rect::from_min_max(egui::pos2(area.min.x, columns.max.y + 1.0), area.max);

        let slot_rects: Vec<(Slot, Rect)> = vec![
            (Slot::Left, left_rect),
            (Slot::Center, center_rect),
            (Slot::Right, right_rect),
            (Slot::Bottom, bottom_rect),
        ];

        for (slot, rect) in slot_rects.clone() {
            if rect.width() < 4.0 || rect.height() < 4.0 {
                continue;
            }
            self.draw_slot(ui, slot, rect, icons, &mut dock);
        }

        let pointer = ui.ctx().pointer_interact_pos();
        let released = ui.input(|input| input.pointer.any_released());
        if self.drag_panel.is_some() && released {
            if let (Some(panel), Some(pos)) = (self.drag_panel, pointer) {
                for (slot, rect) in &slot_rects {
                    if rect.contains(pos) {
                        dock.move_panel(panel, *slot);
                        self.log(
                            Severity::Note,
                            format!("Panel {} moved to {}", panel.title(), slot.label()),
                        );
                        break;
                    }
                }
            }
            self.drag_panel = None;
        }
        if let Some(panel) = self.drag_panel {
            if let Some(pos) = pointer {
                let painter = ui.painter();
                let rect = Rect::from_min_size(pos + Vec2::new(12.0, 8.0), Vec2::new(140.0, 22.0));
                painter.rect_filled(rect, 2, BG_TOOLBAR);
                painter.rect_stroke(rect, 2, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    panel.title(),
                    egui::FontId::proportional(BODY),
                    TEXT_BRIGHT,
                );
                for (_, rect) in &slot_rects {
                    if rect.contains(pos) {
                        ui.painter().rect_stroke(
                            *rect,
                            0,
                            Stroke::new(1.0, ACCENT),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
            }
        }

        let left_splitter = Rect::from_min_max(
            egui::pos2(left_rect.max.x, columns.min.y),
            egui::pos2(left_rect.max.x + 1.0, columns.max.y),
        );
        let response = ui.interact(
            left_splitter,
            ui.scope_id().with("split_left"),
            Sense::drag(),
        );
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if response.dragged() {
            dock.left_width = (dock.left_width + response.drag_delta().x)
                .clamp(170.0, (columns.width() - 300.0).max(180.0));
        }

        if has_right {
            let right_splitter = Rect::from_min_max(
                egui::pos2(right_rect.min.x - 1.0, columns.min.y),
                egui::pos2(right_rect.min.x, columns.max.y),
            );
            let response = ui.interact(
                right_splitter,
                ui.scope_id().with("split_right"),
                Sense::drag(),
            );
            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if response.dragged() {
                dock.right_width = (dock.right_width - response.drag_delta().x).clamp(170.0, 500.0);
            }
        }

        let bottom_splitter = Rect::from_min_max(
            egui::pos2(area.min.x, columns.max.y),
            egui::pos2(area.max.x, columns.max.y + 1.0),
        );
        let response = ui.interact(
            bottom_splitter,
            ui.scope_id().with("split_bottom"),
            Sense::drag(),
        );
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if response.dragged() {
            dock.bottom_height = (dock.bottom_height - response.drag_delta().y)
                .clamp(90.0, (area.height() - 220.0).max(100.0));
        }

        if let Some(panel) = self.close_panel.take() {
            dock.close(panel);
        }
        self.dock = dock;
    }

    fn draw_slot(
        &mut self,
        ui: &mut egui::Ui,
        slot: Slot,
        rect: Rect,
        icons: &IconSet,
        dock: &mut DockLayout,
    ) {
        let panels = dock.panels(slot).to_vec();
        if panels.is_empty() {
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0, BG_PANEL);
            painter.rect_stroke(rect, 0, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
            if self.drag_panel.is_some() {
                painter.rect_stroke(rect, 0, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
            }
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("Drop a panel here\n{}", slot.label()),
                egui::FontId::proportional(SMALL),
                TEXT_FAINT,
            );
            return;
        }

        ui.painter().rect_filled(rect, 0, BG_PANEL);
        ui.painter()
            .rect_stroke(rect, 0, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);

        let tab_bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), TAB_HEIGHT));
        ui.painter().rect_filled(tab_bar, 0, BG_APP);
        ui.painter().hline(
            tab_bar.x_range(),
            tab_bar.bottom() - 0.5,
            Stroke::new(1.0, BORDER),
        );

        let active = dock.active(slot).unwrap_or(panels[0]);
        let mut x = tab_bar.left();
        let mut tab_actions: Vec<TabAction> = Vec::new();

        for panel in panels.iter().copied() {
            let width = 14.0 + panel.title().chars().count() as f32 * 6.4;
            let tab_rect = Rect::from_min_size(
                egui::pos2(x, tab_bar.top()),
                Vec2::new(width.min(tab_bar.width()), TAB_HEIGHT - 1.0),
            );
            if tab_rect.right() > tab_bar.right() {
                break;
            }
            let is_active = panel == active;
            let response = ui.interact(
                tab_rect,
                ui.scope_id().with(("tab", panel as u8)),
                Sense::click_and_drag(),
            );
            let fill = if is_active {
                BG_PANEL
            } else if response.hovered() {
                BG_HOVER
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(tab_rect, 0, fill);
            if is_active {
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        egui::pos2(tab_rect.left(), tab_rect.bottom() - 2.0),
                        Vec2::new(tab_rect.width(), 2.0),
                    ),
                    0,
                    ACCENT,
                );
            }
            ui.painter().text(
                egui::pos2(tab_rect.left() + 8.0, tab_rect.center().y),
                egui::Align2::LEFT_CENTER,
                panel.title(),
                egui::FontId::proportional(BODY),
                if is_active { TEXT_BRIGHT } else { TEXT_DIM },
            );
            if response.clicked() {
                dock.set_active(panel);
            }
            if response.drag_started() {
                self.drag_panel = Some(panel);
                dock.set_active(panel);
            }
            response.context_menu(|ui| {
                for target in Slot::ALL {
                    if target != slot && ui.button(format!("Move to {}", target.label())).clicked()
                    {
                        tab_actions.push(TabAction::Move(panel, target));
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Close Panel").clicked() {
                    tab_actions.push(TabAction::Close(panel));
                    ui.close();
                }
            });
            x += width;
        }

        if tab_bar.right() - x > 20.0 {
            let close_rect = Rect::from_center_size(
                egui::pos2(tab_bar.right() - 12.0, tab_bar.center().y),
                Vec2::splat(18.0),
            );
            let response = ui.interact(
                close_rect,
                ui.scope_id().with(("tab_close", slot as u8)),
                Sense::click(),
            );
            ui.painter().text(
                close_rect.center(),
                egui::Align2::CENTER_CENTER,
                "×",
                egui::FontId::proportional(13.0),
                if response.hovered() {
                    TEXT_BRIGHT
                } else {
                    TEXT_FAINT
                },
            );
            if response.clicked() {
                tab_actions.push(TabAction::Close(active));
            }
        }

        for action in tab_actions {
            match action {
                TabAction::Move(panel, target) => dock.move_panel(panel, target),
                TabAction::Close(panel) => dock.close(panel),
            }
        }

        let body = Rect::from_min_max(egui::pos2(rect.left(), rect.top() + TAB_HEIGHT), rect.max);
        if body.width() > 2.0 && body.height() > 2.0 {
            let mut body_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("panel_body", slot as u8, active as u8))
                    .max_rect(body)
                    .layout(Layout::top_down(Align::Min)),
            );
            body_ui.set_clip_rect(body.intersect(ui.clip_rect()));
            self.draw_panel(&mut body_ui, active, icons);
        }
    }

    fn draw_panel(&mut self, ui: &mut egui::Ui, panel: PanelId, icons: &IconSet) {
        match panel {
            PanelId::Explorer => self.panel_explorer(ui, icons),
            PanelId::Properties => self.panel_properties(ui, icons),
            PanelId::Viewport => self.panel_viewport(ui, icons),
            PanelId::Output => self.panel_output(ui),
            PanelId::Content => self.panel_content(ui, icons),
            PanelId::Scripts => self.panel_scripts(ui),
            PanelId::Animation => self.panel_animation(ui, icons),
            PanelId::Ui => self.panel_ui(ui, icons),
            PanelId::Lighting => self.panel_lighting(ui, icons),
            PanelId::Shaders => self.panel_shaders(ui, icons),
        }
    }

    fn panel_explorer(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        let mut add: Option<ActorKind> = None;
        theme::toolbar(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search actors")
                    .desired_width((ui.available_width() - 54.0).max(60.0))
                    .margin(Vec2::new(4.0, 2.0)),
            );
            ui.menu_button("+ Add", |ui| {
                ui.set_min_width(220.0);
                actor_menu(ui, icons, &mut add);
            });
        });
        if let Some(kind) = add {
            self.add_actor(kind);
        }

        egui::ScrollArea::vertical()
            .id_salt("explorer_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                theme::list_row(ui, false, None, |ui| {
                    icons.show(ui, "level", 13.0, Color32::WHITE);
                    ui.label(
                        RichText::new(&self.project.scene.name)
                            .size(BODY)
                            .color(TEXT_BRIGHT)
                            .strong(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} actor{}",
                                self.project.scene.actors.len(),
                                if self.project.scene.actors.len() == 1 {
                                    ""
                                } else {
                                    "s"
                                }
                            ))
                            .size(SMALL)
                            .color(TEXT_FAINT),
                        );
                    });
                });

                let mut folder_names: Vec<String> = Vec::new();
                for actor in &self.project.scene.actors {
                    if !actor.folder.is_empty() && !folder_names.contains(&actor.folder) {
                        folder_names.push(actor.folder.clone());
                    }
                }
                let loose: Vec<u64> = self
                    .project
                    .scene
                    .actors
                    .iter()
                    .filter(|actor| actor.folder.is_empty())
                    .map(|actor| actor.id)
                    .collect();

                let query = self.search.to_lowercase();
                let mut actions: Vec<Action> = Vec::new();

                for id in &loose {
                    self.actor_row(ui, *id, 0.0, icons, &query, &mut actions);
                }
                for folder in folder_names {
                    let key = format!("folder:{folder}");
                    let expanded = self.expanded.contains(&key);
                    let row = theme::list_row(ui, false, None, |ui| {
                        ui.label(
                            RichText::new(if expanded { "▾" } else { "▸" })
                                .size(10.0)
                                .color(TEXT_FAINT),
                        );
                        icons.show(ui, "folder", 13.0, Color32::from_rgb(0xD9, 0xB8, 0x6A));
                        ui.label(RichText::new(&folder).size(BODY).color(TEXT));
                    });
                    if row.clicked() {
                        if expanded {
                            self.expanded.remove(&key);
                        } else {
                            self.expanded.insert(key);
                        }
                    }
                    if expanded {
                        let ids: Vec<u64> = self
                            .project
                            .scene
                            .actors
                            .iter()
                            .filter(|actor| actor.folder == folder)
                            .map(|actor| actor.id)
                            .collect();
                        for id in ids {
                            self.actor_row(ui, id, 12.0, icons, &query, &mut actions);
                        }
                    }
                }

                for action in actions {
                    self.apply_action(action);
                }
            });
    }

    fn actor_row(
        &mut self,
        ui: &mut egui::Ui,
        id: u64,
        indent: f32,
        icons: &IconSet,
        query: &str,
        actions: &mut Vec<Action>,
    ) {
        let Some(actor) = self.project.scene.find(id) else {
            return;
        };
        if !query.is_empty() && !actor.name.to_lowercase().contains(query) {
            return;
        }
        let selected = self.is_selected(id);
        let name = actor.name.clone();
        let icon = actor.kind.icon();
        let visible = actor.visible;
        let kind = actor.kind;
        let is_renaming = matches!(&self.rename, Some((rename_id, _)) if *rename_id == id);

        let row = theme::list_row(ui, selected, Some(kind.ue_class()), |ui| {
            ui.add_space(2.0 + indent);
            icons.show(
                ui,
                icon,
                13.0,
                if visible {
                    Color32::WHITE
                } else {
                    Color32::from_gray(90)
                },
            );
            if is_renaming {
                let buffer = match &mut self.rename {
                    Some((_, buffer)) => buffer,
                    None => return,
                };
                let response = ui.add(
                    egui::TextEdit::singleline(buffer)
                        .desired_width(ui.available_width() - 24.0)
                        .font(egui::TextStyle::Small),
                );
                response.request_focus();
                if response.lost_focus() || ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    let value = buffer.clone();
                    actions.push(Action::Rename(id, value));
                }
            } else {
                ui.label(RichText::new(&name).size(BODY).color(if visible {
                    TEXT
                } else {
                    TEXT_FAINT
                }));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(if visible { "◉" } else { "○" })
                                .size(11.0)
                                .color(if visible { TEXT_DIM } else { TEXT_FAINT }),
                        )
                        .frame(false),
                    )
                    .on_hover_text("Visibility")
                    .clicked()
                {
                    actions.push(Action::ToggleVisible(id));
                }
            });
        });

        if row.clicked() {
            let additive = ui.input(|input| {
                input.modifiers.shift || input.modifiers.alt || input.modifiers.command
            });
            if additive {
                self.toggle_selected(id);
            } else {
                self.select_only(id);
            }
        }
        if row.double_clicked() {
            actions.push(Action::StartRename(id, name.clone()));
        }
        row.context_menu(|ui| {
            if ui.button("Rename").clicked() {
                actions.push(Action::StartRename(id, name.clone()));
                ui.close();
            }
            if ui.button("Duplicate").clicked() {
                actions.push(Action::Duplicate(id));
                ui.close();
            }
            if ui.button("Focus Camera").clicked() {
                actions.push(Action::Focus(id));
                ui.close();
            }
            ui.separator();
            if ui.button("Delete").clicked() {
                actions.push(Action::Delete(id));
                ui.close();
            }
        });
    }

    fn apply_action(&mut self, action: Action) {
        match action {
            Action::Rename(id, name) => {
                if let Some(actor) = self.project.scene.find_mut(id) {
                    actor.name = name;
                    self.project.dirty = true;
                }
                self.rename = None;
            }
            Action::StartRename(id, name) => {
                self.rename = Some((id, name));
            }
            Action::Duplicate(id) => {
                self.snapshot();
                if let Some(copy) = self.project.scene.duplicate(id) {
                    self.select_only(copy);
                }
                self.project.dirty = true;
            }
            Action::Delete(id) => {
                self.snapshot();
                self.project.scene.remove(id);
                if self.is_selected(id) {
                    self.selection.retain(|selected| *selected != id);
                }
                self.project.dirty = true;
            }
            Action::Focus(id) => {
                if let Some(actor) = self.project.scene.find(id) {
                    let position = actor.position;
                    self.viewport.camera.focus_on(position);
                }
            }
            Action::ToggleVisible(id) => {
                if let Some(actor) = self.project.scene.find_mut(id) {
                    actor.visible = !actor.visible;
                    self.project.dirty = true;
                }
            }
        }
    }

    fn panel_properties(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        theme::toolbar(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.prop_search)
                    .hint_text("Search properties")
                    .desired_width(ui.available_width())
                    .margin(Vec2::new(4.0, 2.0)),
            );
        });
        let mesh_names: Vec<String> = self
            .project
            .meshes
            .iter()
            .map(|mesh| mesh.name.clone())
            .collect();
        let image_names: Vec<String> = self
            .project
            .images
            .iter()
            .map(|image| image.name.clone())
            .collect();
        if self.selection.len() > 1 {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                icons.show(ui, "hierarchy", 16.0, TEXT_DIM);
                ui.label(
                    RichText::new(format!("{} objects selected", self.selection.len()))
                        .size(BODY)
                        .color(TEXT_BRIGHT)
                        .strong(),
                );
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                if ui.add(theme::tool_button("Delete")).clicked() {
                    self.snapshot();
                    let selected = self.selection.clone();
                    for id in selected {
                        self.project.scene.remove(id);
                    }
                    self.selection.clear();
                    self.project.dirty = true;
                }
                if ui.add(theme::tool_button("Duplicate")).clicked() {
                    self.snapshot();
                    let selected = self.selection.clone();
                    let mut copies = Vec::new();
                    for id in selected {
                        if let Some(copy) = self.project.scene.duplicate(id) {
                            copies.push(copy);
                        }
                    }
                    if !copies.is_empty() {
                        self.selection = copies;
                    }
                    self.project.dirty = true;
                }
                if ui.add(theme::tool_button("Hide")).clicked() {
                    let selected = self.selection.clone();
                    for id in selected {
                        if let Some(actor) = self.project.scene.find_mut(id) {
                            actor.visible = false;
                        }
                    }
                    self.project.dirty = true;
                }
            });
            ui.add_space(6.0);
            for id in self.selection.iter().take(12) {
                if let Some(actor) = self.project.scene.find(*id) {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        icons.show(ui, actor.kind.icon(), 12.0, TEXT_DIM);
                        ui.label(RichText::new(&actor.name).size(SMALL).color(TEXT));
                    });
                }
            }
            return;
        }
        let Some(id) = self.primary() else {
            ui.vertical_centered(|ui| {
                ui.add_space(18.0);
                icons.show(ui, "hierarchy", 24.0, TEXT_FAINT);
                ui.label(RichText::new("Nothing selected").size(BODY).color(TEXT_DIM));
            });
            section(ui, "World");
            property_row(ui, "Sky", |ui| {
                ui.checkbox(&mut self.project.scene.sky.enabled, "");
            });
            property_row(ui, "Sky Top", |ui| {
                let mut color = Color32::from_rgb(
                    self.project.scene.sky.top_color[0],
                    self.project.scene.sky.top_color[1],
                    self.project.scene.sky.top_color[2],
                );
                if ui.color_edit_button_srgba(&mut color).changed() {
                    self.project.scene.sky.top_color = [color.r(), color.g(), color.b()];
                    self.project.dirty = true;
                }
            });
            property_row(ui, "Horizon", |ui| {
                let mut color = Color32::from_rgb(
                    self.project.scene.sky.horizon_color[0],
                    self.project.scene.sky.horizon_color[1],
                    self.project.scene.sky.horizon_color[2],
                );
                if ui.color_edit_button_srgba(&mut color).changed() {
                    self.project.scene.sky.horizon_color = [color.r(), color.g(), color.b()];
                    self.project.dirty = true;
                }
            });
            property_row(ui, "Sun", |ui| {
                ui.add(
                    egui::DragValue::new(&mut self.project.scene.sky.sun_intensity)
                        .speed(0.02)
                        .range(0.0..=8.0),
                );
            });
            return;
        };
        let Some(actor) = self.project.scene.find(id) else {
            self.selection.clear();
            return;
        };
        let mut updated = actor.clone();
        let filter = self.prop_search.trim().to_lowercase();

        egui::ScrollArea::vertical()
            .id_salt("properties_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    icons.show(ui, updated.kind.icon(), 15.0, Color32::WHITE);
                    ui.label(
                        RichText::new(&updated.name)
                            .size(BODY)
                            .color(TEXT_BRIGHT)
                            .strong(),
                    );
                });
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("{}  ·  id {}", updated.kind.ue_class(), updated.id))
                            .size(SMALL)
                            .color(TEXT_FAINT),
                    );
                });
                theme::divider(ui);

                let matches =
                    |label: &str| filter.is_empty() || label.to_lowercase().contains(&filter);

                if matches("Transform")
                    || matches("Location")
                    || matches("Rotation")
                    || matches("Scale")
                {
                    section(ui, "Transform");
                    if matches("Location") {
                        property_row(ui, "Location", |ui| {
                            vec3_editor(ui, &mut updated.position, 0.05);
                        });
                    }
                    if matches("Rotation") {
                        property_row(ui, "Rotation", |ui| {
                            vec3_editor(ui, &mut updated.rotation, 0.5);
                        });
                    }
                    if matches("Scale") {
                        property_row(ui, "Scale", |ui| {
                            vec3_editor(ui, &mut updated.scale, 0.05);
                        });
                    }
                }

                if matches("Actor")
                    || matches("Visible")
                    || matches("Physics")
                    || matches("Folder")
                    || matches("Color")
                {
                    section(ui, "Actor");
                    if matches("Visible") {
                        property_row(ui, "Visible", |ui| {
                            ui.checkbox(&mut updated.visible, "");
                        });
                    }
                    if matches("Physics") {
                        property_row(ui, "Physics", |ui| {
                            ui.checkbox(&mut updated.dynamic_body, "Dynamic body");
                        });
                    }
                    if matches("Folder") {
                        property_row(ui, "Folder", |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut updated.folder)
                                    .desired_width(ui.available_width())
                                    .font(egui::TextStyle::Small),
                            );
                        });
                    }
                    if matches("Color") {
                        property_row(ui, "Color", |ui| {
                            let mut color = Color32::from_rgb(
                                updated.color[0],
                                updated.color[1],
                                updated.color[2],
                            );
                            if ui.color_edit_button_srgba(&mut color).changed() {
                                updated.color = [color.r(), color.g(), color.b()];
                            }
                        });
                    }
                }

                if matches("Mesh") || matches("Texture") || matches("Material") {
                    section(ui, "Rendering");
                    if matches("Mesh") {
                        property_row(ui, "Mesh", |ui| {
                            let selected = if updated.mesh.is_empty() {
                                "None".to_string()
                            } else {
                                updated.mesh.clone()
                            };
                            egui::ComboBox::from_id_salt("actor_mesh_select")
                                .selected_text(selected)
                                .width(150.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(updated.mesh.is_empty(), "None")
                                        .clicked()
                                    {
                                        updated.mesh.clear();
                                    }
                                    for name in &mesh_names {
                                        if ui
                                            .selectable_label(updated.mesh == *name, name)
                                            .clicked()
                                        {
                                            updated.mesh = name.clone();
                                            let texture = self
                                                .project
                                                .meshes
                                                .iter()
                                                .find(|mesh| mesh.name == *name)
                                                .and_then(|mesh| mesh.texture.clone())
                                                .unwrap_or_default();
                                            updated.texture = texture;
                                        }
                                    }
                                });
                        });
                    }
                    if matches("Texture") {
                        property_row(ui, "Texture", |ui| {
                            let selected = if updated.texture.is_empty() {
                                "None".to_string()
                            } else {
                                updated.texture.clone()
                            };
                            egui::ComboBox::from_id_salt("actor_texture_select")
                                .selected_text(selected)
                                .width(150.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(updated.texture.is_empty(), "None")
                                        .clicked()
                                    {
                                        updated.texture.clear();
                                    }
                                    for name in &image_names {
                                        if ui
                                            .selectable_label(updated.texture == *name, name)
                                            .clicked()
                                        {
                                            updated.texture = name.clone();
                                        }
                                    }
                                });
                        });
                    }
                    if matches("Material") {
                        property_row(ui, "Material", |ui| {
                            let selected = if updated.material.is_empty() {
                                "Built-in shading".to_string()
                            } else {
                                updated.material.clone()
                            };
                            egui::ComboBox::from_id_salt("actor_material_select")
                                .selected_text(selected)
                                .width(150.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(
                                            updated.material.is_empty(),
                                            "Built-in shading",
                                        )
                                        .clicked()
                                    {
                                        updated.material.clear();
                                    }
                                    for material in &self.project.scene.materials {
                                        let name = material.name.clone();
                                        if ui
                                            .selectable_label(updated.material == name, &name)
                                            .clicked()
                                        {
                                            updated.material = name.clone();
                                        }
                                    }
                                });
                        });
                    }
                }

                if updated.kind.is_light()
                    && (matches("Light") || matches("Intensity") || matches("Range") || matches("Color"))
                {
                    section(ui, "Light");
                    property_row(ui, "Type", |ui| {
                        ui.label(
                            RichText::new(updated.kind.ue_class())
                                .size(SMALL)
                                .color(TEXT),
                        );
                    });
                    property_row(ui, "Intensity", |ui| {
                        let auto = if updated.kind.is_directional_light() {
                            1.0
                        } else {
                            8.0
                        };
                        if updated.intensity <= 0.0 {
                            ui.label(RichText::new("auto").size(SMALL).color(TEXT_FAINT));
                            if ui.add(theme::tool_button("Override")).clicked() {
                                updated.intensity = auto;
                            }
                        } else {
                            ui.add(
                                egui::DragValue::new(&mut updated.intensity)
                                    .speed(0.02)
                                    .range(0.0..=24.0),
                            );
                        }
                    });
                    if !updated.kind.is_directional_light() {
                        property_row(ui, "Range", |ui| {
                            ui.add(
                                egui::DragValue::new(&mut updated.range)
                                    .speed(0.1)
                                    .range(0.0..=200.0)
                                    .suffix(" m"),
                            );
                        });
                    }
                    if updated.kind.is_directional_light() {
                        property_row(ui, "Direction", |ui| {
                            let forward = updated.forward();
                            ui.label(
                                RichText::new(format!(
                                    "x {:.2}  y {:.2}  z {:.2}",
                                    forward.x, forward.y, forward.z
                                ))
                                .size(SMALL)
                                .color(TEXT_DIM),
                            );
                        });
                    }
                }

                if matches("Rendering")
                    || matches("Unreal")
                    || matches("Components")
                    || matches("Class")
                {
                    section(ui, "Unreal");
                    property_row(ui, "Class", |ui| {
                        ui.label(
                            RichText::new(updated.kind.ue_class())
                                .size(SMALL)
                                .color(TEXT),
                        );
                    });
                    property_row(ui, "Mobility", |ui| {
                        ui.label(
                            RichText::new(if updated.dynamic_body {
                                "Movable"
                            } else {
                                "Static"
                            })
                            .size(SMALL)
                            .color(TEXT_DIM),
                        );
                    });
                    property_row(ui, "Components", |ui| {
                        let component = if updated.kind.has_mesh() {
                            "StaticMeshComponent"
                        } else {
                            "SceneComponent"
                        };
                        ui.label(RichText::new(component).size(SMALL).color(TEXT_DIM));
                    });
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    if ui.add(theme::tool_button("Focus")).clicked() {
                        self.viewport.camera.focus_on(updated.position);
                    }
                    if ui.add(theme::tool_button("Key Location")).clicked() {
                        self.key_selected(AnimProperty::Position);
                    }
                });
                ui.add_space(6.0);
            });

        if let Some(actor) = self.project.scene.find_mut(id) {
            if !vec3_eq(actor.position, updated.position)
                || !vec3_eq(actor.rotation, updated.rotation)
                || !vec3_eq(actor.scale, updated.scale)
                || actor.visible != updated.visible
                || actor.dynamic_body != updated.dynamic_body
                || actor.color != updated.color
                || actor.folder != updated.folder
                || actor.mesh != updated.mesh
                || actor.texture != updated.texture
                || actor.material != updated.material
                || actor.intensity != updated.intensity
                || actor.range != updated.range
            {
                actor.position = updated.position;
                actor.rotation = updated.rotation;
                actor.scale = updated.scale;
                actor.visible = updated.visible;
                actor.dynamic_body = updated.dynamic_body;
                actor.color = updated.color;
                actor.folder = updated.folder.clone();
                actor.mesh = updated.mesh.clone();
                actor.texture = updated.texture.clone();
                actor.material = updated.material.clone();
                actor.intensity = updated.intensity;
                actor.range = updated.range;
                self.project.dirty = true;
            }
        }
    }

    fn panel_viewport(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        self.viewport_toolbar(ui, icons);
        let rect = ui.available_rect_before_wrap();
        if rect.width() < 4.0 || rect.height() < 4.0 {
            return;
        }
        let show_forward = ui
            .input(|input| input.key_down(egui::Key::G) && !input.modifiers.command);
        let output = viewport::draw(
            ui,
            rect,
            &mut self.viewport,
            &self.project.scene,
            &self.project.meshes,
            &self.selection,
            icons,
            show_forward,
        );
        self.viewport_rect = Some(rect);
        if let Some((ids, additive)) = output.marquee {
            if !additive {
                self.selection.clear();
            }
            for id in ids {
                self.add_selected(id);
            }
        }
        if let Some(id) = output.clicked {
            if output.additive {
                self.toggle_selected(id);
            } else {
                self.select_only(id);
            }
        } else if output.background_clicked && !output.background_additive {
            self.selection.clear();
        }

        let painter = ui.painter_at(rect);
        painter.text(
            rect.left_top() + Vec2::new(10.0, 8.0),
            egui::Align2::LEFT_TOP,
            "Perspective  ·  Lit",
            egui::FontId::proportional(SMALL),
            TEXT_FAINT,
        );
        if self.play != PlayState::Stopped {
            let badge = Rect::from_min_size(
                rect.right_top() + Vec2::new(-84.0, 8.0),
                Vec2::new(74.0, 20.0),
            );
            painter.rect_filled(badge, 2, Color32::from_rgb(0x2C, 0x5A, 0x34));
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                if self.play == PlayState::Playing {
                    "● PLAY"
                } else {
                    "⏸ PAUSED"
                },
                egui::FontId::proportional(SMALL),
                Color32::from_rgb(0x9A, 0xE0, 0xA6),
            );
        }
        self.draw_ui_preview(&painter, rect);
        painter.text(
            rect.right_bottom() + Vec2::new(-10.0, -8.0),
            egui::Align2::RIGHT_BOTTOM,
            "RMB look · WASD/QE fly · Wheel speed · Alt+Wheel zoom · MMB orbit · Shift+MMB pan · F focus",
            egui::FontId::proportional(10.0),
            TEXT_FAINT,
        );
        if ui.input(|input| !input.raw.hovered_files.is_empty()) {
            painter.rect_stroke(
                rect.shrink(4.0),
                2,
                Stroke::new(2.0, Color32::WHITE),
                egui::StrokeKind::Inside,
            );
            let badge = Rect::from_center_size(rect.center(), Vec2::new(260.0, 34.0));
            painter.rect_filled(badge, 3, BG_TOOLBAR);
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                "Drop 3D model or image",
                egui::FontId::proportional(13.0),
                TEXT_BRIGHT,
            );
        }
    }

    fn viewport_toolbar(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        theme::toolbar(ui, |ui| {
            let tools = [
                (Tool::Select, "Select (Q)"),
                (Tool::Move, "Move (W)"),
                (Tool::Rotate, "Rotate (E)"),
                (Tool::Scale, "Scale (R)"),
            ];
            for (tool, tip) in tools {
                if tool_glyph(ui, tool, self.tool == tool, tip).clicked() {
                    self.tool = tool;
                }
            }
            toolbar_separator(ui);

            let playing = self.play == PlayState::Playing;
            let paused = self.play == PlayState::Paused;
            if play_button(ui, playing).clicked() {
                if playing || paused {
                    self.stop_play();
                }
                self.start_play();
            }
            if ui
                .add(pause_button(paused))
                .on_hover_text("Pause (F6)")
                .clicked()
                && self.play != PlayState::Stopped
            {
                self.pause_play();
            }
            if ui.add(stop_button()).on_hover_text("Stop (F7)").clicked() {
                self.stop_play();
            }
            if playing || paused {
                ui.label(
                    RichText::new(if playing { "PLAY" } else { "PAUSED" })
                        .size(SMALL)
                        .color(if playing { OK } else { WARN })
                        .strong(),
                );
                ui.label(
                    RichText::new(format!("{:.1}s", self.sim_time))
                        .size(SMALL)
                        .color(TEXT_DIM),
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icons
                    .button(ui, "gear", 14.0, TEXT_DIM, "About rustreal", false)
                    .clicked()
                {
                    self.show_about = true;
                }
                if ui
                    .add(theme::tool_button(if self.viewport.show_grid {
                        "Grid: On"
                    } else {
                        "Grid: Off"
                    }))
                    .on_hover_text("Toggle the infinite grid (⌘G)")
                    .clicked()
                {
                    self.viewport.show_grid = !self.viewport.show_grid;
                }
                if ui
                    .add(theme::tool_button(if self.viewport.show_icons {
                        "Icons: On"
                    } else {
                        "Icons: Off"
                    }))
                    .on_hover_text("Toggle actor icons")
                    .clicked()
                {
                    self.viewport.show_icons = !self.viewport.show_icons;
                }
                if ui
                    .add(theme::tool_button(if self.ui_preview {
                        "UI: On"
                    } else {
                        "UI: Off"
                    }))
                    .on_hover_text("Toggle UI render preview (F8)")
                    .clicked()
                {
                    self.ui_preview = !self.ui_preview;
                }
                ui.label(
                    RichText::new(format!("Fly {:.1}", self.viewport.camera.speed))
                        .size(SMALL)
                        .color(TEXT_FAINT),
                );
                ui.label(RichText::new("|").size(SMALL).color(TEXT_FAINT));
                ui.label(
                    RichText::new(match self.tool {
                        Tool::Select => "Select",
                        Tool::Move => "Move",
                        Tool::Rotate => "Rotate",
                        Tool::Scale => "Scale",
                    })
                    .size(SMALL)
                    .color(TEXT_FAINT),
                );
            });
        });
    }

    fn panel_lighting(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        let sun_id = self
            .project
            .scene
            .actors
            .iter()
            .find(|actor| actor.kind.is_directional_light())
            .map(|actor| actor.id);

        egui::ScrollArea::vertical()
            .id_salt("lighting_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                section(ui, "Sun");
                if let Some(id) = sun_id {
                    let index = self
                        .project
                        .scene
                        .actors
                        .iter()
                        .position(|actor| actor.id == id)
                        .unwrap_or(0);
                    let name = self.project.scene.actors[index].name.clone();
                    property_row(ui, "Actor", |ui| {
                        ui.label(RichText::new(&name).size(SMALL).color(TEXT));
                    });
                    let mut dirty = false;
                    if let Some(actor) = self.project.scene.actors.get_mut(index) {
                        property_row(ui, "Yaw", |ui| {
                            if ui
                                .add(
                                    egui::DragValue::new(&mut actor.rotation.y)
                                        .speed(0.5)
                                        .suffix("°"),
                                )
                                .changed()
                            {
                                dirty = true;
                            }
                        });
                        property_row(ui, "Pitch", |ui| {
                            if ui
                                .add(
                                    egui::DragValue::new(&mut actor.rotation.x)
                                        .speed(0.5)
                                        .range(-89.0..=89.0)
                                        .suffix("°"),
                                )
                                .changed()
                            {
                                dirty = true;
                            }
                        });
                        property_row(ui, "Intensity", |ui| {
                            let mut value = actor.intensity();
                            if ui
                                .add(
                                    egui::DragValue::new(&mut value)
                                        .speed(0.02)
                                        .range(0.0..=10.0),
                                )
                                .changed()
                            {
                                actor.intensity = value;
                                dirty = true;
                            }
                        });
                        property_row(ui, "Colour", |ui| {
                            let mut color = Color32::from_rgb(
                                actor.color[0],
                                actor.color[1],
                                actor.color[2],
                            );
                            if ui.color_edit_button_srgba(&mut color).changed() {
                                actor.color = [color.r(), color.g(), color.b()];
                                dirty = true;
                            }
                        });
                    }
                    if dirty {
                        self.project.dirty = true;
                    }
                    property_row(ui, "Direction", |ui| {
                        let (travel, _, _) = self.project.scene.sun_light();
                        ui.label(
                            RichText::new(format!(
                                "x {:.2}  y {:.2}  z {:.2}",
                                travel.x, travel.y, travel.z
                            ))
                            .size(SMALL)
                            .color(TEXT_DIM),
                        );
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "No Sun actor: the scene is lit by the Sky settings below.",
                            )
                            .size(SMALL)
                            .color(TEXT_FAINT),
                        );
                    });
                    let mut dirty = false;
                    property_row(ui, "Azimuth", |ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.project.scene.sky.sun_direction.x)
                                    .speed(0.01)
                                    .range(-1.0..=1.0),
                            )
                            .changed()
                        {
                            dirty = true;
                        }
                    });
                    property_row(ui, "Elevation", |ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.project.scene.sky.sun_direction.y)
                                    .speed(0.01)
                                    .range(-1.0..=1.0),
                            )
                            .changed()
                        {
                            dirty = true;
                        }
                    });
                    property_row(ui, "Tilt", |ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.project.scene.sky.sun_direction.z)
                                    .speed(0.01)
                                    .range(-1.0..=1.0),
                            )
                            .changed()
                        {
                            dirty = true;
                        }
                    });
                    property_row(ui, "Intensity", |ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.project.scene.sky.sun_intensity)
                                    .speed(0.02)
                                    .range(0.0..=8.0),
                            )
                            .changed()
                        {
                            dirty = true;
                        }
                    });
                    property_row(ui, "Colour", |ui| {
                        let mut color = Color32::from_rgb(
                            self.project.scene.sky.sun_color[0],
                            self.project.scene.sky.sun_color[1],
                            self.project.scene.sky.sun_color[2],
                        );
                        if ui.color_edit_button_srgba(&mut color).changed() {
                            self.project.scene.sky.sun_color =
                                [color.r(), color.g(), color.b()];
                            dirty = true;
                        }
                    });
                    if dirty {
                        self.project.dirty = true;
                    }
                }

                section(ui, "Sky");
                property_row(ui, "Enabled", |ui| {
                    if ui
                        .checkbox(&mut self.project.scene.sky.enabled, "")
                        .changed()
                    {
                        self.project.dirty = true;
                    }
                });
                property_row(ui, "Top", |ui| {
                    let mut color = Color32::from_rgb(
                        self.project.scene.sky.top_color[0],
                        self.project.scene.sky.top_color[1],
                        self.project.scene.sky.top_color[2],
                    );
                    if ui.color_edit_button_srgba(&mut color).changed() {
                        self.project.scene.sky.top_color = [color.r(), color.g(), color.b()];
                        self.project.dirty = true;
                    }
                });
                property_row(ui, "Horizon", |ui| {
                    let mut color = Color32::from_rgb(
                        self.project.scene.sky.horizon_color[0],
                        self.project.scene.sky.horizon_color[1],
                        self.project.scene.sky.horizon_color[2],
                    );
                    if ui.color_edit_button_srgba(&mut color).changed() {
                        self.project.scene.sky.horizon_color = [color.r(), color.g(), color.b()];
                        self.project.dirty = true;
                    }
                });
                property_row(ui, "Ground", |ui| {
                    let mut color = Color32::from_rgb(
                        self.project.scene.sky.ground_color[0],
                        self.project.scene.sky.ground_color[1],
                        self.project.scene.sky.ground_color[2],
                    );
                    if ui.color_edit_button_srgba(&mut color).changed() {
                        self.project.scene.sky.ground_color = [color.r(), color.g(), color.b()];
                        self.project.dirty = true;
                    }
                });

                section(ui, "Scene lights");
                let light_count = self
                    .project
                    .scene
                    .actors
                    .iter()
                    .filter(|actor| actor.is_light())
                    .count();
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "{light_count} light actor(s) · ambient is derived from the ground and horizon colours"
                        ))
                        .size(SMALL)
                        .color(TEXT_FAINT),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    if ui.add(theme::tool_button("Add Sun")).clicked() {
                        self.add_actor(ActorKind::Sun);
                    }
                    if ui.add(theme::tool_button("Add Sky")).clicked() {
                        self.add_actor(ActorKind::Sky);
                    }
                    if ui.add(theme::tool_button("Add Point Light")).clicked() {
                        self.add_actor(ActorKind::Light);
                    }
                });
                ui.add_space(6.0);
                let _ = icons;
            });
    }

    fn panel_shaders(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        theme::toolbar(ui, |ui| {
            if ui.add(theme::tool_button("New")).clicked() {
                let index = self.project.scene.materials.len() + 1;
                self.project.scene.materials.push(crate::shader::Material::new(
                    format!("Material {index}"),
                    crate::shader::DEFAULT_SOURCE,
                ));
                self.shader_index = self.project.scene.materials.len() - 1;
                self.project.dirty = true;
            }
            if ui.add(theme::tool_button("Delete")).clicked()
                && self.project.scene.materials.len() > 1
                && self.shader_index < self.project.scene.materials.len()
            {
                let removed = self.project.scene.materials.remove(self.shader_index);
                for actor in &mut self.project.scene.actors {
                    if actor.material == removed.name {
                        actor.material.clear();
                    }
                }
                self.shader_index = self.shader_index.saturating_sub(1);
                self.project.dirty = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} material{}",
                        self.project.scene.materials.len(),
                        if self.project.scene.materials.len() == 1 {
                            ""
                        } else {
                            "s"
                        }
                    ))
                    .size(SMALL)
                    .color(TEXT_FAINT),
                );
            });
        });

        if self.shader_index >= self.project.scene.materials.len() {
            self.shader_index = self.project.scene.materials.len().saturating_sub(1);
        }

        ui.horizontal_wrapped(|ui| {
            for (index, material) in self.project.scene.materials.iter().enumerate() {
                let selected = index == self.shader_index;
                if ui
                    .selectable_label(
                        selected,
                        RichText::new(&material.name).size(SMALL).color(if selected {
                            TEXT_BRIGHT
                        } else {
                            TEXT_DIM
                        }),
                    )
                    .clicked()
                {
                    self.shader_index = index;
                }
            }
        });
        theme::divider(ui);

        let index = self.shader_index;
        if let Some(material) = self.project.scene.materials.get_mut(index) {
            property_row(ui, "Name", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut material.name)
                        .desired_width(ui.available_width().min(220.0))
                        .font(egui::TextStyle::Small),
                );
            });
            ui.add_space(4.0);
            let response = ui.add(
                egui::TextEdit::multiline(&mut material.source)
                    .font(egui::TextStyle::Monospace)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(10),
            );
            if response.changed() {
                self.project.dirty = true;
            }
        }

        let status = self
            .project
            .scene
            .materials
            .get(index)
            .map(|material| material.compile());
        match status {
            Some(Ok(_)) => {
                ui.label(
                    RichText::new("● compiled")
                        .size(SMALL)
                        .color(Color32::from_rgb(0x7A, 0xD8, 0x92)),
                );
            }
            Some(Err(err)) => {
                ui.label(RichText::new(format!("● {err}")).size(SMALL).color(ERR));
            }
            None => {}
        }

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(2.0);
            for (label, source) in [
                ("Lit", crate::shader::DEFAULT_SOURCE),
                ("Unlit", crate::shader::UNLIT_SOURCE),
                ("Checker", crate::shader::CHECKER_SOURCE),
                ("Rim", crate::shader::RIM_SOURCE),
            ] {
                if ui.add(theme::tool_button(label)).clicked() {
                    if let Some(material) = self.project.scene.materials.get_mut(index) {
                        material.source = source.to_string();
                        self.project.dirty = true;
                    }
                }
            }
            if ui.add(theme::tool_button("Assign to selection")).clicked() {
                let name = self
                    .project
                    .scene
                    .materials
                    .get(index)
                    .map(|material| material.name.clone());
                if let Some(name) = name {
                    for id in self.selection.clone() {
                        if let Some(actor) = self.project.scene.find_mut(id) {
                            actor.material = name.clone();
                            self.project.dirty = true;
                        }
                    }
                    self.log(
                        Severity::Note,
                        format!("Assigned material “{name}” to selection"),
                    );
                }
            }
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(2.0);
            ui.label(
                RichText::new(
                    "inputs: albedo normal light_dir view_dir sun_color ambient world_pos time rough metal · assign to `color`",
                )
                .size(9.5)
                .color(TEXT_FAINT),
            );
            let _ = icons;
        });
    }

    fn panel_output(&mut self, ui: &mut egui::Ui) {
        theme::toolbar(ui, |ui| {
            if ui.add(theme::tool_button("Clear")).clicked() {
                self.log.clear();
            }
            ui.label(
                RichText::new(format!("{} entries", self.log.len()))
                    .size(SMALL)
                    .color(TEXT_FAINT),
            );
        });
        egui::ScrollArea::vertical()
            .id_salt("output_scroll")
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for line in &self.log {
                    let color = match line.level {
                        Severity::Error | Severity::Fatal => ERR,
                        Severity::Warning => WARN,
                        _ => TEXT_DIM,
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("[{:6.2}]", line.time))
                                .monospace()
                                .size(SMALL)
                                .color(TEXT_FAINT),
                        );
                        ui.label(
                            RichText::new(line.level.label())
                                .monospace()
                                .size(SMALL)
                                .color(color),
                        );
                        ui.label(
                            RichText::new(&line.text)
                                .monospace()
                                .size(SMALL)
                                .color(TEXT),
                        );
                    });
                }
            });
    }

    fn panel_content(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        let mut import = false;
        let mut import_mesh = false;
        let mut rescan = false;
        theme::toolbar(ui, |ui| {
            if ui.add(theme::tool_button("Import 3D…")).clicked() {
                import_mesh = true;
            }
            if ui.add(theme::tool_button("Import Image…")).clicked() {
                import = true;
            }
            if self.project.format == ProjectFormat::Unreal
                && ui.add(theme::tool_button("Rescan")).clicked()
            {
                rescan = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} mesh{} · {} image{} · {} asset{}",
                        self.project.meshes.len(),
                        if self.project.meshes.len() == 1 {
                            ""
                        } else {
                            "es"
                        },
                        self.project.images.len(),
                        if self.project.images.len() == 1 {
                            ""
                        } else {
                            "s"
                        },
                        self.project.assets.len(),
                        if self.project.assets.len() == 1 {
                            ""
                        } else {
                            "s"
                        },
                    ))
                    .size(SMALL)
                    .color(TEXT_FAINT),
                );
            });
        });

        if import_mesh {
            if let Some(files) = rfd::FileDialog::new()
                .set_title("Import 3D assets into the project")
                .add_filter(
                    "3D models",
                    &[
                        "obj", "gltf", "glb", "fbx", "blend", "dae", "3ds", "stl", "ply", "x",
                        "lwo", "lws", "ac", "ms3d", "md5mesh", "smd", "b3d", "off", "ifc", "x3d",
                        "ase",
                    ],
                )
                .pick_files()
            {
                for file in files {
                    match self.project.add_mesh(&file) {
                        Ok(name) => {
                            self.log(Severity::Note, format!("Imported 3D asset {name}"));
                            self.dock.set_active(PanelId::Content);
                        }
                        Err(err) => self.log(Severity::Error, format!("3D import failed: {err}")),
                    }
                }
            }
        }
        if import {
            if let Some(files) = rfd::FileDialog::new()
                .set_title("Import images into the project")
                .add_filter(
                    "Images",
                    &[
                        "png", "jpg", "jpeg", "gif", "webp", "bmp", "tga", "tif", "tiff",
                    ],
                )
                .pick_files()
            {
                for file in files {
                    match self.project.add_image(&file) {
                        Ok(name) => self.log(Severity::Note, format!("Imported image {name}")),
                        Err(err) => {
                            self.log(Severity::Error, format!("Image import failed: {err}"))
                        }
                    }
                }
            }
        }
        if rescan {
            self.project.reload_assets();
            self.log(Severity::Note, "Content rescanned (.uasset/.umap)");
        }

        egui::ScrollArea::vertical()
            .id_salt("content_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.project.meshes.is_empty()
                    && self.project.images.is_empty()
                    && self.project.assets.is_empty()
                {
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                "Drop .obj/.gltf/.fbx/.blend or images here, or use Import 3D / Import Image.",
                            )
                            .size(SMALL)
                            .color(TEXT_FAINT),
                        );
                    });
                    return;
                }

                let mut add_mesh_actor: Option<String> = None;
                let mut remove_meshes: Vec<String> = Vec::new();
                if !self.project.meshes.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("3D ASSETS")
                                .size(9.0)
                                .color(TEXT_FAINT)
                                .strong(),
                        );
                    });
                    for index in 0..self.project.meshes.len() {
                        let (name, format, triangles, animations, error) = {
                            let mesh = &self.project.meshes[index];
                            (
                                mesh.name.clone(),
                                mesh.format.clone(),
                                mesh.triangle_count(),
                                mesh.animations.len(),
                                mesh.error.clone(),
                            )
                        };
                        let hint = match &error {
                            Some(error) => format!("{name}
{error}"),
                            None => format!(
                                "{name}
{triangles} triangles · {format} · {animations} animation(s)
Double-click to add a Static Mesh Actor"
                            ),
                        };
                        let row = theme::list_row(ui, false, Some(&hint), |ui| {
                            icons.show(ui, "cube", 13.0, Color32::WHITE);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&name).size(SMALL).color(TEXT));
                                ui.label(
                                    RichText::new(if let Some(error) = &error {
                                        format!("error: {}", truncate(error, 54))
                                    } else {
                                        format!("{triangles} tris · {format}")
                                    })
                                    .size(9.5)
                                    .color(if error.is_some() { ERR } else { TEXT_FAINT }),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(if animations > 0 {
                                        format!("{animations} anim")
                                    } else {
                                        String::new()
                                    })
                                    .size(9.5)
                                    .color(ACCENT),
                                );
                            });
                        });
                        if row.double_clicked() {
                            add_mesh_actor = Some(name.clone());
                        }
                        let remove_name = name.clone();
                        row.context_menu(|ui| {
                            if ui.button("Add Static Mesh Actor").clicked() {
                                add_mesh_actor = Some(name.clone());
                                ui.close();
                            }
                            if ui.button("Remove 3D Asset").clicked() {
                                remove_meshes.push(remove_name.clone());
                                ui.close();
                            }
                        });
                    }
                }
                if let Some(name) = add_mesh_actor {
                    self.add_mesh_actor(&name);
                }
                for name in remove_meshes {
                    self.project.remove_mesh(&name);
                    self.thumbs.remove(&name);
                }

                let ctx = ui.ctx().clone();
                let image_count = self.project.images.len();
                let mut remove_images: Vec<String> = Vec::new();
                for index in 0..image_count {
                    let (name, mime, size) = {
                        let image = &self.project.images[index];
                        (image.name.clone(), image.mime.clone(), image.bytes.len())
                    };
                    let texture = if let Some(texture) = self.thumbs.get(&name) {
                        Some(texture.clone())
                    } else {
                        let bytes = self.project.images[index].bytes.clone();
                        self.texture_for(&ctx, &name, &bytes)
                    };
                    let remove_name = name.clone();
                    let row = theme::list_row(ui, false, Some(&name), |ui| {
                        if let Some(texture) = &texture {
                            ui.add(
                                egui::Image::new(egui::load::SizedTexture::new(
                                    texture.id(),
                                    Vec2::splat(38.0),
                                ))
                                .tint(Color32::WHITE),
                            );
                        } else {
                            icons.show(ui, "material", 24.0, TEXT_FAINT);
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&name).size(SMALL).color(TEXT));
                            ui.label(
                                RichText::new(format!(
                                    "{} · {:.1} KiB",
                                    mime,
                                    size as f32 / 1024.0
                                ))
                                .size(10.0)
                                .color(TEXT_FAINT),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(if self.project.format == ProjectFormat::Rrpf {
                                    "embedded"
                                } else {
                                    "Content/Images"
                                })
                                .size(10.0)
                                .color(if self.project.format == ProjectFormat::Rrpf {
                                    ACCENT
                                } else {
                                    TEXT_FAINT
                                }),
                            );
                        });
                    });
                    row.context_menu(|ui| {
                        if ui.button("Remove Image").clicked() {
                            remove_images.push(remove_name.clone());
                            ui.close();
                        }
                    });
                }
                for name in remove_images {
                    self.project.remove_image(&name);
                    self.thumbs.remove(&name);
                }

                if self.project.format == ProjectFormat::Unreal {
                    let mut rebuild: Option<String> = None;
                    for asset in &self.project.assets {
                        let detail = match &asset.error {
                            Some(err) => err.clone(),
                            None => {
                                let classes = asset.class_summary();
                                if classes.is_empty() {
                                    format!("{} exports · UE{}", asset.exports, asset.engine)
                                } else {
                                    format!(
                                        "{} exports · UE{} · {}",
                                        asset.exports, asset.engine, classes
                                    )
                                }
                            }
                        };
                        let hint = format!(
                            "{}\npackage: {}\nclasses: {}\n{}",
                            asset.relative,
                            if asset.package.is_empty() {
                                "-"
                            } else {
                                &asset.package
                            },
                            if asset.classes.is_empty() {
                                "-".to_string()
                            } else {
                                asset.classes.join(", ")
                            },
                            detail
                        );
                        let row = theme::list_row(ui, false, Some(&hint), |ui| {
                            icons.show(ui, "level", 12.0, Color32::from_rgb(0x8A, 0xA8, 0xD8));
                            ui.label(RichText::new(&asset.name).size(SMALL).color(TEXT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(if asset.is_map() {
                                        format!("level · {}", asset.actor_classes.len())
                                    } else {
                                        truncate(&asset.class, 18)
                                    })
                                    .size(SMALL)
                                    .color(TEXT_FAINT),
                                );
                            });
                        });
                        if asset.is_map() {
                            row.context_menu(|ui| {
                                if ui.button("Rebuild Scene from This Level").clicked() {
                                    rebuild = Some(asset.relative.clone());
                                    ui.close();
                                }
                            });
                        }
                    }
                    if let Some(relative) = rebuild {
                        match self.project.build_scene_from_map(&relative) {
                            Ok(result) => {
                                let mut message = format!(
                                    "Rebuilt scene from {relative}: {} actors",
                                    result.added
                                );
                                if !result.skipped.is_empty() {
                                    let skipped: Vec<String> = result
                                        .skipped
                                        .iter()
                                        .map(|(class, count)| format!("{class}×{count}"))
                                        .collect();
                                    message.push_str(&format!(
                                        "; skipped {}",
                                        skipped.join(", ")
                                    ));
                                }
                                self.log(Severity::Note, message);
                                self.status = format!("Imported {} actors", result.added);
                            }
                            Err(err) => self.log(Severity::Error, format!("Level import failed: {err}")),
                        }
                    }
                }
            });
    }

    fn texture_for(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        bytes: &[u8],
    ) -> Option<egui::TextureHandle> {
        if let Some(texture) = self.thumbs.get(name) {
            return Some(texture.clone());
        }
        let image = image::load_from_memory(bytes).ok()?;
        let resized = image::imageops::resize(
            &image.to_rgba8(),
            48,
            48,
            image::imageops::FilterType::Triangle,
        );
        let color = egui::ColorImage::from_rgba_unmultiplied([48, 48], resized.as_raw());
        let texture = ctx.load_texture(
            format!("project-image/{name}"),
            color,
            egui::TextureOptions::LINEAR,
        );
        self.thumbs.insert(name.to_string(), texture.clone());
        Some(texture)
    }

    fn panel_scripts(&mut self, ui: &mut egui::Ui) {
        let mut create = false;
        let mut check = false;
        let mut save = false;
        theme::toolbar(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_script_name)
                    .hint_text("Script name")
                    .desired_width(110.0)
                    .margin(Vec2::new(4.0, 2.0)),
            );
            if ui.add(theme::tool_button("+ C++")).clicked() {
                create = true;
            }
            if ui.add(theme::tool_button("Check")).clicked() {
                check = true;
            }
            if ui.add(theme::tool_button("Save")).clicked() {
                save = true;
            }
        });

        if create {
            let name = self.new_script_name.clone();
            match self.project.create_script(&name) {
                Ok(()) => {
                    self.log(Severity::Note, format!("Created script {name}.cpp"));
                    self.new_script_name.clear();
                }
                Err(err) => self.log(Severity::Error, err),
            }
        }
        if check {
            if let Some(script) = self.project.scripts.get_mut(self.active_script) {
                script.diagnostics = cpp::check_source(&script.name, &script.code);
                let errors = script
                    .diagnostics
                    .iter()
                    .filter(|diagnostic| {
                        matches!(diagnostic.severity, Severity::Error | Severity::Fatal)
                    })
                    .count();
                let name = script.name.clone();
                self.log(
                    if errors > 0 {
                        Severity::Warning
                    } else {
                        Severity::Note
                    },
                    format!("{name}: {errors} errors, libclang ready"),
                );
            }
        }
        if save {
            self.save();
        }

        if self.project.scripts.is_empty() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "No scripts yet. Create a .cpp file; checks run through libclang.",
                    )
                    .size(SMALL)
                    .color(TEXT_FAINT),
                );
            });
            return;
        }

        ui.horizontal_wrapped(|ui| {
            ui.add_space(4.0);
            for (index, script) in self.project.scripts.iter().enumerate() {
                let selected = index == self.active_script;
                let label = RichText::new(&script.name).size(SMALL).color(if selected {
                    TEXT_BRIGHT
                } else {
                    TEXT_DIM
                });
                let button = egui::Button::new(label)
                    .fill(if selected { SELECTED } else { BG_HEADER })
                    .stroke(Stroke::new(
                        1.0,
                        if selected { Color32::WHITE } else { BORDER },
                    ))
                    .corner_radius(2);
                if ui.add(button).clicked() {
                    self.active_script = index;
                }
            }
        });
        ui.add_space(2.0);

        if let Some(script) = self.project.scripts.get_mut(self.active_script) {
            let diagnostics = script.diagnostics.clone();
            egui::ScrollArea::vertical()
                .id_salt("script_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let response = ui.add(
                        egui::TextEdit::multiline(&mut script.code)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(10)
                            .font(egui::TextStyle::Monospace),
                    );
                    if response.changed() {
                        script.dirty = true;
                        self.project.dirty = true;
                    }
                });
            if !diagnostics.is_empty() {
                theme::divider(ui);
                for diagnostic in diagnostics.iter().take(8) {
                    let color = match diagnostic.severity {
                        Severity::Error | Severity::Fatal => ERR,
                        Severity::Warning => WARN,
                        Severity::Note => TEXT_DIM,
                    };
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.0, color);
                        ui.label(
                            RichText::new(format!(
                                "{}:{}:{}",
                                diagnostic.severity.label(),
                                diagnostic.line,
                                diagnostic.column
                            ))
                            .monospace()
                            .size(SMALL)
                            .color(color),
                        );
                        ui.label(
                            RichText::new(&diagnostic.message)
                                .monospace()
                                .size(SMALL)
                                .color(TEXT_DIM),
                        );
                    });
                }
            }
        }
    }

    fn panel_animation(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        let mut new_clip = false;
        let mut delete_clip = false;
        let mut play = false;
        let mut stop = false;
        let mut pause = false;

        let clip_count = self.project.scene.animations.len();
        let mut switch_clip: Option<usize> = None;
        theme::toolbar(ui, |ui| {
            if clip_count == 0 {
                ui.label(RichText::new("No clips").size(SMALL).color(TEXT_FAINT));
            } else {
                let current = self
                    .project
                    .scene
                    .clip(self.anim.clip)
                    .map(|clip| clip.name.clone())
                    .unwrap_or_else(|| "Clip".to_string());
                egui::ComboBox::from_id_salt("anim_clip")
                    .selected_text(current)
                    .width(140.0)
                    .show_ui(ui, |ui| {
                        for (index, clip) in self.project.scene.animations.iter().enumerate() {
                            if ui
                                .selectable_label(self.anim.clip == index, &clip.name)
                                .clicked()
                            {
                                switch_clip = Some(index);
                            }
                        }
                    });
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.anim.new_name)
                    .hint_text("New clip")
                    .desired_width(90.0)
                    .margin(Vec2::new(4.0, 2.0)),
            );
            if ui.add(theme::tool_button("+ Clip")).clicked() {
                new_clip = true;
            }
            if clip_count > 0 && ui.add(theme::tool_button("Delete Clip")).clicked() {
                delete_clip = true;
            }
            toolbar_separator(ui);
            if ui
                .add(theme::tool_button(if self.anim.playing {
                    "Pause"
                } else {
                    "Play"
                }))
                .clicked()
            {
                if self.anim.playing {
                    pause = true;
                } else {
                    play = true;
                }
            }
            if ui.add(theme::tool_button("Stop")).clicked() {
                stop = true;
            }
        });

        if let Some(index) = switch_clip {
            self.stop_animation();
            self.anim.clip = index;
        }
        if new_clip {
            self.stop_animation();
            let name = if self.anim.new_name.trim().is_empty() {
                format!("Clip {}", self.project.scene.animations.len() + 1)
            } else {
                self.anim.new_name.trim().to_string()
            };
            self.project
                .scene
                .animations
                .push(crate::scene::AnimationClip::new(name));
            self.anim.clip = self.project.scene.animations.len() - 1;
            self.anim.time = 0.0;
            self.anim.new_name.clear();
            self.project.dirty = true;
            self.log(Severity::Note, "Animation clip created");
        }
        if delete_clip && clip_count > 0 {
            self.stop_animation();
            self.project.scene.animations.remove(self.anim.clip);
            self.anim.clip = 0;
            self.project.dirty = true;
        }
        if play {
            self.start_animation();
        }
        if pause {
            self.anim.playing = false;
        }
        if stop {
            self.stop_animation();
        }

        let Some(clip_index) = self
            .project
            .scene
            .animations
            .get(self.anim.clip)
            .map(|_| self.anim.clip)
        else {
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Create a clip to animate actor location, rotation and scale. Keys are saved inside the project.",
                    )
                    .size(SMALL)
                    .color(TEXT_FAINT),
                );
            });
            return;
        };

        let mut duration = self.project.scene.animations[clip_index].duration;
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("Duration").size(SMALL).color(TEXT_DIM));
            if ui
                .add(
                    egui::DragValue::new(&mut duration)
                        .speed(0.05)
                        .range(0.1..=600.0)
                        .max_decimals(2),
                )
                .changed()
            {
                self.project.scene.animations[clip_index].duration = duration;
                self.project.dirty = true;
            }
            ui.label(RichText::new("seconds").size(SMALL).color(TEXT_FAINT));
        });

        let clip = self.project.scene.animations[clip_index].clone();
        let new_time = timeline(ui, &clip, self.anim.time, self.primary());
        if let Some(time) = new_time {
            self.anim.time = time;
            if self.anim.base.is_some() {
                self.apply_animation_time(time);
            }
        }

        let Some(id) = self.primary() else {
            ui.add_space(8.0);
            ui.label(
                RichText::new("Select an actor to key its transform.")
                    .size(SMALL)
                    .color(TEXT_FAINT),
            );
            return;
        };
        let Some(actor) = self.project.scene.find(id) else {
            return;
        };
        let name = actor.name.clone();
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            icons.show(ui, "sequence", 13.0, ACCENT);
            ui.label(
                RichText::new(format!("Keying: {name}"))
                    .size(SMALL)
                    .color(TEXT_DIM),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_space(6.0);
            for property in AnimProperty::ALL {
                if ui
                    .add(theme::tool_button(&format!("Key {}", property.label())))
                    .clicked()
                {
                    self.key_selected(property);
                }
            }
        });

        egui::ScrollArea::vertical()
            .id_salt("anim_tracks")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let clip = self.project.scene.animations[clip_index].clone();
                for (track_index, track) in clip.tracks.iter().enumerate() {
                    let actor_name = self
                        .project
                        .scene
                        .find(track.actor_id)
                        .map(|actor| actor.name.clone())
                        .unwrap_or_else(|| format!("Actor {}", track.actor_id));
                    let selected = track.actor_id == id;
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("{actor_name} · {}", track.property.label()))
                                .size(SMALL)
                                .color(if selected { TEXT } else { TEXT_DIM })
                                .strong(),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{} keys", track.keys.len()))
                                    .size(10.0)
                                    .color(TEXT_FAINT),
                            );
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(10.0);
                        let mut delete_key: Option<usize> = None;
                        for (key_index, key) in track.keys.iter().enumerate() {
                            let button = egui::Button::new(
                                RichText::new(format!("◆ {:.2}s", key.time))
                                    .size(10.0)
                                    .color(if (key.time - self.anim.time).abs() < 0.01 {
                                        TEXT_BRIGHT
                                    } else {
                                        TEXT_DIM
                                    }),
                            )
                            .fill(if (key.time - self.anim.time).abs() < 0.01 {
                                SELECTED
                            } else {
                                BG_HEADER
                            })
                            .corner_radius(2);
                            let response = ui.add(button);
                            if response.clicked() {
                                self.anim.time = key.time;
                            }
                            response.context_menu(|ui| {
                                if ui.button("Delete Key").clicked() {
                                    delete_key = Some(key_index);
                                    ui.close();
                                }
                            });
                        }
                        if let Some(index) = delete_key {
                            self.project.scene.animations[clip_index].tracks[track_index]
                                .keys
                                .remove(index);
                            self.project.dirty = true;
                        }
                    });
                }
                if clip.tracks.is_empty() {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("No keys yet. Move the actor, set a time and press Key.")
                                .size(SMALL)
                                .color(TEXT_FAINT),
                        );
                    });
                }
            });
    }

    fn key_selected(&mut self, property: AnimProperty) {
        let Some(id) = self.primary() else {
            return;
        };
        let Some(actor) = self.project.scene.find(id) else {
            return;
        };
        let value = match property {
            AnimProperty::Position => actor.position,
            AnimProperty::Rotation => actor.rotation,
            AnimProperty::Scale => actor.scale,
        };
        let time = self.anim.time;
        let index = self.anim.clip;
        if let Some(clip) = self.project.scene.clip_mut(index) {
            clip.duration = clip.duration.max(time + 0.01);
            clip.set_key(id, property, time, value);
            self.project.dirty = true;
            self.log(
                Severity::Note,
                format!("Key set: {} at {:.2}s", property.label(), time),
            );
        }
    }

    fn panel_ui(&mut self, ui: &mut egui::Ui, icons: &IconSet) {
        let mut add_kind: Option<UiWidgetKind> = None;
        let mut delete = false;
        let mut toggle_preview = false;
        theme::toolbar(ui, |ui| {
            if ui
                .add(theme::tool_button(if self.ui_preview {
                    "Stop Render"
                } else {
                    "Render"
                }))
                .clicked()
            {
                toggle_preview = true;
            }
            toolbar_separator(ui);
            for kind in UiWidgetKind::ALL {
                if ui
                    .add(theme::tool_button(&format!("+ {}", kind.label())))
                    .clicked()
                {
                    add_kind = Some(kind);
                }
            }
            toolbar_separator(ui);
            if ui.add(theme::tool_button("Delete")).clicked() {
                delete = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} widgets · {}×{}",
                        self.project.scene.ui.widgets.len(),
                        self.project.scene.ui.size[0] as i32,
                        self.project.scene.ui.size[1] as i32
                    ))
                    .size(SMALL)
                    .color(TEXT_FAINT),
                );
            });
        });
        if toggle_preview {
            self.ui_preview = !self.ui_preview;
            if self.ui_preview {
                self.dock.set_active(PanelId::Viewport);
            }
        }
        if let Some(kind) = add_kind {
            let id = self.project.scene.ui.add(kind);
            self.ui_selection = Some(id);
            self.project.dirty = true;
        }
        if delete {
            if let Some(id) = self.ui_selection.take() {
                self.project.scene.ui.remove(id);
                self.project.dirty = true;
            }
        }

        let body = ui.available_rect_before_wrap();
        if body.width() < 40.0 || body.height() < 40.0 {
            return;
        }
        let inspector_width = if body.width() > 620.0 { 260.0 } else { 0.0 };
        let canvas_rect = Rect::from_min_max(
            body.min,
            egui::pos2(body.max.x - inspector_width, body.max.y),
        );
        let inspector_rect = Rect::from_min_max(
            egui::pos2(body.max.x - inspector_width + 1.0, body.min.y),
            body.max,
        );

        let canvas_size = self.project.scene.ui.size;
        let available = canvas_rect.shrink(10.0);
        let scale = (available.width() / canvas_size[0].max(1.0))
            .min(available.height() / canvas_size[1].max(1.0))
            .clamp(0.02, 1.5);
        let scaled = Vec2::new(canvas_size[0] * scale, canvas_size[1] * scale);
        let canvas_box = Rect::from_center_size(canvas_rect.center(), scaled);

        let painter = ui.painter_at(canvas_rect);
        painter.rect_filled(canvas_rect, 0, BG_VIEWPORT);
        painter.rect_filled(canvas_box, 0, Color32::from_rgb(0x18, 0x1B, 0x22));
        painter.rect_stroke(
            canvas_box,
            0,
            Stroke::new(1.0, BORDER),
            egui::StrokeKind::Inside,
        );
        // Safe-area guides.
        painter.rect_stroke(
            canvas_box.shrink(24.0 * scale),
            0,
            Stroke::new(1.0, BORDER_SOFT),
            egui::StrokeKind::Inside,
        );

        let canvas_response = ui.interact(
            canvas_box,
            ui.make_persistent_id("ui-canvas-background"),
            Sense::click(),
        );
        let widgets = self.project.scene.ui.widgets.clone();
        let mut new_selection = self.ui_selection;
        let mut moved: Option<(usize, Vec2)> = None;
        let mut widget_clicked = false;
        let ctx = ui.ctx().clone();

        for (index, widget) in widgets.iter().enumerate() {
            if !widget.visible {
                continue;
            }
            let rect = Rect::from_min_size(
                canvas_box.min + Vec2::new(widget.position[0], widget.position[1]) * scale,
                Vec2::new(widget.size[0], widget.size[1]) * scale,
            );
            let fill = Color32::from_rgba_unmultiplied(
                widget.color[0],
                widget.color[1],
                widget.color[2],
                widget.color[3],
            );
            match widget.kind {
                UiWidgetKind::Text => {}
                UiWidgetKind::Button | UiWidgetKind::Panel => {
                    painter.rect_filled(rect, 3, fill);
                    painter.rect_stroke(
                        rect,
                        3,
                        Stroke::new(1.0, BORDER),
                        egui::StrokeKind::Inside,
                    );
                }
                UiWidgetKind::Image => {
                    if let Some(texture) = self.widget_texture(&ctx, &widget.image) {
                        painter.image(
                            texture.id(),
                            rect,
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        painter.rect_filled(rect, 2, Color32::from_rgb(0x30, 0x34, 0x3C));
                        icons.show(
                            &mut ui.new_child(
                                egui::UiBuilder::new().max_rect(rect).layout(
                                    Layout::centered_and_justified(egui::Direction::TopDown),
                                ),
                            ),
                            "material",
                            20.0,
                            TEXT_FAINT,
                        );
                    }
                }
            }
            let text_color = Color32::from_rgba_unmultiplied(
                widget.text_color[0],
                widget.text_color[1],
                widget.text_color[2],
                widget.text_color[3],
            );
            if !widget.text.is_empty() && widget.kind != UiWidgetKind::Image {
                let align = match widget.kind {
                    UiWidgetKind::Text => egui::Align2::LEFT_TOP,
                    _ => egui::Align2::CENTER_CENTER,
                };
                let pos = match widget.kind {
                    UiWidgetKind::Text => rect.left_top() + Vec2::splat(4.0 * scale),
                    _ => rect.center(),
                };
                painter.text(
                    pos,
                    align,
                    &widget.text,
                    egui::FontId::proportional((widget.font_size * scale).max(6.0)),
                    text_color,
                );
            }

            let response = ui.interact(
                rect,
                ui.make_persistent_id(("ui-widget", widget.id)),
                Sense::click_and_drag(),
            );
            if response.clicked() {
                new_selection = Some(widget.id);
                widget_clicked = true;
            }
            if response.dragged() {
                let delta = ui.input(|input| input.pointer.delta());
                moved = Some((index, delta / scale.max(0.001)));
            }
            if self.ui_selection == Some(widget.id) {
                painter.rect_stroke(
                    rect,
                    3,
                    Stroke::new(2.0, Color32::WHITE),
                    egui::StrokeKind::Outside,
                );
                for corner in [
                    rect.left_top(),
                    rect.right_top(),
                    rect.left_bottom(),
                    rect.right_bottom(),
                ] {
                    painter.rect_filled(
                        Rect::from_center_size(corner, Vec2::splat(5.0)),
                        0,
                        Color32::WHITE,
                    );
                }
            }
        }
        if let Some((index, delta)) = moved {
            if let Some(widget) = self.project.scene.ui.widgets.get_mut(index) {
                widget.position[0] += delta.x;
                widget.position[1] += delta.y;
                self.project.dirty = true;
            }
        }
        // A click on empty canvas deselects.
        if canvas_response.clicked() && !widget_clicked {
            new_selection = None;
        }
        self.ui_selection = new_selection;

        if inspector_width > 0.0 {
            let mut inspector = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("ui_inspector")
                    .max_rect(inspector_rect.shrink2(Vec2::new(6.0, 4.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            inspector.label(
                RichText::new("UI WIDGET")
                    .size(9.0)
                    .color(TEXT_FAINT)
                    .strong(),
            );
            let Some(id) = self.ui_selection else {
                inspector.label(
                    RichText::new("Select a widget on the canvas")
                        .size(SMALL)
                        .color(TEXT_DIM),
                );
                return;
            };
            let Some(mut widget) = self.project.scene.ui.find(id).cloned() else {
                return;
            };
            inspector.label(
                RichText::new(widget.kind.label())
                    .size(BODY)
                    .color(TEXT_BRIGHT)
                    .strong(),
            );
            inspector.add_space(2.0);
            inspector.label(RichText::new("Name").size(10.0).color(TEXT_FAINT));
            inspector.add(
                egui::TextEdit::singleline(&mut widget.name)
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Small),
            );
            if widget.kind != UiWidgetKind::Image {
                inspector.label(RichText::new("Text").size(10.0).color(TEXT_FAINT));
                inspector.add(
                    egui::TextEdit::singleline(&mut widget.text)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Small),
                );
            }
            inspector.horizontal(|ui| {
                ui.label(RichText::new("X").size(9.0).color(TEXT_FAINT));
                ui.add(egui::DragValue::new(&mut widget.position[0]).speed(1.0));
                ui.label(RichText::new("Y").size(9.0).color(TEXT_FAINT));
                ui.add(egui::DragValue::new(&mut widget.position[1]).speed(1.0));
            });
            inspector.horizontal(|ui| {
                ui.label(RichText::new("W").size(9.0).color(TEXT_FAINT));
                ui.add(
                    egui::DragValue::new(&mut widget.size[0])
                        .speed(1.0)
                        .range(1.0..=8192.0),
                );
                ui.label(RichText::new("H").size(9.0).color(TEXT_FAINT));
                ui.add(
                    egui::DragValue::new(&mut widget.size[1])
                        .speed(1.0)
                        .range(1.0..=8192.0),
                );
            });
            inspector.horizontal(|ui| {
                ui.label(RichText::new("Font").size(9.0).color(TEXT_FAINT));
                ui.add(
                    egui::DragValue::new(&mut widget.font_size)
                        .speed(0.5)
                        .range(6.0..=256.0),
                );
            });
            inspector.horizontal(|ui| {
                ui.label(RichText::new("Fill").size(9.0).color(TEXT_FAINT));
                let mut color = Color32::from_rgba_unmultiplied(
                    widget.color[0],
                    widget.color[1],
                    widget.color[2],
                    widget.color[3],
                );
                if ui.color_edit_button_srgba(&mut color).changed() {
                    widget.color = [color.r(), color.g(), color.b(), color.a()];
                }
                let mut text = Color32::from_rgba_unmultiplied(
                    widget.text_color[0],
                    widget.text_color[1],
                    widget.text_color[2],
                    widget.text_color[3],
                );
                if ui.color_edit_button_srgba(&mut text).changed() {
                    widget.text_color = [text.r(), text.g(), text.b(), text.a()];
                }
            });
            if widget.kind == UiWidgetKind::Image {
                inspector.label(RichText::new("Image").size(10.0).color(TEXT_FAINT));
                let current = if widget.image.is_empty() {
                    "None".to_string()
                } else {
                    widget.image.clone()
                };
                egui::ComboBox::from_id_salt("ui_widget_image")
                    .selected_text(current)
                    .show_ui(&mut inspector, |ui| {
                        if ui
                            .selectable_label(widget.image.is_empty(), "None")
                            .clicked()
                        {
                            widget.image.clear();
                        }
                        for image in &self.project.images {
                            if ui
                                .selectable_label(widget.image == image.name, &image.name)
                                .clicked()
                            {
                                widget.image = image.name.clone();
                            }
                        }
                    });
            }
            if let Some(target) = self.project.scene.ui.find_mut(id) {
                if target.name != widget.name
                    || target.text != widget.text
                    || target.position != widget.position
                    || target.size != widget.size
                    || target.font_size != widget.font_size
                    || target.color != widget.color
                    || target.text_color != widget.text_color
                    || target.image != widget.image
                {
                    *target = widget;
                    self.project.dirty = true;
                }
            }
        }
    }

    fn draw_ui_preview(&mut self, painter: &egui::Painter, rect: Rect) {
        if !self.ui_preview {
            return;
        }
        let canvas_size = self.project.scene.ui.size;
        let scale =
            (rect.width() / canvas_size[0].max(1.0)).min(rect.height() / canvas_size[1].max(1.0));
        let scaled = Vec2::new(canvas_size[0] * scale, canvas_size[1] * scale);
        let origin = egui::pos2(
            rect.center().x - scaled.x * 0.5,
            rect.center().y - scaled.y * 0.5,
        );
        let widgets = self.project.scene.ui.widgets.clone();
        let ctx = painter.ctx().clone();
        for widget in &widgets {
            if !widget.visible {
                continue;
            }
            let widget_rect = Rect::from_min_size(
                origin + Vec2::new(widget.position[0], widget.position[1]) * scale,
                Vec2::new(widget.size[0], widget.size[1]) * scale,
            );
            let fill = Color32::from_rgba_unmultiplied(
                widget.color[0],
                widget.color[1],
                widget.color[2],
                widget.color[3],
            );
            match widget.kind {
                UiWidgetKind::Text => {}
                UiWidgetKind::Button | UiWidgetKind::Panel => {
                    painter.rect_filled(widget_rect, (4.0 * scale).max(1.0), fill);
                }
                UiWidgetKind::Image => {
                    if let Some(texture) = self.widget_texture(&ctx, &widget.image) {
                        painter.image(
                            texture.id(),
                            widget_rect,
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        painter.rect_filled(widget_rect, 2, Color32::from_rgb(0x30, 0x34, 0x3C));
                    }
                }
            }
            if !widget.text.is_empty() && widget.kind != UiWidgetKind::Image {
                let text_color = Color32::from_rgba_unmultiplied(
                    widget.text_color[0],
                    widget.text_color[1],
                    widget.text_color[2],
                    widget.text_color[3],
                );
                let (pos, align) = match widget.kind {
                    UiWidgetKind::Text => (
                        widget_rect.left_top() + Vec2::splat(4.0 * scale),
                        egui::Align2::LEFT_TOP,
                    ),
                    _ => (widget_rect.center(), egui::Align2::CENTER_CENTER),
                };
                painter.text(
                    pos,
                    align,
                    &widget.text,
                    egui::FontId::proportional((widget.font_size * scale).max(6.0)),
                    text_color,
                );
            }
        }
        let badge = Rect::from_min_size(
            rect.left_bottom() + Vec2::new(10.0, -28.0),
            Vec2::new(128.0, 20.0),
        );
        painter.rect_filled(badge, 2, Color32::from_black_alpha(170));
        painter.text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            "UI RENDER PREVIEW",
            egui::FontId::proportional(9.0),
            Color32::WHITE,
        );
    }

    fn widget_texture(&mut self, ctx: &egui::Context, name: &str) -> Option<egui::TextureHandle> {
        if name.is_empty() {
            return None;
        }
        if let Some(texture) = self.thumbs.get(name) {
            return Some(texture.clone());
        }
        let bytes = self
            .project
            .images
            .iter()
            .find(|image| image.name == name)?
            .bytes
            .clone();
        self.texture_for(ctx, name, &bytes)
    }

    fn shortcuts_window(&mut self, ctx: &egui::Context) {
        if !self.show_shortcuts {
            return;
        }
        let mut open = true;
        egui::Window::new("Keyboard Shortcuts")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(430.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let rows = [
                    ("Save project", "Cmd/Ctrl + S"),
                    ("Save a copy as .rrpf", "Cmd/Ctrl + Shift + S"),
                    ("Undo", "Cmd/Ctrl + Z"),
                    ("Select all actors", "Cmd/Ctrl + A"),
                    ("Duplicate selection", "Cmd/Ctrl + D"),
                    ("Delete selection", "Delete / Backspace"),
                    ("Deselect / cancel", "Escape"),
                    ("Add or remove from selection", "Shift / Alt / Cmd + click"),
                    ("Marquee select", "Left mouse drag on empty space"),
                    ("Select / Move / Rotate / Scale", "Q / W / E / R"),
                    ("Focus selected", "F"),
                    ("Hide selected", "H"),
                    ("Play / Pause / Stop", "F5 / F6 / F7"),
                    ("UI render preview", "F8"),
                    ("Fly camera", "RMB + WASD / QE"),
                    ("Fly speed / orbit zoom", "Wheel / Alt + Wheel"),
                    ("Orbit / pan", "MMB / Shift + MMB"),
                ];
                egui::Grid::new("shortcut_grid")
                    .num_columns(2)
                    .spacing(Vec2::new(18.0, 4.0))
                    .show(ui, |ui| {
                        for (action, shortcut) in rows {
                            ui.label(RichText::new(action).size(SMALL).color(TEXT));
                            ui.label(
                                RichText::new(shortcut)
                                    .size(SMALL)
                                    .color(ACCENT)
                                    .monospace(),
                            );
                            ui.end_row();
                        }
                    });
            });
        self.show_shortcuts = open;
    }

    fn about_window(&mut self, ctx: &egui::Context, icons: &IconSet) {
        if !self.show_about {
            return;
        }
        let mut open = true;
        egui::Window::new("About rustreal")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    icons.show(ui, "level", 26.0, Color32::WHITE);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("rustreal")
                                .size(16.0)
                                .color(TEXT_BRIGHT)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(format!("Rust editor · {VERSION}"))
                                .size(SMALL)
                                .color(TEXT_DIM),
                        );
                    });
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("libclang: {}", cpp::clang_version()))
                        .size(SMALL)
                        .color(TEXT_DIM),
                );
                ui.label(
                    RichText::new(format!("Project: {}", self.project.path.display()))
                        .size(SMALL)
                        .color(TEXT_DIM),
                );
                ui.label(
                    RichText::new(format!("Format: {}", self.project.format.label()))
                        .size(SMALL)
                        .color(TEXT_DIM),
                );
                ui.label(
                    RichText::new("eframe/egui · rapier3d · uasset · uesave · clang-sys")
                        .size(SMALL)
                        .color(TEXT_FAINT),
                );
            });
        self.show_about = open;
    }
}

impl Drop for EditorState {
    fn drop(&mut self) {
        if let Some(mut child) = self.play_process.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

enum Action {
    Rename(u64, String),
    StartRename(u64, String),
    Duplicate(u64),
    Delete(u64),
    Focus(u64),
    ToggleVisible(u64),
}

enum TabAction {
    Move(PanelId, Slot),
    Close(PanelId),
}

fn actor_menu(ui: &mut egui::Ui, icons: &IconSet, target: &mut Option<ActorKind>) {
    ui.label(
        RichText::new("Primitives")
            .size(10.0)
            .color(TEXT_FAINT),
    );
    for kind in ActorKind::PRIMITIVES {
        if actor_menu_item(ui, icons, kind) {
            *target = Some(kind);
            ui.close();
        }
    }
    ui.separator();
    ui.label(
        RichText::new("Lights & Atmosphere")
            .size(10.0)
            .color(ACCENT),
    );
    for kind in ActorKind::LIGHTS {
        if actor_menu_item(ui, icons, kind) {
            *target = Some(kind);
            ui.close();
        }
    }
    ui.separator();
    ui.label(
        RichText::new("Unreal Engine objects")
            .size(10.0)
            .color(ACCENT),
    );
    for kind in ActorKind::GAMEPLAY {
        if actor_menu_item(ui, icons, kind) {
            *target = Some(kind);
            ui.close();
        }
    }
}

fn actor_menu_item(ui: &mut egui::Ui, icons: &IconSet, kind: ActorKind) -> bool {
    ui.horizontal(|ui| {
        icons.show(ui, kind.icon(), 13.0, TEXT);
        let response = ui.add(
            egui::Button::new(RichText::new(kind.label()).size(BODY).color(TEXT)).frame(false),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(kind.ue_class()).size(9.0).color(TEXT_FAINT));
        });
        response.clicked()
    })
    .inner
}

fn toolbar_separator(ui: &mut egui::Ui) {
    ui.add_space(3.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
    ui.painter()
        .vline(rect.center().x, rect.y_range(), Stroke::new(1.0, BORDER));
    ui.add_space(3.0);
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.label(
            RichText::new(title.to_uppercase())
                .size(9.0)
                .color(TEXT_FAINT)
                .strong(),
        );
    });
    theme::divider(ui);
}

fn property_row(ui: &mut egui::Ui, label: &str, content: impl FnOnce(&mut egui::Ui)) {
    let name_width = (ui.available_width() * 0.22).clamp(46.0, 82.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.add_sized(
            [name_width, CONTROL_HEIGHT],
            egui::Label::new(RichText::new(label).size(SMALL).color(TEXT_DIM)),
        );
        content(ui);
    });
}

fn vec3_editor(ui: &mut egui::Ui, value: &mut Vec3, speed: f32) {
    for (label, component) in [
        ("X", &mut value.x),
        ("Y", &mut value.y),
        ("Z", &mut value.z),
    ] {
        ui.label(RichText::new(label).size(8.5).color(TEXT_FAINT));
        ui.add_sized(
            [34.0, CONTROL_HEIGHT],
            egui::DragValue::new(component).speed(speed).max_decimals(2),
        );
    }
}

fn vec3_eq(a: Vec3, b: Vec3) -> bool {
    (a.x - b.x).abs() < 1e-5 && (a.y - b.y).abs() < 1e-5 && (a.z - b.z).abs() < 1e-5
}

fn tool_glyph(ui: &mut egui::Ui, tool: Tool, selected: bool, tip: &str) -> egui::Response {
    let size = 24.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let fill = if selected {
        SELECTED
    } else if response.hovered() {
        BG_HOVER
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 2, fill);
    if selected {
        ui.painter().rect_stroke(
            rect,
            2,
            Stroke::new(1.0, Color32::WHITE),
            egui::StrokeKind::Inside,
        );
    }
    let color = if selected { Color32::WHITE } else { TEXT };
    let stroke = Stroke::new(1.5, color);
    let center = rect.center();
    let painter = ui.painter();
    match tool {
        Tool::Select => {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    center + Vec2::new(-4.0, -7.0),
                    center + Vec2::new(5.0, -1.0),
                    center + Vec2::new(0.5, 1.0),
                    center + Vec2::new(2.5, 7.0),
                    center + Vec2::new(-1.0, 8.0),
                    center + Vec2::new(-3.0, 2.0),
                    center + Vec2::new(-8.0, 3.0),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Tool::Move => {
            for direction in [Vec2::X, Vec2::new(-1.0, 0.0), Vec2::Y, Vec2::new(0.0, -1.0)] {
                painter.line_segment([center, center + direction * 7.0], stroke);
                let tip_a = center + direction * 7.0;
                let side = Vec2::new(-direction.y, direction.x) * 2.5;
                painter.add(egui::Shape::convex_polygon(
                    vec![tip_a + direction * 2.5, tip_a + side, tip_a - side],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        Tool::Rotate => {
            let points: Vec<egui::Pos2> = (0..=24)
                .map(|index| {
                    let angle = std::f32::consts::TAU * index as f32 / 30.0 - 1.2;
                    center + Vec2::angled(angle) * 7.0
                })
                .collect();
            painter.add(egui::Shape::line(points, stroke));
            let anchor = center + Vec2::angled(-1.2) * 7.0;
            painter.add(egui::Shape::convex_polygon(
                vec![
                    anchor + Vec2::new(3.0, 0.0),
                    anchor + Vec2::new(-2.0, -3.0),
                    anchor + Vec2::new(-2.0, 3.0),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Tool::Scale => {
            painter.rect_stroke(
                Rect::from_center_size(center + Vec2::new(-2.0, 2.0), Vec2::splat(10.0)),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_min_size(center + Vec2::new(2.0, -7.0), Vec2::splat(5.0)),
                1.0,
                color,
            );
        }
    }
    response.on_hover_text(tip)
}

fn play_button(ui: &mut egui::Ui, running: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(28.0, 22.0), Sense::click());
    let fill = if running {
        Color32::from_rgb(0x2C, 0x5A, 0x34)
    } else if response.hovered() {
        Color32::from_rgb(0x33, 0x5A, 0x38)
    } else {
        BG_HEADER
    };
    ui.painter().rect_filled(rect, 2, fill);
    ui.painter().rect_stroke(
        rect,
        2,
        Stroke::new(1.0, if running { OK } else { BORDER }),
        egui::StrokeKind::Inside,
    );
    let center = rect.center();
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            center + Vec2::new(-3.5, -6.0),
            center + Vec2::new(6.0, 0.0),
            center + Vec2::new(-3.5, 6.0),
        ],
        Color32::from_rgb(0x7A, 0xE0, 0x8A),
        Stroke::NONE,
    ));
    response.on_hover_text("Play (F5)")
}

fn pause_button(active: bool) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new("❙❙")
            .size(11.0)
            .color(if active { ACCENT } else { TEXT_DIM }),
    )
    .fill(BG_HEADER)
    .stroke(Stroke::new(1.0, BORDER))
    .corner_radius(2)
    .min_size(Vec2::new(24.0, 22.0))
}

fn stop_button() -> egui::Button<'static> {
    egui::Button::new(RichText::new("■").size(10.0).color(TEXT_DIM))
        .fill(BG_HEADER)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(2)
        .min_size(Vec2::new(24.0, 22.0))
}

fn timeline(
    ui: &mut egui::Ui,
    clip: &crate::scene::AnimationClip,
    time: f32,
    selected: Option<u64>,
) -> Option<f32> {
    let width = (ui.available_width() - 12.0).max(80.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click_and_drag());
    let painter = ui.painter();
    painter.rect_filled(rect, 2, BG_VIEWPORT);
    painter.rect_stroke(rect, 2, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);

    let duration = clip.duration.max(0.01);
    let inset = 6.0;
    let track_rect = Rect::from_min_max(
        egui::pos2(rect.left() + inset, rect.top() + 4.0),
        egui::pos2(rect.right() - inset, rect.bottom() - 4.0),
    );
    let x_for =
        |value: f32| track_rect.left() + (value / duration).clamp(0.0, 1.0) * track_rect.width();

    let step = if duration <= 6.0 {
        1.0
    } else {
        (duration / 6.0).ceil()
    };
    let mut tick = 0.0;
    while tick <= duration + 0.001 {
        let x = x_for(tick);
        painter.vline(x, track_rect.y_range(), Stroke::new(1.0, BORDER_SOFT));
        painter.text(
            egui::pos2(x + 2.0, track_rect.bottom() - 1.0),
            egui::Align2::LEFT_BOTTOM,
            format!("{tick:.0}s"),
            egui::FontId::proportional(8.0),
            TEXT_FAINT,
        );
        tick += step;
    }

    if let Some(id) = selected {
        for track in clip.tracks.iter().filter(|track| track.actor_id == id) {
            for key in &track.keys {
                let x = x_for(key.time);
                let center = egui::pos2(x, track_rect.center().y);
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        center + Vec2::new(0.0, -4.0),
                        center + Vec2::new(4.0, 0.0),
                        center + Vec2::new(0.0, 4.0),
                        center + Vec2::new(-4.0, 0.0),
                    ],
                    ACCENT,
                    Stroke::NONE,
                ));
            }
        }
    }

    let playhead = x_for(time);
    painter.vline(
        playhead,
        track_rect.y_range(),
        Stroke::new(1.0, Color32::WHITE),
    );
    painter.circle_filled(egui::pos2(playhead, track_rect.top()), 3.0, Color32::WHITE);

    if response.clicked() || response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let value = ((pointer.x - track_rect.left()) / track_rect.width()).clamp(0.0, 1.0);
            return Some(value * duration);
        }
    }
    None
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    text.chars().take(max).collect::<String>() + "…"
}
