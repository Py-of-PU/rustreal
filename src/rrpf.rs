//! rustreal project format (.rrpf).
//!
//! A single binary container that embeds the whole map, C++ scripts, animation
//! clips and image assets. Layout:
//!
//! ```text
//! "RRPF" | u16 version | u16 flags | u32 meta_len | meta | images | meshes | u64 checksum
//! ```
//!
//! Strings are UTF-8 with a `u32` byte length. The checksum is FNV-1a over every
//! byte before it, so a truncated or edited file is rejected instead of silently
//! loading a broken map.

use std::io::Read;
use std::path::Path;

use crate::assets::{ImageAsset, MeshAsset};
use crate::scene::{
    Actor, ActorKind, AnimProperty, AnimTrack, AnimationClip, Keyframe, Scene, SkySettings,
    UiCanvas, UiWidget, UiWidgetKind, Vec3,
};

pub const MAGIC: [u8; 4] = *b"RRPF";
pub const FORMAT_VERSION: u16 = 3;

#[derive(Clone, Debug)]
pub struct ScriptAsset {
    pub name: String,
    pub code: String,
}

#[derive(Clone, Debug)]
pub struct ProjectData {
    pub name: String,
    pub template: String,
    pub engine: String,
    pub scene: Scene,
    pub scripts: Vec<ScriptAsset>,
    pub images: Vec<ImageAsset>,
    pub meshes: Vec<MeshAsset>,
}

pub fn write_file(path: &Path, data: &ProjectData) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
    }
    let bytes = encode(data);
    std::fs::write(path, bytes).map_err(|err| err.to_string())
}

pub fn read_file(path: &Path) -> Result<ProjectData, String> {
    let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
    decode(&bytes)
}

#[derive(Clone, Debug)]
pub struct ProjectInfo {
    pub name: String,
    pub template: String,
    pub engine: String,
}

/// Reads only the metadata block, so listing projects never loads embedded images.
pub fn read_info(path: &Path) -> Result<ProjectInfo, String> {
    let mut file = std::fs::File::open(path).map_err(|err| err.to_string())?;
    let mut header = [0u8; 12];
    file.read_exact(&mut header)
        .map_err(|err| err.to_string())?;
    if header[0..4] != MAGIC {
        return Err("Not a rustreal project (RRPF signature missing)".to_string());
    }
    let version = u16::from_le_bytes([header[4], header[5]]);
    if version == 0 || version > FORMAT_VERSION {
        return Err(format!("Unsupported RRPF version {version}"));
    }
    let meta_len = u32::from_le_bytes([header[8], header[9], header[10], header[11]]) as usize;
    if meta_len > 64 * 1024 * 1024 {
        return Err("RRPF metadata is too large".to_string());
    }
    let mut meta_bytes = vec![0u8; meta_len];
    file.read_exact(&mut meta_bytes)
        .map_err(|err| err.to_string())?;
    let mut meta = Reader::new(&meta_bytes);
    Ok(ProjectInfo {
        name: meta.string()?,
        template: meta.string()?,
        engine: meta.string()?,
    })
}

pub fn encode(data: &ProjectData) -> Vec<u8> {
    let mut meta = Vec::new();
    put_string(&mut meta, &data.name);
    put_string(&mut meta, &data.template);
    put_string(&mut meta, &data.engine);
    encode_scene(&mut meta, &data.scene);
    put_u32(&mut meta, data.scripts.len() as u32);
    for script in &data.scripts {
        put_string(&mut meta, &script.name);
        put_string(&mut meta, &script.code);
    }

    let mut body = Vec::new();
    body.extend_from_slice(&MAGIC);
    put_u16(&mut body, FORMAT_VERSION);
    put_u16(&mut body, 0);
    put_u32(&mut body, meta.len() as u32);
    body.extend_from_slice(&meta);
    put_u32(&mut body, data.images.len() as u32);
    for image in &data.images {
        put_string(&mut body, &image.name);
        put_string(&mut body, &image.mime);
        put_u32(&mut body, image.bytes.len() as u32);
        body.extend_from_slice(&image.bytes);
    }
    put_u32(&mut body, data.meshes.len() as u32);
    for mesh in &data.meshes {
        put_string(&mut body, &mesh.name);
        put_string(&mut body, &mesh.source_name);
        put_string(&mut body, &mesh.format);
        put_u32(&mut body, mesh.bytes.len() as u32);
        body.extend_from_slice(&mesh.bytes);
        put_string(&mut body, mesh.texture.as_deref().unwrap_or(""));
        put_u32(&mut body, mesh.animations.len() as u32);
        for animation in &mesh.animations {
            put_string(&mut body, animation);
        }
    }

    let checksum = fnv1a(&body);
    put_u64(&mut body, checksum);
    body
}

pub fn decode(bytes: &[u8]) -> Result<ProjectData, String> {
    if bytes.len() < 4 + 2 + 2 + 4 + 8 {
        return Err("RRPF file is too short".to_string());
    }
    if bytes[0..4] != MAGIC {
        return Err("Not a rustreal project (RRPF signature missing)".to_string());
    }
    let stored = u64::from_le_bytes(
        bytes[bytes.len() - 8..]
            .try_into()
            .map_err(|_| "RRPF checksum is truncated".to_string())?,
    );
    let expected = fnv1a(&bytes[..bytes.len() - 8]);
    if stored != expected {
        return Err("RRPF checksum mismatch — the project file is corrupted".to_string());
    }

    let mut reader = Reader::new(&bytes[..bytes.len() - 8]);
    reader.take(4)?;
    let version = reader.u16()?;
    if version == 0 || version > FORMAT_VERSION {
        return Err(format!(
            "Unsupported RRPF version {version} (this build reads up to {FORMAT_VERSION})"
        ));
    }
    let _flags = reader.u16()?;
    let meta_len = reader.u32()? as usize;
    let meta_bytes = reader.take(meta_len)?;

    let mut meta = Reader::new(meta_bytes);
    let name = meta.string()?;
    let template = meta.string()?;
    let engine = meta.string()?;
    let scene = decode_scene(&mut meta, version)?;
    let script_count = meta.u32()? as usize;
    let mut scripts = Vec::with_capacity(script_count.min(4096));
    for _ in 0..script_count {
        scripts.push(ScriptAsset {
            name: meta.string()?,
            code: meta.string()?,
        });
    }
    if !meta.done() {
        return Err("RRPF metadata has trailing bytes".to_string());
    }

    let image_count = reader.u32()? as usize;
    let mut images = Vec::with_capacity(image_count.min(4096));
    for _ in 0..image_count {
        let name = reader.string()?;
        let mime = reader.string()?;
        let len = reader.u32()? as usize;
        let data = reader.take(len)?;
        images.push(ImageAsset {
            name,
            mime,
            bytes: data.to_vec(),
        });
    }
    let mesh_count = if version >= 2 {
        reader.u32()? as usize
    } else {
        0
    };
    let mut meshes = Vec::with_capacity(mesh_count.min(4096));
    for _ in 0..mesh_count {
        let name = reader.string()?;
        let source_name = reader.string()?;
        let format = reader.string()?;
        let len = reader.u32()? as usize;
        let bytes = reader.take(len)?.to_vec();
        let texture = reader.string()?;
        let animation_count = reader.u32()? as usize;
        let mut animations = Vec::with_capacity(animation_count.min(4096));
        for _ in 0..animation_count {
            animations.push(reader.string()?);
        }
        meshes.push(MeshAsset::from_stored(
            name,
            source_name,
            format,
            bytes,
            if texture.is_empty() {
                None
            } else {
                Some(texture)
            },
            animations,
        ));
    }
    if !reader.done() {
        return Err("RRPF file has trailing bytes".to_string());
    }

    Ok(ProjectData {
        name,
        template,
        engine,
        scene,
        scripts,
        images,
        meshes,
    })
}

fn encode_scene(out: &mut Vec<u8>, scene: &Scene) {
    put_string(out, &scene.name);
    put_u64(out, scene.next_id);
    put_u32(out, scene.folders.len() as u32);
    for folder in &scene.folders {
        put_string(out, folder);
    }
    put_u32(out, scene.actors.len() as u32);
    for actor in &scene.actors {
        put_u64(out, actor.id);
        put_string(out, &actor.name);
        put_u16(out, actor.kind.index());
        put_vec3(out, actor.position);
        put_vec3(out, actor.rotation);
        put_vec3(out, actor.scale);
        out.extend_from_slice(&actor.color);
        put_u8(out, actor.visible as u8);
        put_u8(out, actor.dynamic_body as u8);
        put_string(out, &actor.folder);
        put_string(out, &actor.mesh);
        put_string(out, &actor.texture);
        put_f32(out, actor.intensity);
        put_f32(out, actor.range);
        put_string(out, &actor.material);
    }
    put_u32(out, scene.animations.len() as u32);
    for clip in &scene.animations {
        put_string(out, &clip.name);
        put_f32(out, clip.duration);
        put_u32(out, clip.tracks.len() as u32);
        for track in &clip.tracks {
            put_u64(out, track.actor_id);
            put_u8(out, track.property.index());
            put_u32(out, track.keys.len() as u32);
            for key in &track.keys {
                put_f32(out, key.time);
                put_vec3(out, key.value);
            }
        }
    }
    encode_sky(out, &scene.sky);
    encode_ui(out, &scene.ui);
    put_u32(out, scene.materials.len() as u32);
    for material in &scene.materials {
        put_string(out, &material.name);
        put_string(out, &material.source);
    }
}

fn encode_sky(out: &mut Vec<u8>, sky: &SkySettings) {
    put_u8(out, sky.enabled as u8);
    out.extend_from_slice(&sky.top_color);
    out.extend_from_slice(&sky.horizon_color);
    out.extend_from_slice(&sky.ground_color);
    out.extend_from_slice(&sky.sun_color);
    put_vec3(out, sky.sun_direction);
    put_f32(out, sky.sun_intensity);
}

fn encode_ui(out: &mut Vec<u8>, ui: &UiCanvas) {
    put_string(out, &ui.name);
    put_f32(out, ui.size[0]);
    put_f32(out, ui.size[1]);
    put_u64(out, ui.next_id);
    put_u32(out, ui.widgets.len() as u32);
    for widget in &ui.widgets {
        put_u64(out, widget.id);
        put_string(out, &widget.name);
        put_u8(out, widget.kind.index());
        put_string(out, &widget.text);
        put_f32(out, widget.position[0]);
        put_f32(out, widget.position[1]);
        put_f32(out, widget.size[0]);
        put_f32(out, widget.size[1]);
        out.extend_from_slice(&widget.color);
        out.extend_from_slice(&widget.text_color);
        put_f32(out, widget.font_size);
        put_string(out, &widget.image);
        put_u8(out, widget.visible as u8);
    }
}

fn decode_scene(reader: &mut Reader<'_>, version: u16) -> Result<Scene, String> {
    let name = reader.string()?;
    let next_id = reader.u64()?;
    let folder_count = reader.u32()? as usize;
    let mut folders = Vec::with_capacity(folder_count.min(4096));
    for _ in 0..folder_count {
        folders.push(reader.string()?);
    }
    let actor_count = reader.u32()? as usize;
    let mut actors = Vec::with_capacity(actor_count.min(100_000));
    for _ in 0..actor_count {
        let id = reader.u64()?;
        let name = reader.string()?;
        let kind = ActorKind::from_index(reader.u16()?);
        let position = reader.vec3()?;
        let rotation = reader.vec3()?;
        let scale = reader.vec3()?;
        let color = [reader.u8()?, reader.u8()?, reader.u8()?];
        let visible = reader.u8()? != 0;
        let dynamic_body = reader.u8()? != 0;
        let folder = reader.string()?;
        let (mesh, texture) = if version >= 2 {
            (reader.string()?, reader.string()?)
        } else {
            (String::new(), String::new())
        };
        let (intensity, range, material) = if version >= 3 {
            (reader.f32()?, reader.f32()?, reader.string()?)
        } else {
            (0.0, 0.0, String::new())
        };
        actors.push(Actor {
            id,
            name,
            kind,
            position,
            rotation,
            scale,
            color,
            visible,
            dynamic_body,
            folder,
            mesh,
            texture,
            intensity,
            range,
            material,
        });
    }
    let clip_count = reader.u32()? as usize;
    let mut animations = Vec::with_capacity(clip_count.min(4096));
    for _ in 0..clip_count {
        let name = reader.string()?;
        let duration = reader.f32()?;
        let track_count = reader.u32()? as usize;
        let mut tracks = Vec::with_capacity(track_count.min(100_000));
        for _ in 0..track_count {
            let actor_id = reader.u64()?;
            let property = AnimProperty::from_index(reader.u8()?);
            let key_count = reader.u32()? as usize;
            let mut keys = Vec::with_capacity(key_count.min(100_000));
            for _ in 0..key_count {
                keys.push(Keyframe {
                    time: reader.f32()?,
                    value: reader.vec3()?,
                });
            }
            tracks.push(AnimTrack {
                actor_id,
                property,
                keys,
            });
        }
        animations.push(AnimationClip {
            name,
            duration,
            tracks,
        });
    }
    let (sky, ui) = if version >= 2 {
        (decode_sky(reader)?, decode_ui(reader)?)
    } else {
        (SkySettings::default(), UiCanvas::default())
    };
    let materials = if version >= 3 {
        let count = reader.u32()? as usize;
        let mut materials = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            let name = reader.string()?;
            let source = reader.string()?;
            materials.push(crate::shader::Material { name, source });
        }
        materials
    } else {
        crate::shader::default_materials()
    };
    Ok(Scene {
        name,
        actors,
        next_id,
        folders,
        animations,
        sky,
        ui,
        materials,
    })
}

fn decode_sky(reader: &mut Reader<'_>) -> Result<SkySettings, String> {
    let enabled = reader.u8()? != 0;
    let top_color = [reader.u8()?, reader.u8()?, reader.u8()?];
    let horizon_color = [reader.u8()?, reader.u8()?, reader.u8()?];
    let ground_color = [reader.u8()?, reader.u8()?, reader.u8()?];
    let sun_color = [reader.u8()?, reader.u8()?, reader.u8()?];
    let sun_direction = reader.vec3()?;
    let sun_intensity = reader.f32()?;
    Ok(SkySettings {
        enabled,
        top_color,
        horizon_color,
        ground_color,
        sun_color,
        sun_direction,
        sun_intensity,
    })
}

fn decode_ui(reader: &mut Reader<'_>) -> Result<UiCanvas, String> {
    let name = reader.string()?;
    let size = [reader.f32()?, reader.f32()?];
    let next_id = reader.u64()?;
    let count = reader.u32()? as usize;
    let mut widgets = Vec::with_capacity(count.min(100_000));
    for _ in 0..count {
        widgets.push(UiWidget {
            id: reader.u64()?,
            name: reader.string()?,
            kind: UiWidgetKind::from_index(reader.u8()?),
            text: reader.string()?,
            position: [reader.f32()?, reader.f32()?],
            size: [reader.f32()?, reader.f32()?],
            color: [reader.u8()?, reader.u8()?, reader.u8()?, reader.u8()?],
            text_color: [reader.u8()?, reader.u8()?, reader.u8()?, reader.u8()?],
            font_size: reader.f32()?,
            image: reader.string()?,
            visible: reader.u8()? != 0,
        });
    }
    Ok(UiCanvas {
        name,
        size,
        next_id,
        widgets,
    })
}

pub fn mime_for_extension(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "tga" => "image/x-tga",
        "tif" | "tiff" => "image/tiff",
        _ => "image/png",
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn put_u8(out: &mut Vec<u8>, value: u8) {
    out.push(value);
}

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_f32(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_vec3(out: &mut Vec<u8>, value: Vec3) {
    put_f32(out, value.x);
    put_f32(out, value.y);
    put_f32(out, value.z);
}

fn put_string(out: &mut Vec<u8>, value: &str) {
    put_u32(out, value.len() as u32);
    out.extend_from_slice(value.as_bytes());
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn done(&self) -> bool {
        self.pos == self.data.len()
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| "RRPF length overflow".to_string())?;
        if end > self.data.len() {
            return Err("RRPF file is truncated".to_string());
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(
            self.take(2)?.try_into().map_err(|_| "u16")?,
        ))
    }

    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| "u32")?,
        ))
    }

    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().map_err(|_| "u64")?,
        ))
    }

    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(
            self.take(4)?.try_into().map_err(|_| "f32")?,
        ))
    }

    fn vec3(&mut self) -> Result<Vec3, String> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }

    fn string(&mut self) -> Result<String, String> {
        let len = self.u32()? as usize;
        if len > 64 * 1024 * 1024 {
            return Err("RRPF string is too large".to_string());
        }
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| "RRPF string is not UTF-8".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ProjectData {
        let mut scene = Scene::starter("Third Person");
        let mut clip = AnimationClip::new("Intro");
        if let Some(actor) = scene.actors.first() {
            clip.set_key(actor.id, AnimProperty::Position, 0.0, actor.position);
            clip.set_key(
                actor.id,
                AnimProperty::Position,
                2.0,
                Vec3::new(3.0, 1.0, 0.0),
            );
        }
        scene.animations.push(clip);
        scene.ui.add(UiWidgetKind::Text);
        scene.sky.top_color = [10, 20, 30];
        let obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".to_vec();
        let mesh = MeshAsset::from_stored(
            "tri".to_string(),
            "tri.obj".to_string(),
            "obj".to_string(),
            obj,
            None,
            Vec::new(),
        );
        ProjectData {
            name: "Demo".to_string(),
            template: "Third Person".to_string(),
            engine: "rustreal 0.0.0.1".to_string(),
            scene,
            scripts: vec![ScriptAsset {
                name: "GameMode.cpp".to_string(),
                code: "// demo\n".to_string(),
            }],
            images: vec![ImageAsset {
                name: "cover.png".to_string(),
                mime: "image/png".to_string(),
                bytes: vec![0x89, b'P', b'N', b'G', 1, 2, 3],
            }],
            meshes: vec![mesh],
        }
    }

    #[test]
    fn roundtrip_keeps_scene_scripts_and_images() {
        let data = sample();
        let bytes = encode(&data);
        let decoded = decode(&bytes).expect("decode");
        assert_eq!(decoded.name, "Demo");
        assert_eq!(decoded.scene.actors.len(), data.scene.actors.len());
        assert_eq!(decoded.scripts[0].name, "GameMode.cpp");
        assert_eq!(decoded.images[0].bytes, data.images[0].bytes);
        assert_eq!(decoded.scene.animations[0].tracks[0].keys.len(), 2);
        assert_eq!(decoded.scene.actors[0].kind, data.scene.actors[0].kind);
        assert!(decoded.scene.sky.enabled);
        assert_eq!(decoded.scene.sky.top_color, [10, 20, 30]);
        assert_eq!(decoded.scene.ui.size, data.scene.ui.size);
        assert_eq!(decoded.scene.ui.widgets.len(), 1);
        assert_eq!(decoded.meshes.len(), 1);
        assert_eq!(decoded.meshes[0].triangle_count(), 1);
    }

    #[test]
    fn rejects_corrupted_file() {
        let mut bytes = encode(&sample());
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn file_roundtrip() {
        let path = std::env::temp_dir().join(format!("rustreal_{}.rrpf", std::process::id()));
        let data = sample();
        write_file(&path, &data).unwrap();
        assert!(path.exists());
        let decoded = read_file(&path).unwrap();
        assert_eq!(decoded.name, "Demo");
        let _ = std::fs::remove_file(path);
    }
}
