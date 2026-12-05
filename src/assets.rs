//! Imported image and mesh assets.
//!
//! Meshes are imported with Assimp through `russimp`, so `.obj`, `.gltf`,
//! `.glb`, `.fbx`, `.blend` and other Assimp-supported formats share one path.

use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use russimp::material::{DataContent, TextureType};
use russimp::scene::{PostProcess, Scene as AssimpScene};

#[derive(Clone, Debug)]
pub struct ImageAsset {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct MeshAsset {
    pub name: String,
    pub source_name: String,
    pub format: String,
    pub bytes: Vec<u8>,
    pub texture: Option<String>,
    pub animations: Vec<String>,
    pub vertices: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub bounds: [f32; 6],
    pub error: Option<String>,
}

impl MeshAsset {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_ready(&self) -> bool {
        self.error.is_none() && !self.indices.is_empty()
    }

    pub fn import_file(path: &Path) -> Result<(Self, Vec<ImageAsset>), String> {
        let format = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if format.is_empty() {
            return Err("3D asset has no file extension".to_string());
        }
        let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
        if bytes.is_empty() {
            return Err("3D asset is empty".to_string());
        }
        let source_name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("model.{format}"));
        let stem = path
            .file_stem()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "Mesh".to_string());
        let (mut mesh, images) = Self::parse(&stem, &source_name, &format, &bytes);
        mesh.bytes = bytes;
        Ok((mesh, images))
    }

    pub fn from_stored(
        name: String,
        source_name: String,
        format: String,
        bytes: Vec<u8>,
        texture: Option<String>,
        animations: Vec<String>,
    ) -> Self {
        let (mut mesh, _) = Self::parse(&name, &source_name, &format, &bytes);
        mesh.bytes = bytes;
        mesh.texture = texture;
        if !animations.is_empty() {
            mesh.animations = animations;
        }
        mesh
    }

    fn parse(stem: &str, source_name: &str, format: &str, bytes: &[u8]) -> (Self, Vec<ImageAsset>) {
        let mut asset = Self {
            name: stem.to_string(),
            source_name: source_name.to_string(),
            format: format.to_string(),
            bytes: Vec::new(),
            texture: None,
            animations: Vec::new(),
            vertices: Vec::new(),
            normals: Vec::new(),
            indices: Vec::new(),
            bounds: [0.0; 6],
            error: None,
        };

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "rustreal_import_{}_{}_{}",
            std::process::id(),
            nanos,
            sanitize_filename(stem)
        ));
        if std::fs::create_dir_all(&dir).is_err() {
            asset.error = Some("Could not create a temporary import folder".to_string());
            return (asset, Vec::new());
        }
        let path = dir.join(format!("{}.{}", sanitize_filename(stem), format));
        if std::fs::write(&path, bytes).is_err() {
            let _ = std::fs::remove_dir_all(&dir);
            asset.error = Some("Could not write the temporary mesh file".to_string());
            return (asset, Vec::new());
        }

        let path_text = path.to_string_lossy().to_string();
        let scene = AssimpScene::from_file(
            &path_text,
            vec![
                PostProcess::Triangulate,
                PostProcess::JoinIdenticalVertices,
                PostProcess::GenerateSmoothNormals,
                PostProcess::ValidateDataStructure,
                PostProcess::PreTransformVertices,
            ],
        );
        let _ = std::fs::remove_dir_all(&dir);

        let scene = match scene {
            Ok(scene) => scene,
            Err(err) => {
                asset.error = Some(format!("Assimp could not read the file: {err}"));
                return (asset, Vec::new());
            }
        };

        let mut images: HashMap<String, ImageAsset> = HashMap::new();
        let mut texture_for_material: HashMap<u32, String> = HashMap::new();
        let mut used_texture_names: HashMap<String, u32> = HashMap::new();
        for (material_index, material) in scene.materials.iter().enumerate() {
            let texture = material
                .textures
                .get(&TextureType::BaseColor)
                .or_else(|| material.textures.get(&TextureType::Diffuse))
                .or_else(|| material.textures.get(&TextureType::Ambient));
            let Some(texture) = texture else {
                continue;
            };
            let texture = texture.borrow();
            let Some(bytes) = texture_bytes(&texture) else {
                continue;
            };
            let extension = texture_extension(&texture.ach_format_hint, &texture.filename);
            let base = if texture.filename.is_empty() {
                format!("{stem}_material{material_index}")
            } else {
                Path::new(&texture.filename)
                    .file_stem()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| format!("{stem}_material{material_index}"))
            };
            let mut name = format!("{}.{extension}", sanitize_filename(&base));
            let mut counter = 1;
            while images.contains_key(&name) || used_texture_names.contains_key(&name) {
                name = format!("{}_{}.{}", sanitize_filename(&base), counter, extension);
                counter += 1;
            }
            used_texture_names.insert(name.clone(), 1);
            let mime = match extension.as_str() {
                "jpg" | "jpeg" => "image/jpeg",
                "gif" => "image/gif",
                "webp" => "image/webp",
                "bmp" => "image/bmp",
                _ => "image/png",
            };
            images.insert(
                name.clone(),
                ImageAsset {
                    name: name.clone(),
                    mime: mime.to_string(),
                    bytes,
                },
            );
            texture_for_material
                .entry(material_index as u32)
                .or_insert(name);
        }

        let mut bounds_min = [f32::INFINITY; 3];
        let mut bounds_max = [f32::NEG_INFINITY; 3];
        for mesh in &scene.meshes {
            let base = asset.vertices.len() as u32;
            for vertex in &mesh.vertices {
                asset.vertices.push([vertex.x, vertex.y, vertex.z]);
                bounds_min[0] = bounds_min[0].min(vertex.x);
                bounds_min[1] = bounds_min[1].min(vertex.y);
                bounds_min[2] = bounds_min[2].min(vertex.z);
                bounds_max[0] = bounds_max[0].max(vertex.x);
                bounds_max[1] = bounds_max[1].max(vertex.y);
                bounds_max[2] = bounds_max[2].max(vertex.z);
            }
            for normal in &mesh.normals {
                asset.normals.push([normal.x, normal.y, normal.z]);
            }
            while asset.normals.len() < asset.vertices.len() {
                asset.normals.push([0.0, 1.0, 0.0]);
            }
            for face in &mesh.faces {
                let indices = &face.0;
                if indices.len() < 3 {
                    continue;
                }
                for index in 1..indices.len() - 1 {
                    asset.indices.push(base + indices[0]);
                    asset.indices.push(base + indices[index]);
                    asset.indices.push(base + indices[index + 1]);
                }
            }
            if asset.texture.is_none() {
                asset.texture = texture_for_material.get(&mesh.material_index).cloned();
            }
        }
        if asset.vertices.is_empty() {
            asset.error = Some("The file contains no mesh geometry".to_string());
        }
        asset.bounds = if asset.vertices.is_empty() {
            [0.0; 6]
        } else {
            [
                bounds_min[0],
                bounds_min[1],
                bounds_min[2],
                bounds_max[0],
                bounds_max[1],
                bounds_max[2],
            ]
        };
        asset.animations = scene
            .animations
            .iter()
            .map(|animation| animation.name.clone())
            .filter(|name| !name.is_empty())
            .collect();

        (asset, images.into_values().collect())
    }
}

fn texture_bytes(texture: &russimp::material::Texture) -> Option<Vec<u8>> {
    match &texture.data {
        DataContent::Bytes(bytes) => Some(bytes.clone()),
        DataContent::Texel(texels) => {
            let width = texture.width.max(1);
            let height = texture.height.max(1);
            let mut image = image::RgbaImage::new(width, height);
            for (index, texel) in texels.iter().enumerate() {
                let x = index as u32 % width;
                let y = index as u32 / width;
                if x >= width || y >= height {
                    break;
                }
                image.put_pixel(x, y, image::Rgba([texel.r, texel.g, texel.b, texel.a]));
            }
            let mut bytes = std::io::Cursor::new(Vec::new());
            image
                .write_to(&mut bytes, image::ImageFormat::Png)
                .ok()
                .map(|_| bytes.into_inner())
        }
    }
}

fn texture_extension(hint: &str, filename: &str) -> String {
    let hint = hint.trim_start_matches('.').to_ascii_lowercase();
    if matches!(
        hint.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
    ) {
        return if hint == "jpeg" {
            "jpg".to_string()
        } else {
            hint
        };
    }
    let extension = Path::new(filename)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    if matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
    ) {
        if extension == "jpeg" {
            "jpg".to_string()
        } else {
            extension
        }
    } else {
        "png".to_string()
    }
}

fn sanitize_filename(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || character == '_' || character == '-' {
                character
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "asset".to_string()
    } else {
        cleaned
    }
}

pub fn supported_mesh_extension(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "obj"
            | "gltf"
            | "glb"
            | "fbx"
            | "blend"
            | "dae"
            | "3ds"
            | "stl"
            | "ply"
            | "x"
            | "lwo"
            | "lws"
            | "ac"
            | "ms3d"
            | "md5mesh"
            | "md5anim"
            | "smd"
            | "b3d"
            | "q3o"
            | "q3s"
            | "off"
            | "ifc"
            | "x3d"
            | "ase"
    )
}

pub fn supported_image_extension(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tga" | "tif" | "tiff"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_obj_triangles() {
        let path =
            std::env::temp_dir().join(format!("rustreal_asset_test_{}.obj", std::process::id()));
        std::fs::write(
            &path,
            "v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 0 1\nf 1//1 2//1 3//1\n",
        )
        .unwrap();
        let (mesh, images) = MeshAsset::import_file(&path).expect("obj import");
        assert!(mesh.error.is_none(), "{:?}", mesh.error);
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.vertices.len(), 3);
        assert!(images.is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn recognizes_extensions() {
        assert!(supported_mesh_extension(Path::new("a.fbx")));
        assert!(supported_mesh_extension(Path::new("a.blend")));
        assert!(supported_mesh_extension(Path::new("a.gltf")));
        assert!(!supported_mesh_extension(Path::new("a.png")));
        assert!(supported_image_extension(Path::new("a.JPEG")));
    }
}
