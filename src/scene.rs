use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl std::ops::Add for Vec3 {
    type Output = Vec3;
    fn add(self, other: Vec3) -> Vec3 {
        Vec3::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, other: Vec3) -> Vec3 {
        Vec3::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl std::ops::Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, scalar: f32) -> Vec3 {
        Vec3::new(self.x * scalar, self.y * scalar, self.z * scalar)
    }
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    pub const fn zero() -> Self {
        Self::new(0.0, 0.0, 0.0)
    }
    pub const fn one() -> Self {
        Self::new(1.0, 1.0, 1.0)
    }
    pub fn lerp(self, other: Vec3, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
            self.z + (other.z - self.z) * t,
        )
    }
    pub fn to_glam(self) -> rapier3d::glamx::Vec3 {
        rapier3d::glamx::Vec3::new(self.x, self.y, self.z)
    }
    pub fn from_glam(v: rapier3d::glamx::Vec3) -> Self {
        Self::new(v.x, v.y, v.z)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SkySettings {
    pub enabled: bool,
    pub top_color: [u8; 3],
    pub horizon_color: [u8; 3],
    pub ground_color: [u8; 3],
    pub sun_color: [u8; 3],
    pub sun_direction: Vec3,
    pub sun_intensity: f32,
}

impl Default for SkySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            top_color: [0x3B, 0x74, 0xC9],
            horizon_color: [0xC9, 0xDD, 0xF2],
            ground_color: [0x5B, 0x5F, 0x63],
            sun_color: [0xFF, 0xF2, 0xC4],
            sun_direction: Vec3::new(-0.35, 0.78, 0.52),
            sun_intensity: 1.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiWidgetKind {
    Text,
    Button,
    Image,
    Panel,
}

impl UiWidgetKind {
    pub const ALL: [UiWidgetKind; 4] = [
        UiWidgetKind::Text,
        UiWidgetKind::Button,
        UiWidgetKind::Image,
        UiWidgetKind::Panel,
    ];

    pub fn label(self) -> &'static str {
        match self {
            UiWidgetKind::Text => "Text",
            UiWidgetKind::Button => "Button",
            UiWidgetKind::Image => "Image",
            UiWidgetKind::Panel => "Panel",
        }
    }

    pub fn index(self) -> u8 {
        match self {
            UiWidgetKind::Text => 0,
            UiWidgetKind::Button => 1,
            UiWidgetKind::Image => 2,
            UiWidgetKind::Panel => 3,
        }
    }

    pub fn from_index(index: u8) -> Self {
        match index {
            1 => UiWidgetKind::Button,
            2 => UiWidgetKind::Image,
            3 => UiWidgetKind::Panel,
            _ => UiWidgetKind::Text,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UiWidget {
    pub id: u64,
    pub name: String,
    pub kind: UiWidgetKind,
    pub text: String,
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub color: [u8; 4],
    pub text_color: [u8; 4],
    pub font_size: f32,
    pub image: String,
    pub visible: bool,
}

impl UiWidget {
    pub fn new(id: u64, kind: UiWidgetKind) -> Self {
        let (name, size, color, text_color, font_size, text) = match kind {
            UiWidgetKind::Text => (
                "Text".to_string(),
                [320.0, 60.0],
                [0, 0, 0, 0],
                [255, 255, 255, 255],
                32.0,
                "Hello rustreal".to_string(),
            ),
            UiWidgetKind::Button => (
                "Button".to_string(),
                [220.0, 64.0],
                [52, 83, 150, 235],
                [255, 255, 255, 255],
                24.0,
                "Start".to_string(),
            ),
            UiWidgetKind::Image => (
                "Image".to_string(),
                [320.0, 180.0],
                [255, 255, 255, 255],
                [255, 255, 255, 255],
                20.0,
                String::new(),
            ),
            UiWidgetKind::Panel => (
                "Panel".to_string(),
                [480.0, 270.0],
                [24, 26, 32, 220],
                [255, 255, 255, 255],
                20.0,
                String::new(),
            ),
        };
        Self {
            id,
            name,
            kind,
            text,
            position: [80.0, 80.0],
            size,
            color,
            text_color,
            font_size,
            image: String::new(),
            visible: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UiCanvas {
    pub name: String,
    pub size: [f32; 2],
    pub next_id: u64,
    pub widgets: Vec<UiWidget>,
}

impl Default for UiCanvas {
    fn default() -> Self {
        Self {
            name: "Main Menu".to_string(),
            size: [1920.0, 1080.0],
            next_id: 1,
            widgets: Vec::new(),
        }
    }
}

impl UiCanvas {
    pub fn add(&mut self, kind: UiWidgetKind) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let mut widget = UiWidget::new(id, kind);
        let offset = (self.widgets.len() % 6) as f32 * 24.0;
        widget.position = [80.0 + offset, 80.0 + offset];
        self.widgets.push(widget);
        id
    }

    pub fn find(&self, id: u64) -> Option<&UiWidget> {
        self.widgets.iter().find(|widget| widget.id == id)
    }

    pub fn find_mut(&mut self, id: u64) -> Option<&mut UiWidget> {
        self.widgets.iter_mut().find(|widget| widget.id == id)
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.widgets.len();
        self.widgets.retain(|widget| widget.id != id);
        self.widgets.len() != before
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorKind {
    Cube,
    Sphere,
    Cone,
    Plane,
    Light,
    Camera,
    Character,
    Script,
    StaticMesh,
    SpotLight,
    DirectionalLight,
    PlayerStart,
    TriggerBox,
    EmptyActor,
}

impl ActorKind {
    pub const PRIMITIVES: [ActorKind; 5] = [
        ActorKind::Cube,
        ActorKind::Sphere,
        ActorKind::Cone,
        ActorKind::Plane,
        ActorKind::Character,
    ];

    pub const UNREAL_OBJECTS: [ActorKind; 9] = [
        ActorKind::StaticMesh,
        ActorKind::Light,
        ActorKind::SpotLight,
        ActorKind::DirectionalLight,
        ActorKind::Camera,
        ActorKind::PlayerStart,
        ActorKind::TriggerBox,
        ActorKind::EmptyActor,
        ActorKind::Script,
    ];

    pub const ALL: [ActorKind; 14] = [
        ActorKind::Cube,
        ActorKind::Sphere,
        ActorKind::Cone,
        ActorKind::Plane,
        ActorKind::Character,
        ActorKind::StaticMesh,
        ActorKind::Light,
        ActorKind::SpotLight,
        ActorKind::DirectionalLight,
        ActorKind::Camera,
        ActorKind::PlayerStart,
        ActorKind::TriggerBox,
        ActorKind::EmptyActor,
        ActorKind::Script,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ActorKind::Cube => "Cube",
            ActorKind::Sphere => "Sphere",
            ActorKind::Cone => "Cone",
            ActorKind::Plane => "Plane",
            ActorKind::Light => "Point Light",
            ActorKind::Camera => "Camera Actor",
            ActorKind::Character => "Character",
            ActorKind::Script => "Script Actor",
            ActorKind::StaticMesh => "Static Mesh Actor",
            ActorKind::SpotLight => "Spot Light",
            ActorKind::DirectionalLight => "Directional Light",
            ActorKind::PlayerStart => "Player Start",
            ActorKind::TriggerBox => "Trigger Box",
            ActorKind::EmptyActor => "Empty Actor",
        }
    }

    pub fn ue_class(self) -> &'static str {
        match self {
            ActorKind::Cube
            | ActorKind::Sphere
            | ActorKind::Cone
            | ActorKind::Plane
            | ActorKind::StaticMesh => "StaticMeshActor",
            ActorKind::Light => "PointLight",
            ActorKind::SpotLight => "SpotLight",
            ActorKind::DirectionalLight => "DirectionalLight",
            ActorKind::Camera => "CameraActor",
            ActorKind::Character => "Character",
            ActorKind::Script => "ScriptActor",
            ActorKind::PlayerStart => "PlayerStart",
            ActorKind::TriggerBox => "TriggerBox",
            ActorKind::EmptyActor => "AActor",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            ActorKind::Cube | ActorKind::StaticMesh => "cube",
            ActorKind::Sphere => "sphere",
            ActorKind::Cone => "cone",
            ActorKind::Plane => "box",
            ActorKind::Light | ActorKind::SpotLight | ActorKind::DirectionalLight => "light",
            ActorKind::Camera => "sequence",
            ActorKind::Character => "character",
            ActorKind::Script => "cpp",
            ActorKind::PlayerStart => "play",
            ActorKind::TriggerBox => "box",
            ActorKind::EmptyActor => "add",
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            ActorKind::Cube | ActorKind::StaticMesh => [0x9A, 0x9A, 0xA4],
            ActorKind::Sphere => [0x7E, 0x9B, 0xC9],
            ActorKind::Cone => [0xC9, 0x92, 0x6B],
            ActorKind::Plane => [0x6F, 0x8F, 0x74],
            ActorKind::Light => [0xE8, 0xC8, 0x6A],
            ActorKind::SpotLight => [0xE0, 0xB0, 0x5A],
            ActorKind::DirectionalLight => [0xE8, 0xD8, 0x8A],
            ActorKind::Camera => [0xB0, 0xB0, 0xBC],
            ActorKind::Character => [0xC1, 0x7A, 0x8C],
            ActorKind::Script => [0x76, 0x9F, 0xD8],
            ActorKind::PlayerStart => [0x6A, 0xC8, 0x8A],
            ActorKind::TriggerBox => [0xC8, 0x7A, 0xB8],
            ActorKind::EmptyActor => [0x8A, 0x8A, 0x94],
        }
    }

    pub fn has_mesh(self) -> bool {
        matches!(
            self,
            ActorKind::Cube
                | ActorKind::Sphere
                | ActorKind::Cone
                | ActorKind::Plane
                | ActorKind::Character
                | ActorKind::StaticMesh
        )
    }

    pub fn is_light(self) -> bool {
        matches!(
            self,
            ActorKind::Light | ActorKind::SpotLight | ActorKind::DirectionalLight
        )
    }

    pub fn is_camera(self) -> bool {
        matches!(self, ActorKind::Camera)
    }

    pub fn dynamic_by_default(self) -> bool {
        self.has_mesh()
    }

    pub fn index(self) -> u16 {
        Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0) as u16
    }

    pub fn from_index(index: u16) -> Self {
        *Self::ALL.get(index as usize).unwrap_or(&ActorKind::Cube)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum AnimProperty {
    Position,
    Rotation,
    Scale,
}

impl AnimProperty {
    pub const ALL: [AnimProperty; 3] = [
        AnimProperty::Position,
        AnimProperty::Rotation,
        AnimProperty::Scale,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AnimProperty::Position => "Location",
            AnimProperty::Rotation => "Rotation",
            AnimProperty::Scale => "Scale",
        }
    }

    pub fn index(self) -> u8 {
        match self {
            AnimProperty::Position => 0,
            AnimProperty::Rotation => 1,
            AnimProperty::Scale => 2,
        }
    }

    pub fn from_index(index: u8) -> Self {
        match index {
            1 => AnimProperty::Rotation,
            2 => AnimProperty::Scale,
            _ => AnimProperty::Position,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Keyframe {
    pub time: f32,
    pub value: Vec3,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimTrack {
    pub actor_id: u64,
    pub property: AnimProperty,
    pub keys: Vec<Keyframe>,
}

impl AnimTrack {
    pub fn sample(&self, time: f32) -> Option<Vec3> {
        if self.keys.is_empty() {
            return None;
        }
        if time <= self.keys[0].time {
            return Some(self.keys[0].value);
        }
        if let Some(last) = self.keys.last() {
            if time >= last.time {
                return Some(last.value);
            }
        }
        for pair in self.keys.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if time >= a.time && time <= b.time {
                let span = (b.time - a.time).max(1e-5);
                return Some(a.value.lerp(b.value, (time - a.time) / span));
            }
        }
        None
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimationClip {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<AnimTrack>,
}

impl AnimationClip {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            duration: 3.0,
            tracks: Vec::new(),
        }
    }

    pub fn track_mut(&mut self, actor_id: u64, property: AnimProperty) -> &mut AnimTrack {
        if let Some(index) = self
            .tracks
            .iter()
            .position(|track| track.actor_id == actor_id && track.property == property)
        {
            return &mut self.tracks[index];
        }
        self.tracks.push(AnimTrack {
            actor_id,
            property,
            keys: Vec::new(),
        });
        self.tracks.last_mut().expect("track was just pushed")
    }

    pub fn set_key(&mut self, actor_id: u64, property: AnimProperty, time: f32, value: Vec3) {
        let time = time.clamp(0.0, self.duration.max(0.01));
        let track = self.track_mut(actor_id, property);
        if let Some(key) = track
            .keys
            .iter_mut()
            .find(|key| (key.time - time).abs() < 0.001)
        {
            key.value = value;
            return;
        }
        track.keys.push(Keyframe { time, value });
        track.keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    }

    pub fn apply(&self, scene: &mut Scene, time: f32) {
        for track in &self.tracks {
            if let Some(value) = track.sample(time) {
                if let Some(actor) = scene.find_mut(track.actor_id) {
                    match track.property {
                        AnimProperty::Position => actor.position = value,
                        AnimProperty::Rotation => actor.rotation = value,
                        AnimProperty::Scale => actor.scale = value,
                    }
                }
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Actor {
    pub id: u64,
    pub name: String,
    pub kind: ActorKind,
    pub position: Vec3,
    pub rotation: Vec3,
    pub scale: Vec3,
    pub color: [u8; 3],
    pub visible: bool,
    pub dynamic_body: bool,
    pub folder: String,
    #[serde(default)]
    pub mesh: String,
    #[serde(default)]
    pub texture: String,
}

impl Actor {
    /// Rotation quaternion: rotation.x is pitch, rotation.y is yaw, rotation.z is roll (degrees).
    pub fn rotation_quat(&self) -> rapier3d::glamx::Quat {
        rapier3d::glamx::Quat::from_euler(
            rapier3d::glamx::EulerRot::YXZ,
            self.rotation.y.to_radians(),
            self.rotation.x.to_radians(),
            self.rotation.z.to_radians(),
        )
    }

    pub fn new(id: u64, name: String, kind: ActorKind) -> Self {
        Self {
            id,
            name,
            kind,
            position: Vec3::zero(),
            rotation: Vec3::zero(),
            scale: Vec3::one(),
            color: kind.color(),
            visible: true,
            dynamic_body: kind.dynamic_by_default(),
            folder: String::new(),
            mesh: String::new(),
            texture: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Scene {
    pub name: String,
    pub actors: Vec<Actor>,
    pub next_id: u64,
    pub folders: Vec<String>,
    #[serde(default)]
    pub animations: Vec<AnimationClip>,
    #[serde(default)]
    pub sky: SkySettings,
    #[serde(default)]
    pub ui: UiCanvas,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            name: "Untitled".to_string(),
            actors: Vec::new(),
            next_id: 1,
            folders: vec!["Environment".to_string(), "Gameplay".to_string()],
            animations: Vec::new(),
            sky: SkySettings::default(),
            ui: UiCanvas::default(),
        }
    }
}

impl Scene {
    pub fn starter(template: &str) -> Self {
        let mut scene = Self::default();
        scene.name = template.to_string();
        scene.add_actor(ActorKind::Plane, None);
        if let Some(plane) = scene.actors.first_mut() {
            plane.name = "Floor".to_string();
            plane.scale = Vec3::new(6.0, 0.2, 6.0);
            plane.position = Vec3::new(0.0, -0.1, 0.0);
            plane.dynamic_body = false;
            plane.folder = "Environment".to_string();
        }
        match template {
            "Blank" => {
                scene.add_actor(ActorKind::Cube, None);
            }
            "Third Person" => {
                let character = scene.add_actor(ActorKind::Character, None);
                if let Some(actor) = scene.find_mut(character) {
                    actor.position = Vec3::new(0.0, 0.9, 0.0);
                    actor.folder = "Gameplay".to_string();
                    actor.dynamic_body = false;
                }
                let camera = scene.add_actor(ActorKind::Camera, None);
                if let Some(actor) = scene.find_mut(camera) {
                    actor.position = Vec3::new(0.0, 2.4, -6.0);
                    actor.folder = "Gameplay".to_string();
                }
                scene.add_actor(ActorKind::Cube, None);
            }
            "Archviz" => {
                for i in 0..3 {
                    let id = scene.add_actor(ActorKind::Cube, None);
                    if let Some(actor) = scene.find_mut(id) {
                        actor.position = Vec3::new(-3.0 + i as f32 * 3.0, 0.5, 2.0);
                        actor.folder = "Environment".to_string();
                    }
                }
                let light = scene.add_actor(ActorKind::Light, None);
                if let Some(actor) = scene.find_mut(light) {
                    actor.position = Vec3::new(0.0, 5.0, 0.0);
                }
            }
            _ => {}
        }
        scene
    }

    pub fn add_actor(&mut self, kind: ActorKind, folder: Option<String>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let base = kind.label().to_string();
        let count = self
            .actors
            .iter()
            .filter(|a| a.name.starts_with(&base))
            .count();
        let name = if count == 0 {
            base
        } else {
            format!("{base}{count}")
        };
        let mut actor = Actor::new(id, name, kind);
        if let Some(folder) = folder {
            actor.folder = folder;
        }
        self.actors.push(actor);
        id
    }

    pub fn find(&self, id: u64) -> Option<&Actor> {
        self.actors.iter().find(|a| a.id == id)
    }

    pub fn find_mut(&mut self, id: u64) -> Option<&mut Actor> {
        self.actors.iter_mut().find(|a| a.id == id)
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.actors.len();
        self.actors.retain(|a| a.id != id);
        for clip in &mut self.animations {
            clip.tracks.retain(|track| track.actor_id != id);
        }
        self.actors.len() != before
    }

    pub fn duplicate(&mut self, id: u64) -> Option<u64> {
        let source = self.find(id)?.clone();
        let new_id = self.next_id;
        self.next_id += 1;
        let mut copy = source;
        copy.id = new_id;
        copy.name = format!("{}_Copy", copy.name);
        copy.position.x += 1.5;
        self.actors.push(copy);
        Some(new_id)
    }

    pub fn clip(&self, index: usize) -> Option<&AnimationClip> {
        self.animations.get(index)
    }

    pub fn clip_mut(&mut self, index: usize) -> Option<&mut AnimationClip> {
        self.animations.get_mut(index)
    }
}
