use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::assets::{ImageAsset, MeshAsset, supported_image_extension, supported_mesh_extension};
use crate::cpp::Diagnostic;
use crate::gvas::{self, Value};
use crate::rrpf;
use crate::scene::{ActorKind, Scene, Vec3};

pub const VERSION: &str = "0.0.0.1";
pub const TEMPLATES: [&str; 3] = ["Blank", "Third Person", "Archviz"];

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn projects_root() -> PathBuf {
    home_dir().join("Documents").join("rustreal")
}

pub fn app_data_dir() -> PathBuf {
    home_dir().join(".config").join("gigatool").join("rustreal")
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ProjectFormat {
    #[default]
    Unreal,
    Rrpf,
}

impl ProjectFormat {
    pub const ALL: [ProjectFormat; 2] = [ProjectFormat::Unreal, ProjectFormat::Rrpf];

    pub fn label(self) -> &'static str {
        match self {
            ProjectFormat::Unreal => "Unreal Engine",
            ProjectFormat::Rrpf => "rustreal (.rrpf)",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            ProjectFormat::Unreal => "Unreal",
            ProjectFormat::Rrpf => "RRPF",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct RecentEntry {
    pub path: String,
    pub name: String,
    pub template: String,
    pub last_opened: u64,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct RecentStore {
    pub projects: Vec<RecentEntry>,
}

impl RecentStore {
    pub fn load() -> Self {
        let path = app_data_dir().join("recent.json");
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let dir = app_data_dir();
        std::fs::create_dir_all(&dir)?;
        let text = serde_json::to_string_pretty(self).unwrap_or_default();
        std::fs::write(dir.join("recent.json"), text)
    }

    pub fn touch(&mut self, project: &Project) {
        let path = project.path.to_string_lossy().to_string();
        self.projects.retain(|entry| entry.path != path);
        self.projects.insert(
            0,
            RecentEntry {
                path,
                name: project.name.clone(),
                template: project.template.clone(),
                last_opened: now_secs(),
                format: project.format.short().to_string(),
                version: project.engine.clone(),
            },
        );
        self.projects.truncate(30);
        let _ = self.save();
    }
}

#[derive(Clone, Debug)]
pub struct AssetEntry {
    pub name: String,
    pub relative: String,
    pub package: String,
    pub exports: usize,
    pub engine: String,
    pub error: Option<String>,
    /// Class of the first export: `World`, `StaticMesh`, `Texture2D`, `Blueprint`…
    pub class: String,
    /// Distinct classes found in the export table.
    pub classes: Vec<String>,
    /// Actor classes in a `.umap`, in export order.
    pub actor_classes: Vec<String>,
}

impl AssetEntry {
    pub fn is_map(&self) -> bool {
        self.relative.to_ascii_lowercase().ends_with(".umap")
            || self.class == "World"
    }

    pub fn class_summary(&self) -> String {
        if self.is_map() {
            let mut summary: Vec<String> = Vec::new();
            for class in &self.actor_classes {
                if !summary.contains(class) {
                    summary.push(class.clone());
                }
            }
            if summary.is_empty() {
                self.class.clone()
            } else {
                summary.join(", ")
            }
        } else {
            self.class.clone()
        }
    }
}

#[derive(Clone, Debug)]
pub struct ScriptFile {
    pub name: String,
    pub path: PathBuf,
    pub code: String,
    pub dirty: bool,
    pub diagnostics: Vec<Diagnostic>,
}

impl ScriptFile {
    pub fn load(path: PathBuf) -> Option<Self> {
        let code = std::fs::read_to_string(&path).ok()?;
        Some(Self {
            name: path.file_name()?.to_string_lossy().to_string(),
            path,
            code,
            dirty: false,
            diagnostics: Vec::new(),
        })
    }

    pub fn embedded(name: impl Into<String>, code: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            path: PathBuf::new(),
            code: code.into(),
            dirty: false,
            diagnostics: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Project {
    pub name: String,
    /// Unreal: project root folder. RRPF: the `.rrpf` file itself.
    pub path: PathBuf,
    pub format: ProjectFormat,
    pub template: String,
    pub engine: String,
    pub scene: Scene,
    pub scripts: Vec<ScriptFile>,
    pub assets: Vec<AssetEntry>,
    pub images: Vec<ImageAsset>,
    pub meshes: Vec<MeshAsset>,
    /// Original `.uproject` JSON for imported Unreal projects, preserved on save.
    pub uproject_meta: Option<serde_json::Value>,
    /// Message describing what the UASSET import produced, if anything.
    pub map_import_note: Option<String>,
    pub dirty: bool,
}

impl Project {
    pub fn root_dir(&self) -> PathBuf {
        match self.format {
            ProjectFormat::Unreal => self.path.clone(),
            ProjectFormat::Rrpf => self
                .path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(".")),
        }
    }

    pub fn uproject_path(&self) -> PathBuf {
        self.path.join(format!("{}.uproject", self.name))
    }

    pub fn save_game_path(&self) -> PathBuf {
        self.path
            .join("Saved")
            .join("SaveGames")
            .join(format!("{}.sav", self.name))
    }

    pub fn scripts_dir(&self) -> PathBuf {
        self.path.join("Content").join("Scripts")
    }

    pub fn images_dir(&self) -> PathBuf {
        self.path.join("Content").join("Images")
    }

    pub fn meshes_dir(&self) -> PathBuf {
        self.path.join("Content").join("Meshes")
    }

    pub fn create(
        name: &str,
        root: &Path,
        template: &str,
        format: ProjectFormat,
    ) -> Result<Self, String> {
        let name = sanitize_name(name);
        if name.is_empty() {
            return Err("Project name is required".to_string());
        }
        let path = match format {
            ProjectFormat::Unreal => root.join(&name),
            ProjectFormat::Rrpf => root.join(format!("{name}.rrpf")),
        };
        if path.exists() {
            return Err(format!("{} already exists", path.display()));
        }
        std::fs::create_dir_all(root).map_err(|err| err.to_string())?;

        let engine = match format {
            ProjectFormat::Unreal => "5.3".to_string(),
            ProjectFormat::Rrpf => format!("rustreal {VERSION}"),
        };
        let mut project = Self {
            name: name.clone(),
            path: path.clone(),
            format,
            template: template.to_string(),
            engine,
            scene: Scene::starter(template),
            scripts: Vec::new(),
            assets: Vec::new(),
            images: Vec::new(),
            meshes: Vec::new(),
            uproject_meta: None,
            map_import_note: None,
            dirty: false,
        };

        let script_name = default_script_name(template);
        let code = script_template(script_name.trim_end_matches(".cpp"));
        if format == ProjectFormat::Unreal {
            for dir in [
                "Content/Scripts",
                "Content/Maps",
                "Content/Materials",
                "Content/Images",
                "Content/Meshes",
                "Config",
                "Saved/SaveGames",
                "Saved/Logs",
                "Binaries",
            ] {
                std::fs::create_dir_all(path.join(dir)).map_err(|err| err.to_string())?;
            }
            let script_path = project.scripts_dir().join(&script_name);
            std::fs::write(&script_path, &code).map_err(|err| err.to_string())?;
            project.scripts.push(ScriptFile {
                name: script_name,
                path: script_path,
                code,
                dirty: false,
                diagnostics: Vec::new(),
            });
            project.write_uproject()?;
        } else {
            project
                .scripts
                .push(ScriptFile::embedded(script_name, code));
        }
        project.save()?;
        Ok(project)
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        if path.extension().and_then(|ext| ext.to_str()) == Some("rrpf") {
            return Self::open_rrpf(path);
        }
        if path.is_dir() {
            if let Some(rrpf) = find_rrpf(path) {
                return Self::open_rrpf(&rrpf);
            }
        }
        let uproject = find_uproject(path)
            .ok_or_else(|| format!("No .uproject or .rrpf found in {}", path.display()))?;
        Self::open_unreal(&uproject)
    }

    fn open_rrpf(path: &Path) -> Result<Self, String> {
        let data = rrpf::read_file(path)?;
        let fallback = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled".to_string());
        let name = if data.name.trim().is_empty() {
            fallback
        } else {
            data.name
        };
        let scripts = data
            .scripts
            .into_iter()
            .map(|script| ScriptFile::embedded(script.name, script.code))
            .collect();
        Ok(Self {
            name,
            path: path.to_path_buf(),
            format: ProjectFormat::Rrpf,
            template: data.template,
            engine: data.engine,
            scene: data.scene,
            scripts,
            assets: Vec::new(),
            images: data.images,
            meshes: data.meshes,
            uproject_meta: None,
            map_import_note: None,
            dirty: false,
        })
    }

    fn open_unreal(uproject: &Path) -> Result<Self, String> {
        let root = uproject
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let name = uproject
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled".to_string());
        let text = std::fs::read_to_string(uproject).map_err(|err| err.to_string())?;
        let meta: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let template = meta
            .get("Description")
            .and_then(|value| value.as_str())
            .filter(|value| !value.is_empty())
            .unwrap_or("Blank")
            .to_string();
        let engine = meta
            .get("EngineAssociation")
            .and_then(|value| value.as_str())
            .unwrap_or("5.3")
            .to_string();

        let mut project = Self {
            name,
            path: root,
            format: ProjectFormat::Unreal,
            template,
            engine,
            scene: Scene::default(),
            scripts: Vec::new(),
            assets: Vec::new(),
            images: Vec::new(),
            meshes: Vec::new(),
            uproject_meta: Some(meta.clone()),
            map_import_note: None,
            dirty: false,
        };
        project.load_scene();
        project.reload_scripts();
        project.reload_assets();
        project.load_images();
        project.load_meshes();
        if project.scene.actors.is_empty() {
            if let Some(result) = project.import_map_actors() {
                let mut note = format!(
                    "Imported {} actors from the level (UASSET)",
                    result.added
                );
                if !result.skipped.is_empty() {
                    let skipped: Vec<String> = result
                        .skipped
                        .iter()
                        .take(4)
                        .map(|(class, count)| format!("{class}×{count}"))
                        .collect();
                    note.push_str(&format!("; not placeable: {}", skipped.join(", ")));
                }
                project.map_import_note = Some(note);
                project.dirty = false;
            }
        }
        Ok(project)
    }

    pub fn load_scene(&mut self) {
        let path = self.save_game_path();
        match gvas::read_strings(&path) {
            Ok(props) => {
                if let Some((_, json)) = props.iter().find(|(key, _)| key == "ProjectState") {
                    if let Ok(scene) = serde_json::from_str::<Scene>(json) {
                        self.scene = scene;
                        return;
                    }
                }
                self.scene = Scene::default();
            }
            Err(_) => {
                self.scene = Scene::default();
            }
        }
    }

    pub fn write_uproject(&self) -> Result<(), String> {
        let mut meta = self
            .uproject_meta
            .clone()
            .unwrap_or_else(|| serde_json::json!({}));
        if !meta.is_object() {
            meta = serde_json::json!({});
        }
        let object = meta.as_object_mut().expect("object ensured above");
        object.insert("FileVersion".to_string(), serde_json::json!(3));
        object.insert(
            "EngineAssociation".to_string(),
            serde_json::json!(self.engine),
        );
        object.insert("Description".to_string(), serde_json::json!(self.template));
        object
            .entry("Category".to_string())
            .or_insert_with(|| serde_json::json!(""));
        let text = serde_json::to_string_pretty(&meta).map_err(|err| err.to_string())?;
        std::fs::write(self.uproject_path(), text).map_err(|err| err.to_string())
    }

    pub fn save(&mut self) -> Result<(), String> {
        match self.format {
            ProjectFormat::Rrpf => self.save_rrpf_to(&self.path.clone())?,
            ProjectFormat::Unreal => self.save_unreal()?,
        }
        self.dirty = false;
        Ok(())
    }

    fn save_rrpf_to(&mut self, path: &Path) -> Result<(), String> {
        let data = rrpf::ProjectData {
            name: self.name.clone(),
            template: self.template.clone(),
            engine: self.engine.clone(),
            scene: self.scene.clone(),
            scripts: self
                .scripts
                .iter()
                .map(|script| rrpf::ScriptAsset {
                    name: script.name.clone(),
                    code: script.code.clone(),
                })
                .collect(),
            images: self.images.clone(),
            meshes: self.meshes.clone(),
        };
        rrpf::write_file(path, &data)
    }

    fn save_unreal(&mut self) -> Result<(), String> {
        self.write_uproject()?;
        let images_dir = self.images_dir();
        std::fs::create_dir_all(&images_dir).map_err(|err| err.to_string())?;
        for image in &self.images {
            let target = images_dir.join(&image.name);
            std::fs::write(target, &image.bytes).map_err(|err| err.to_string())?;
        }
        let meshes_dir = self.meshes_dir();
        std::fs::create_dir_all(&meshes_dir).map_err(|err| err.to_string())?;
        for mesh in &self.meshes {
            let target = meshes_dir.join(format!("{}.{}", mesh.name, mesh.format));
            std::fs::write(target, &mesh.bytes).map_err(|err| err.to_string())?;
        }
        if let Ok(entries) = std::fs::read_dir(&images_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let extension = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if !matches!(
                    extension.as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tga" | "tif" | "tiff"
                ) {
                    continue;
                }
                let Some(name) = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                else {
                    continue;
                };
                if !self.images.iter().any(|image| image.name == name) {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        if let Ok(entries) = std::fs::read_dir(&meshes_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() || !supported_mesh_extension(&path) {
                    continue;
                }
                let Some(name) = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                else {
                    continue;
                };
                let known = self.meshes.iter().any(|mesh| {
                    name == format!("{}.{}", mesh.name, mesh.format) || name == mesh.source_name
                });
                if !known {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        let json = serde_json::to_string(&self.scene).map_err(|err| err.to_string())?;
        gvas::write_file(
            &self.save_game_path(),
            "RustrealProject",
            &[
                ("ProjectState", Value::Str(&json)),
                ("FormatVersion", Value::Int(2)),
                ("ActorCount", Value::Int(self.scene.actors.len() as i32)),
                (
                    "AnimationCount",
                    Value::Int(self.scene.animations.len() as i32),
                ),
            ],
        )
        .map_err(|err| err.to_string())?;
        let scripts_dir = self.scripts_dir();
        std::fs::create_dir_all(&scripts_dir).map_err(|err| err.to_string())?;
        for script in &mut self.scripts {
            if script.dirty || !script.path.exists() {
                if script.path.as_os_str().is_empty() {
                    script.path = scripts_dir.join(&script.name);
                }
                std::fs::write(&script.path, &script.code).map_err(|err| err.to_string())?;
                script.dirty = false;
            }
        }
        Ok(())
    }

    /// Writes this project as a UE-compatible folder under `destination`.
    pub fn export_unreal(&self, destination: &Path) -> Result<PathBuf, String> {
        let target = destination.join(&self.name);
        if target.exists() {
            return Err(format!("{} already exists", target.display()));
        }
        for dir in [
            "Content/Scripts",
            "Content/Maps",
            "Content/Materials",
            "Content/Images",
            "Content/Meshes",
            "Config",
            "Saved/SaveGames",
            "Saved/Logs",
            "Binaries",
        ] {
            std::fs::create_dir_all(target.join(dir)).map_err(|err| err.to_string())?;
        }

        let meta = serde_json::json!({
            "FileVersion": 3,
            "EngineAssociation": "5.3",
            "Category": "",
            "Description": self.template
        });
        let text = serde_json::to_string_pretty(&meta).map_err(|err| err.to_string())?;
        std::fs::write(target.join(format!("{}.uproject", self.name)), text)
            .map_err(|err| err.to_string())?;
        std::fs::write(
            target.join("Config").join("DefaultEngine.ini"),
            crate::t3d::default_engine_ini(&self.name),
        )
        .map_err(|err| err.to_string())?;
        std::fs::write(
            target.join("Config").join("DefaultGame.ini"),
            crate::t3d::default_game_ini(&self.name, &self.template),
        )
        .map_err(|err| err.to_string())?;

        let level = crate::t3d::scene_to_t3d(&self.scene);
        std::fs::write(
            target
                .join("Content")
                .join("Maps")
                .join(format!("{}.t3d", self.name)),
            &level,
        )
        .map_err(|err| err.to_string())?;
        std::fs::write(
            target.join("README.md"),
            export_readme(&self.name, self.scene.actors.len()),
        )
        .map_err(|err| err.to_string())?;

        for script in &self.scripts {
            let name = if script.name.ends_with(".cpp") {
                script.name.clone()
            } else {
                format!("{}.cpp", script.name)
            };
            std::fs::write(
                target.join("Content").join("Scripts").join(name),
                &script.code,
            )
            .map_err(|err| err.to_string())?;
        }
        for image in &self.images {
            std::fs::write(
                target.join("Content").join("Images").join(&image.name),
                &image.bytes,
            )
            .map_err(|err| err.to_string())?;
        }
        for mesh in &self.meshes {
            std::fs::write(
                target
                    .join("Content")
                    .join("Meshes")
                    .join(format!("{}.{}", mesh.name, mesh.format)),
                &mesh.bytes,
            )
            .map_err(|err| err.to_string())?;
        }

        let json = serde_json::to_string(&self.scene).map_err(|err| err.to_string())?;
        gvas::write_file(
            &target
                .join("Saved")
                .join("SaveGames")
                .join(format!("{}.sav", self.name)),
            "RustrealProject",
            &[
                ("ProjectState", Value::Str(&json)),
                ("FormatVersion", Value::Int(2)),
                ("ActorCount", Value::Int(self.scene.actors.len() as i32)),
                (
                    "AnimationCount",
                    Value::Int(self.scene.animations.len() as i32),
                ),
            ],
        )
        .map_err(|err| err.to_string())?;
        Ok(target)
    }

    /// Saves a copy of this project in the binary RRPF format.
    pub fn export_rrpf(&self, file: &Path) -> Result<(), String> {
        let data = rrpf::ProjectData {
            name: self.name.clone(),
            template: self.template.clone(),
            engine: format!("rustreal {VERSION}"),
            scene: self.scene.clone(),
            scripts: self
                .scripts
                .iter()
                .map(|script| rrpf::ScriptAsset {
                    name: script.name.clone(),
                    code: script.code.clone(),
                })
                .collect(),
            images: self.images.clone(),
            meshes: self.meshes.clone(),
        };
        rrpf::write_file(file, &data)
    }

    pub fn reload_scripts(&mut self) {
        if self.format == ProjectFormat::Rrpf {
            return;
        }
        let dir = self.scripts_dir();
        let mut scripts = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) == Some("cpp") {
                    if let Some(script) = ScriptFile::load(path) {
                        scripts.push(script);
                    }
                }
            }
        }
        scripts.sort_by(|a, b| a.name.cmp(&b.name));
        self.scripts = scripts;
    }

    pub fn create_script(&mut self, stem: &str) -> Result<(), String> {
        let stem = sanitize_name(stem);
        if stem.is_empty() {
            return Err("Script name is required".to_string());
        }
        let name = format!("{stem}.cpp");
        if self.scripts.iter().any(|script| script.name == name) {
            return Err(format!("{name} already exists"));
        }
        let code = script_template(&stem);
        if self.format == ProjectFormat::Unreal {
            let path = self.scripts_dir().join(&name);
            std::fs::create_dir_all(self.scripts_dir()).map_err(|err| err.to_string())?;
            std::fs::write(&path, &code).map_err(|err| err.to_string())?;
            self.scripts.push(ScriptFile {
                name,
                path,
                code,
                dirty: false,
                diagnostics: Vec::new(),
            });
            self.scripts.sort_by(|a, b| a.name.cmp(&b.name));
        } else {
            self.scripts.push(ScriptFile::embedded(name, code));
        }
        Ok(())
    }

    pub fn add_image(&mut self, path: &Path) -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
        if bytes.len() > 64 * 1024 * 1024 {
            return Err("Image is larger than 64 MiB".to_string());
        }
        let Some(stem) = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
        else {
            return Err("Image has no file name".to_string());
        };
        let extension = path
            .extension()
            .map(|ext| ext.to_string_lossy().to_string())
            .unwrap_or_else(|| "png".to_string());
        let mut name = format!("{stem}.{extension}");
        let mut counter = 1;
        while self.images.iter().any(|image| image.name == name) {
            name = format!("{stem}_{counter}.{extension}");
            counter += 1;
        }
        self.images.push(ImageAsset {
            name: name.clone(),
            mime: rrpf::mime_for_extension(path).to_string(),
            bytes,
        });
        self.dirty = true;
        Ok(name)
    }

    pub fn remove_image(&mut self, name: &str) {
        self.images.retain(|image| image.name != name);
        self.dirty = true;
    }

    pub fn load_images(&mut self) {
        if self.format != ProjectFormat::Unreal {
            return;
        }
        let dir = self.images_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        let mut images = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || !supported_image_extension(&path) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Some(name) = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
            else {
                continue;
            };
            images.push(ImageAsset {
                name,
                mime: rrpf::mime_for_extension(&path).to_string(),
                bytes,
            });
        }
        images.sort_by(|a, b| a.name.cmp(&b.name));
        self.images = images;
    }

    pub fn add_mesh(&mut self, path: &Path) -> Result<String, String> {
        let (mut mesh, images) = MeshAsset::import_file(path)?;
        let stem = mesh.name.clone();
        let mut name = stem.clone();
        let mut counter = 1;
        while self.meshes.iter().any(|existing| existing.name == name) {
            name = format!("{stem}_{counter}");
            counter += 1;
        }
        mesh.name = name.clone();
        for mut image in images {
            let mut image_name = image.name.clone();
            let mut image_counter = 1;
            while self
                .images
                .iter()
                .any(|existing| existing.name == image_name)
            {
                image_name = format!(
                    "{}_{}.{}",
                    image
                        .name
                        .rsplit_once('.')
                        .map(|(stem, _)| stem)
                        .unwrap_or(&image.name),
                    image_counter,
                    image
                        .name
                        .rsplit_once('.')
                        .map(|(_, ext)| ext)
                        .unwrap_or("png")
                );
                image_counter += 1;
            }
            if image.name != image_name {
                if mesh.texture.as_deref() == Some(image.name.as_str()) {
                    mesh.texture = Some(image_name.clone());
                }
            }
            image.name = image_name;
            self.images.push(image);
        }
        self.meshes.push(mesh);
        self.dirty = true;
        Ok(name)
    }

    pub fn remove_mesh(&mut self, name: &str) {
        self.meshes.retain(|mesh| mesh.name != name);
        self.dirty = true;
    }

    pub fn load_meshes(&mut self) {
        if self.format != ProjectFormat::Unreal {
            return;
        }
        let dir = self.meshes_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        let mut meshes = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || !supported_mesh_extension(&path) {
                continue;
            }
            let Ok((mut mesh, images)) = MeshAsset::import_file(&path) else {
                continue;
            };
            for image in images {
                if !self
                    .images
                    .iter()
                    .any(|existing| existing.name == image.name)
                {
                    self.images.push(image);
                }
            }
            if let Some(texture) = &mesh.texture {
                if !self.images.iter().any(|image| &image.name == texture) {
                    mesh.texture = None;
                }
            }
            meshes.push(mesh);
        }
        meshes.sort_by(|a, b| a.name.cmp(&b.name));
        self.meshes = meshes;
    }

    pub fn reload_assets(&mut self) {
        if self.format == ProjectFormat::Rrpf {
            self.assets.clear();
            return;
        }
        let mut assets = Vec::new();
        collect_assets(
            &self.path.join("Content"),
            &self.path.join("Content"),
            &mut assets,
        );
        assets.sort_by(|a, b| a.name.cmp(&b.name));
        self.assets = assets;
    }
}

fn find_uproject(path: &Path) -> Option<PathBuf> {
    if path.extension().and_then(|ext| ext.to_str()) == Some("uproject") {
        return Some(path.to_path_buf());
    }
    std::fs::read_dir(path)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("uproject"))
}

fn find_rrpf(path: &Path) -> Option<PathBuf> {
    if path.extension().and_then(|ext| ext.to_str()) == Some("rrpf") {
        return Some(path.to_path_buf());
    }
    std::fs::read_dir(path)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("rrpf"))
}

fn collect_assets(root: &Path, dir: &Path, out: &mut Vec<AssetEntry>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_assets(root, &path, out);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if ext != "uasset" && ext != "umap" {
            continue;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let relative = path
            .strip_prefix(root)
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut entry = AssetEntry {
            name,
            relative,
            package: String::new(),
            exports: 0,
            engine: String::new(),
            error: None,
            class: String::new(),
            classes: Vec::new(),
            actor_classes: Vec::new(),
        };
        match parse_asset(&path) {
            Ok(parsed) => entry.fill(parsed),
            Err(err) => entry.error = Some(err),
        }
        out.push(entry);
    }
}

struct ParsedAsset {
    package: String,
    exports: usize,
    engine: String,
    class: String,
    classes: Vec<String>,
    actor_classes: Vec<String>,
}

impl AssetEntry {
    fn fill(&mut self, parsed: ParsedAsset) {
        self.package = parsed.package;
        self.exports = parsed.exports;
        self.engine = parsed.engine;
        self.class = parsed.class;
        self.classes = parsed.classes;
        self.actor_classes = parsed.actor_classes;
    }
}

/// Reads the export table of a `.uasset`/`.umap`: package name, export count,
/// the class of every export and, for maps, the actor classes.
fn parse_asset(path: &Path) -> Result<ParsedAsset, String> {
    use uasset::{ObjectReference, ObjectExport};

    let file = std::fs::File::open(path).map_err(|err| err.to_string())?;
    let header =
        uasset::AssetHeader::new(std::io::BufReader::new(file)).map_err(|err| err.to_string())?;

    let class_of = |export: &ObjectExport| -> String {
        match export.class() {
            ObjectReference::Import { import_index } => header
                .imports
                .get(import_index)
                .and_then(|import| header.resolve_name(&import.class_name).ok())
                .map(|name| name.to_string())
                .unwrap_or_default(),
            ObjectReference::Export { export_index } => header
                .exports
                .get(export_index)
                .and_then(|inner| header.resolve_name(&inner.object_name).ok())
                .map(|name| name.to_string())
                .unwrap_or_default(),
            ObjectReference::None => String::new(),
        }
    };

    let mut classes: Vec<String> = Vec::new();
    let mut actor_classes: Vec<String> = Vec::new();
    for export in &header.exports {
        let class = class_of(export);
        if class.is_empty() {
            continue;
        }
        if !classes.contains(&class) {
            classes.push(class.clone());
        }
        if actor_kind_for_class(&class).is_some() {
            actor_classes.push(class);
        }
    }

    let class = header
        .exports
        .first()
        .map(class_of)
        .filter(|class| !class.is_empty())
        .or_else(|| classes.first().cloned())
        .unwrap_or_else(|| "Package".to_string());

    Ok(ParsedAsset {
        package: header.package_name.clone(),
        exports: header.exports.len(),
        engine: format!(
            "{}.{}.{}",
            header.engine_version.major, header.engine_version.minor, header.engine_version.patch
        ),
        class,
        classes,
        actor_classes,
    })
}

/// Maps an Unreal actor class name to a rustreal actor kind.
pub fn actor_kind_for_class(class: &str) -> Option<ActorKind> {
    use crate::scene::ActorKind;
    let class = class.rsplit('.').next().unwrap_or(class).trim();
    Some(match class {
        "StaticMeshActor" | "StaticMesh" => ActorKind::StaticMesh,
        "PointLight" => ActorKind::Light,
        "SpotLight" => ActorKind::SpotLight,
        "RectLight" => ActorKind::RectLight,
        "DirectionalLight" => ActorKind::DirectionalLight,
        "SkyLight" => ActorKind::SkyLight,
        "SkyAtmosphere" => ActorKind::Sky,
        "ExponentialHeightFog" => ActorKind::ExponentialHeightFog,
        "PostProcessVolume" => ActorKind::PostProcessVolume,
        "CameraActor" | "Camera" => ActorKind::Camera,
        "PlayerStart" => ActorKind::PlayerStart,
        "TriggerBox" => ActorKind::TriggerBox,
        "TriggerSphere" => ActorKind::TriggerSphere,
        "DecalActor" => ActorKind::DecalActor,
        "AmbientSound" | "AudioVolume" => ActorKind::AudioActor,
        "TargetPoint" => ActorKind::TargetPoint,
        "NavMeshBoundsVolume" => ActorKind::NavMeshBounds,
        "SphereReflectionCapture" | "BoxReflectionCapture" | "ReflectionCapture" => {
            ActorKind::ReflectionCapture
        }
        "TextRenderActor" => ActorKind::TextRender,
        _ => return None,
    })
}

#[derive(Clone, Debug, Default)]
pub struct MapImport {
    pub added: usize,
    pub skipped: Vec<(String, usize)>,
    pub actors: Vec<String>,
}

impl Project {
    /// Adds every actor export of a `.umap` to the scene. Export names and
    /// classes are preserved; UE does not store transforms in a form this
    /// binary-only reader can trust, so actors are laid out on a grid.
    pub fn build_scene_from_map(&mut self, relative: &str) -> Result<MapImport, String> {
        use uasset::{ObjectReference, ObjectExport};

        let path = self.root_dir().join("Content").join(relative);
        let file = std::fs::File::open(&path).map_err(|err| err.to_string())?;
        let header = uasset::AssetHeader::new(std::io::BufReader::new(file))
            .map_err(|err| err.to_string())?;
        let class_of = |export: &ObjectExport| -> String {
            match export.class() {
                ObjectReference::Import { import_index } => header
                    .imports
                    .get(import_index)
                    .and_then(|import| header.resolve_name(&import.class_name).ok())
                    .map(|name| name.to_string())
                    .unwrap_or_default(),
                ObjectReference::Export { export_index } => header
                    .exports
                    .get(export_index)
                    .and_then(|inner| header.resolve_name(&inner.object_name).ok())
                    .map(|name| name.to_string())
                    .unwrap_or_default(),
                ObjectReference::None => String::new(),
            }
        };

        let mut result = MapImport::default();
        for export in &header.exports {
            let class = class_of(export);
            let Some(kind) = actor_kind_for_class(&class) else {
                if !class.is_empty() {
                    if let Some(entry) = result
                        .skipped
                        .iter_mut()
                        .find(|(name, _)| *name == class)
                    {
                        entry.1 += 1;
                    } else {
                        result.skipped.push((class, 1));
                    }
                }
                continue;
            };
            let export_name = header
                .resolve_name(&export.object_name)
                .map(|name| name.to_string())
                .unwrap_or_else(|_| kind.label().to_string());
            let id = self.scene.add_actor(kind, Some("Imported".to_string()));
            let column = (result.added % 8) as f32;
            let row = (result.added / 8) as f32;
            let name = Self::unique_actor_name(&self.scene, &export_name);
            if let Some(actor) = self.scene.find_mut(id) {
                actor.position = Vec3::new(
                    (column - 3.5) * 3.0,
                    kind.default_height(),
                    row * 3.0,
                );
                if kind.is_directional_light() {
                    actor.rotation = Vec3::new(-42.0, -35.0, 0.0);
                }
                actor.folder = "Imported".to_string();
                actor.name = name.clone();
            }
            result.actors.push(name);
            result.added += 1;
        }
        if result.added > 0 {
            self.dirty = true;
        }
        Ok(result)
    }

    fn unique_actor_name(scene: &Scene, base: &str) -> String {
        if !scene.actors.iter().any(|actor| actor.name == base) {
            return base.to_string();
        }
        let mut counter = 1;
        loop {
            let candidate = format!("{base}_{counter}");
            if !scene.actors.iter().any(|actor| actor.name == candidate) {
                return candidate;
            }
            counter += 1;
        }
    }

    /// Builds the scene from the first `.umap` in `Content/Maps` or `Content`.
    /// Used when a real Unreal project has no rustreal save game yet.
    pub fn import_map_actors(&mut self) -> Option<MapImport> {
        let mut candidates = Vec::new();
        let maps = self.path.join("Content").join("Maps");
        if let Ok(entries) = std::fs::read_dir(&maps) {
            candidates.extend(entries.flatten().map(|entry| entry.path()));
        }
        if let Ok(entries) = std::fs::read_dir(self.path.join("Content")) {
            candidates.extend(entries.flatten().map(|entry| entry.path()));
        }
        let map = candidates
            .into_iter()
            .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("umap"))?;
        let relative = map
            .strip_prefix(self.path.join("Content"))
            .ok()?
            .to_string_lossy()
            .to_string();
        self.build_scene_from_map(&relative).ok()
    }
}


pub fn sanitize_name(value: &str) -> String {
    value
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn format_stamp(secs: u64) -> String {
    let days = secs / 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    format!("{day:02}.{month:02}.{year}")
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

fn default_script_name(template: &str) -> String {
    match template {
        "Third Person" => "ThirdPersonCharacter.cpp".to_string(),
        _ => "GameMode.cpp".to_string(),
    }
}

fn script_template(stem: &str) -> String {
    format!(
        "#include \"CoreMinimal.h\"\n#include \"GameFramework/Actor.h\"\n#include \"{stem}.generated.h\"\n\n\
         // rustreal script prototype.\n\
         // The Scripts panel checks this file through libclang.\n\
         class A{stem} : public AActor\n{{\n    GENERATED_BODY()\n\npublic:\n    \
         A{stem}();\n\n    virtual void BeginPlay() override;\n    virtual void Tick(float DeltaSeconds) override;\n}};\n\n\
         A{stem}::A{stem}()\n{{\n    PrimaryActorTick.bCanEverTick = true;\n}}\n\n\
         void A{stem}::BeginPlay()\n{{\n    Super::BeginPlay();\n}}\n\n\
         void A{stem}::Tick(float DeltaSeconds)\n{{\n    Super::Tick(DeltaSeconds);\n}}\n"
    )
}

/// Projects in the workspace folder: Unreal folders and `.rrpf` files.
pub fn list_projects(root: &Path) -> Vec<RecentEntry> {
    let mut result = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return result;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let Some(uproject) = find_uproject(&path) else {
                continue;
            };
            let name = uproject
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_else(|| "Untitled".to_string());
            let modified = modified_secs(&uproject);
            let template = std::fs::read_to_string(&uproject)
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .and_then(|meta| {
                    meta.get("Description")
                        .and_then(|value| value.as_str())
                        .map(String::from)
                })
                .unwrap_or_else(|| "Blank".to_string());
            result.push(RecentEntry {
                path: path.to_string_lossy().to_string(),
                name,
                template,
                last_opened: modified,
                format: "Unreal".to_string(),
                version: "UE 5.3".to_string(),
            });
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rrpf") {
            let modified = modified_secs(&path);
            let stem = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_else(|| "Untitled".to_string());
            let (name, template, version) = match rrpf::read_info(&path) {
                Ok(info) => (info.name, info.template, info.engine),
                Err(_) => (stem, "RRPF".to_string(), format!("rustreal {VERSION}")),
            };
            result.push(RecentEntry {
                path: path.to_string_lossy().to_string(),
                name,
                template,
                last_opened: modified,
                format: "RRPF".to_string(),
                version,
            });
        }
    }
    result.sort_by(|a, b| b.last_opened.cmp(&a.last_opened));
    result
}

fn modified_secs(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{ActorKind, AnimProperty, AnimationClip, Vec3};

    #[test]
    fn create_save_reopen_unreal_project() {
        let root = std::env::temp_dir().join(format!("rustreal_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let mut project =
            Project::create("Test Project", &root, "Third Person", ProjectFormat::Unreal).unwrap();
        assert!(project.uproject_path().exists(), "missing .uproject");
        assert!(project.save_game_path().exists(), "missing GVAS save");
        assert_eq!(project.scene.actors.len(), 4);
        assert_eq!(project.scripts.len(), 1);

        project.scene.add_actor(ActorKind::Sphere, None);
        project.save().unwrap();

        let reopened = Project::open(&project.path).unwrap();
        assert_eq!(reopened.name, "Test Project");
        assert_eq!(reopened.template, "Third Person");
        assert_eq!(reopened.format, ProjectFormat::Unreal);
        assert_eq!(reopened.scene.actors.len(), 5);
        assert!(
            reopened
                .scripts
                .iter()
                .any(|s| s.name == "ThirdPersonCharacter.cpp")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn create_save_reopen_rrpf_project() {
        let root = std::env::temp_dir().join(format!("rustreal_rrpf_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let mut project =
            Project::create("Binary Demo", &root, "Blank", ProjectFormat::Rrpf).unwrap();
        assert_eq!(project.path.extension().unwrap(), "rrpf");
        assert!(project.path.exists());

        project.scene.add_actor(ActorKind::StaticMesh, None);
        project.create_script("MyActor").unwrap();
        let image = root.join("cover.png");
        std::fs::write(&image, [0x89, b'P', b'N', b'G']).unwrap();
        project.add_image(&image).unwrap();
        let obj = root.join("tri.obj");
        std::fs::write(&obj, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        let mesh_name = project.add_mesh(&obj).unwrap();
        let mesh_actor = project.scene.add_actor(ActorKind::StaticMesh, None);
        if let Some(actor) = project.scene.find_mut(mesh_actor) {
            actor.mesh = mesh_name;
        }
        let mut clip = AnimationClip::new("Move");
        let id = project.scene.actors[0].id;
        clip.set_key(id, AnimProperty::Position, 0.0, Vec3::zero());
        clip.set_key(id, AnimProperty::Position, 1.0, Vec3::new(2.0, 0.0, 0.0));
        project.scene.animations.push(clip);
        project.save().unwrap();

        let reopened = Project::open(&project.path).unwrap();
        assert_eq!(reopened.format, ProjectFormat::Rrpf);
        assert_eq!(reopened.name, "Binary Demo");
        assert!(
            reopened
                .scene
                .actors
                .iter()
                .any(|a| a.kind == ActorKind::StaticMesh)
        );
        assert!(reopened.scripts.iter().any(|s| s.name == "MyActor.cpp"));
        assert_eq!(reopened.images.len(), 1);
        assert_eq!(reopened.meshes.len(), 1);
        assert_eq!(reopened.meshes[0].triangle_count(), 1);
        assert!(
            reopened
                .scene
                .actors
                .iter()
                .any(|actor| !actor.mesh.is_empty())
        );
        assert_eq!(reopened.scene.animations[0].tracks[0].keys.len(), 2);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn exports_rrpf_to_unreal_folder() {
        let root = std::env::temp_dir().join(format!("rustreal_export_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let project = Project::create("Export Me", &root, "Blank", ProjectFormat::Rrpf).unwrap();
        let target = project.export_unreal(&root.join("out")).unwrap();
        assert!(target.join("Export Me.uproject").exists());
        assert!(
            target
                .join("Content")
                .join("Scripts")
                .join("GameMode.cpp")
                .exists()
        );

        assert!(target.join("Config").join("DefaultEngine.ini").exists());
        assert!(target.join("Config").join("DefaultGame.ini").exists());
        assert!(target.join("README.md").exists());
        let level = std::fs::read_to_string(
            target.join("Content").join("Maps").join("Export Me.t3d"),
        )
        .unwrap();
        assert!(level.starts_with("Begin Map"));
        assert!(level.contains("Begin Actor"));
        let ini = std::fs::read_to_string(target.join("Config").join("DefaultEngine.ini")).unwrap();
        assert!(ini.contains("EditorStartupMap=/Game/Maps/Export Me.Export Me"));

        let reopened = Project::open(&target).unwrap();
        assert_eq!(reopened.format, ProjectFormat::Unreal);
        assert_eq!(reopened.name, "Export Me");
        assert!(reopened.map_import_note.is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn preserves_imported_uproject_metadata() {
        let root = std::env::temp_dir().join(format!("rustreal_meta_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let project = Project::create("Meta", &root, "Blank", ProjectFormat::Unreal).unwrap();
        let path = project.uproject_path();
        let mut meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        meta["Plugins"] =
            serde_json::json!([{ "Name": "ModelingToolsEditorMode", "Enabled": true }]);
        std::fs::write(&path, serde_json::to_string_pretty(&meta).unwrap()).unwrap();

        let mut reopened = Project::open(&path).unwrap();
        reopened.save().unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(saved.get("Plugins").is_some());
        assert!(saved.get("Modules").is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_duplicate_project() {
        let root = std::env::temp_dir().join(format!("rustreal_dup_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Project::create("Same", &root, "Blank", ProjectFormat::Unreal).unwrap();
        let second = Project::create("Same", &root, "Blank", ProjectFormat::Unreal);
        assert!(second.is_err(), "duplicate creation must fail");
        let _ = std::fs::remove_dir_all(&root);
    }
}

fn export_readme(name: &str, actors: usize) -> String {
    format!(
        "# {name}\n\nExported from rustreal.\n\n## Opening in Unreal Engine\n\n1. Open `{name}.uproject` with Unreal Engine 5.3 or newer.\n2. Create an empty level (`File > New Level > Empty Level`) and save it as\n   `Content/Maps/{name}`.\n3. Rebuild the level from the exported text:\n   - `File > Import Into Level…` and pick `Content/Maps/{name}.t3d`, or\n   - open `Content/Maps/{name}.t3d` in a text editor and paste the actors\n     into the level viewport (`Ctrl+V`).\n\nThe level file contains {actors} actors with their transforms, lights and\nbasic shape meshes. Materials created in rustreal are not converted to Unreal\nmaterials; apply them in the editor.\n\n`Saved/SaveGames/{name}.sav` keeps the full rustreal project state and is what\nrustreal itself reloads when this folder is opened again.\n",
        name = name,
        actors = actors
    )
}

