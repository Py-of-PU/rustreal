//! UnrealEd text (`T3D`) level writer.
//!
//! Unreal Engine has no public API to synthesise a binary `.umap` from code,
//! but the editor still reads T3D — the text representation it puts in the
//! clipboard — through *File → Import Into Level* and through pasting actors
//! into the level viewport. export writes both, so a project saved here can be
//! opened in Unreal Engine and filled with its actors.

use crate::scene::{Actor, ActorKind, Scene, Vec3};

/// rustreal works in metres, Unreal Engine in centimetres.
const UNIT_SCALE: f32 = 100.0;

/// The Unreal class an actor kind maps to when exported.
pub fn unreal_class(kind: ActorKind) -> &'static str {
    match kind {
        ActorKind::Cube
        | ActorKind::Sphere
        | ActorKind::Cone
        | ActorKind::Cylinder
        | ActorKind::Torus
        | ActorKind::Plane
        | ActorKind::StaticMesh => "StaticMeshActor",
        ActorKind::Character => "Character",
        ActorKind::Light => "PointLight",
        ActorKind::SpotLight => "SpotLight",
        ActorKind::Sun | ActorKind::DirectionalLight => "DirectionalLight",
        ActorKind::RectLight => "RectLight",
        ActorKind::SkyLight => "SkyLight",
        ActorKind::Sky => "SkyAtmosphere",
        ActorKind::ExponentialHeightFog => "ExponentialHeightFog",
        ActorKind::PostProcessVolume => "PostProcessVolume",
        ActorKind::Camera => "CameraActor",
        ActorKind::PlayerStart => "PlayerStart",
        ActorKind::TriggerBox => "TriggerBox",
        ActorKind::TriggerSphere => "TriggerSphere",
        ActorKind::DecalActor => "DecalActor",
        ActorKind::TargetPoint => "TargetPoint",
        ActorKind::AudioActor => "AmbientSound",
        ActorKind::NavMeshBounds => "NavMeshBoundsVolume",
        ActorKind::ReflectionCapture => "SphereReflectionCapture",
        ActorKind::TextRender => "TextRenderActor",
        ActorKind::EmptyActor => "Actor",
        ActorKind::Script => "Actor",
    }
}

fn shape_mesh(kind: ActorKind) -> Option<&'static str> {
    Some(match kind {
        ActorKind::Cube => "/Engine/BasicShapes/Cube.Cube",
        ActorKind::Sphere => "/Engine/BasicShapes/Sphere.Sphere",
        ActorKind::Cone => "/Engine/BasicShapes/Cone.Cone",
        ActorKind::Cylinder => "/Engine/BasicShapes/Cylinder.Cylinder",
        ActorKind::Torus => "/Engine/BasicShapes/Torus.Torus",
        ActorKind::Plane => "/Engine/BasicShapes/Plane.Plane",
        _ => return None,
    })
}

fn component_class(class: &str) -> Option<&'static str> {
    Some(match class {
        "StaticMeshActor" => "StaticMeshComponent",
        "PointLight" => "PointLightComponent",
        "SpotLight" => "SpotLightComponent",
        "DirectionalLight" => "DirectionalLightComponent",
        "RectLight" => "RectLightComponent",
        "SkyLight" => "SkyLightComponent",
        "SkyAtmosphere" => "SkyAtmosphereComponent",
        "ExponentialHeightFog" => "ExponentialHeightFogComponent",
        "CameraActor" => "CameraComponent",
        _ => return None,
    })
}

fn global_name(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "Actor".to_string()
    } else {
        trimmed.to_string()
    }
}

fn num(value: f32) -> String {
    if value.abs() < 0.000_05 {
        "0".to_string()
    } else {
        let text = format!("{value:.4}");
        let text = text.trim_end_matches('0').trim_end_matches('.').to_string();
        text
    }
}

fn vector(value: Vec3) -> String {
    format!(
        "(X={},Y={},Z={})",
        num(value.x * UNIT_SCALE),
        num(value.y * UNIT_SCALE),
        num(value.z * UNIT_SCALE)
    )
}

fn rotation(actor: &Actor) -> String {
    format!(
        "(Pitch={},Yaw={},Roll={})",
        num(actor.rotation.x),
        num(actor.rotation.y),
        num(actor.rotation.z)
    )
}

fn colour(actor: &Actor) -> String {
    let [r, g, b] = actor.color;
    format!("(R={r},G={g},B={b},A=255)")
}

fn actor_block(actor: &Actor, index: usize, taken: &mut Vec<String>) -> String {
    let class = unreal_class(actor.kind);
    let mut name = format!("{}_{}", global_name(class), index);
    let mut counter = 1;
    while taken.iter().any(|used| used == &name) {
        name = format!("{}_{}_{}", global_name(class), index, counter);
        counter += 1;
    }
    taken.push(name.clone());

    let mut out = String::new();
    out.push_str(&format!("Begin Actor Class={class} Name={name}\n"));
    if let Some(component) = component_class(class) {
        let component_name = format!("{component}0");
        out.push_str(&format!(
            "   Begin Object Class={component} Name={component_name}\n"
        ));
        if let Some(mesh) = shape_mesh(actor.kind) {
            out.push_str(&format!("      StaticMesh={mesh}\n"));
        }
        if matches!(
            class,
            "PointLight" | "SpotLight" | "RectLight" | "DirectionalLight"
        ) {
            let intensity = actor.intensity();
            out.push_str(&format!("      Intensity={}\n", num(intensity)));
            out.push_str(&format!("      LightColor={}\n", colour(actor)));
            if actor.range() > 0.0 {
                out.push_str(&format!(
                    "      AttenuationRadius={}\n",
                    num(actor.range() * UNIT_SCALE)
                ));
            }
        }
        out.push_str("   End Object\n");
        out.push_str(&format!("   Components(0)={component_name}\n"));
        out.push_str(&format!("   {component}=\"{component_name}\"\n"));
    }
    out.push_str(&format!("   ActorLabel=\"{}\"\n", actor.name.replace('"', "'")));
    out.push_str(&format!("   Location={}\n", vector(actor.position)));
    out.push_str(&format!("   Rotation={}\n", rotation(actor)));
    out.push_str(&format!(
        "   DrawScale3D=(X={},Y={},Z={})\n",
        num(actor.scale.x),
        num(actor.scale.y),
        num(actor.scale.z)
    ));
    out.push_str("End Actor\n\n");
    out
}

/// Serialises the whole scene into an UnrealEd T3D level.
pub fn scene_to_t3d(scene: &Scene) -> String {
    let mut out = String::new();
    out.push_str("Begin Map\n");
    out.push_str("   Begin Level\n");
    let mut taken = Vec::new();
    for (index, actor) in scene.actors.iter().enumerate() {
        out.push_str(&actor_block(actor, index + 1, &mut taken));
    }
    out.push_str("   End Level\n");
    out.push_str("Begin Surface\nEnd Surface\n");
    out.push_str("End Map\n");
    out
}

/// `Config/DefaultEngine.ini` for an exported project: default maps, colour
/// space and a mobile-friendly renderer that needs no extra plugin.
pub fn default_engine_ini(project: &str) -> String {
    format!(
        "[/Script/EngineSettings.GameMapsSettings]\n\
         GameDefaultMap=/Game/Maps/{project}.{project}\n\
         EditorStartupMap=/Game/Maps/{project}.{project}\n\
         GlobalDefaultGameMode=/Script/Engine.GameModeBase\n\n\
         [/Script/Engine.RendererSettings]\n\
         r.DefaultFeature.AutoExposure=False\n\
         r.DefaultFeature.MotionBlur=False\n\
         r.GenerateMeshDistanceFields=True\n\
         r.DynamicGlobalIlluminationMethod=1\n\
         r.ReflectionMethod=1\n\n\
         [/Script/Engine.Engine]\n\
         +ActiveGameNameRedirects=(OldGameName=\"TP_Blank\",NewGameName=\"/Script/{project}\")\n"
    )
}

/// `Config/DefaultGame.ini` with the description shown in the project browser.
pub fn default_game_ini(name: &str, description: &str) -> String {
    format!(
        "[/Script/EngineSettings.GeneralProjectSettings]\n\
         ProjectID=00000000000000000000000000000000\n\
         ProjectName={name}\n\
         Description={description}\n\
         ProjectVersion=0.0.1\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Scene;

    fn scene_with_actors() -> Scene {
        let mut scene = Scene::default();
        scene.add_actor(ActorKind::Sun, Some("Imported".to_string()));
        scene.add_actor(ActorKind::Cube, Some("Imported".to_string()));
        scene
    }

    #[test]
    fn t3d_wraps_level_and_actors() {
        let text = scene_to_t3d(&scene_with_actors());
        assert!(text.starts_with("Begin Map\n"));
        assert!(text.trim_end().ends_with("End Map"));
        assert!(text.contains("Begin Actor Class=DirectionalLight"));
        assert!(text.contains("Begin Actor Class=StaticMeshActor"));
        assert!(text.contains("StaticMesh=/Engine/BasicShapes/Cube.Cube"));
        assert!(text.contains("End Actor"));
    }

    #[test]
    fn t3d_scales_metres_to_centimetres() {
        let mut scene = Scene::default();
        let id = scene.add_actor(ActorKind::Cube, None);
        if let Some(actor) = scene.find_mut(id) {
            actor.position = Vec3::new(1.0, 2.0, -3.0);
        }
        let text = scene_to_t3d(&scene);
        assert!(text.contains("Location=(X=100,Y=200,Z=-300)"), "{text}");
    }

    #[test]
    fn t3d_names_are_unique() {
        let mut scene = Scene::default();
        for _ in 0..3 {
            scene.add_actor(ActorKind::Cube, None);
        }
        let text = scene_to_t3d(&scene);
        assert_eq!(text.matches("Begin Actor Class=StaticMeshActor").count(), 3);
        assert!(text.contains("Name=StaticMeshActor_1"));
        assert!(text.contains("Name=StaticMeshActor_3"));
    }

    #[test]
    fn every_actor_kind_maps_to_a_class() {
        for kind in ActorKind::ALL {
            assert!(!unreal_class(kind).is_empty(), "{kind:?}");
        }
    }
}
