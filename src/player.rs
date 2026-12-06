//! Standalone Bevy game window launched by the editor's Play button.

use std::path::Path;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};

use crate::assets::MeshAsset;
use crate::project::Project;
use crate::scene::{ActorKind, Scene, UiWidgetKind};

#[derive(Resource)]
struct PlayData {
    scene: Scene,
    meshes: Vec<MeshAsset>,
}

pub fn run(path: &Path) -> Result<(), String> {
    let project = Project::open(path)?;
    let title = format!("rustreal — {} (Play)", project.name);
    let clear = project.scene.sky.top_color;
    let data = PlayData {
        scene: project.scene.clone(),
        meshes: project.meshes.clone(),
    };

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title, ..default() }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb_u8(clear[0], clear[1], clear[2])))
        .insert_resource(GlobalAmbientLight {
            color: Color::WHITE,
            brightness: 350.0,
            ..default()
        })
        .insert_resource(data)
        .add_systems(Startup, setup)
        .add_systems(Update, close_on_escape)
        .run();
    Ok(())
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    data: Res<PlayData>,
) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(8.0, 6.0, 12.0).looking_at(Vec3::new(0.0, 1.0, 0.0), Vec3::Y),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, -0.8, -0.9, 0.0)),
    ));

    for actor in &data.scene.actors {
        if !actor.visible {
            continue;
        }
        let translation = Vec3::new(actor.position.x, actor.position.y, actor.position.z);
        let rotation = Quat::from_rotation_y(actor.rotation.y.to_radians())
            * Quat::from_rotation_x(actor.rotation.x.to_radians())
            * Quat::from_rotation_z(actor.rotation.z.to_radians());
        let scale = Vec3::new(
            actor.scale.x.max(0.01),
            actor.scale.y.max(0.01),
            actor.scale.z.max(0.01),
        );
        let transform = Transform {
            translation,
            rotation,
            scale,
        };

        if actor.kind == ActorKind::SkyLight || actor.kind.is_sky() {
            continue;
        }
        if actor.kind.is_light() {
            let (intensity, range) = match actor.kind {
                ActorKind::DirectionalLight | ActorKind::Sun => (12_000.0, 0.0),
                ActorKind::SpotLight => (2_000_000.0, 40.0),
                _ => (1_200_000.0, 25.0),
            };
            if actor.kind.is_directional_light() {
                commands.spawn((
                    DirectionalLight {
                        illuminance: intensity,
                        shadow_maps_enabled: true,
                        ..default()
                    },
                    transform,
                ));
            } else {
                commands.spawn((
                    PointLight {
                        intensity,
                        range,
                        shadow_maps_enabled: true,
                        ..default()
                    },
                    transform,
                ));
            }
            continue;
        }
        if !actor.kind.has_mesh() {
            continue;
        }

        let mesh = data
            .meshes
            .iter()
            .find(|mesh| mesh.name == actor.mesh && mesh.is_ready())
            .map(|asset| mesh_handle(&mut meshes, asset))
            .unwrap_or_else(|| primitive_mesh(&mut meshes, actor.kind));

        let color = Color::srgb_u8(actor.color[0], actor.color[1], actor.color[2]);
        let material = materials.add(StandardMaterial {
            base_color: color,
            perceptual_roughness: 0.85,
            metallic: 0.0,
            ..default()
        });

        commands.spawn((Mesh3d(mesh), MeshMaterial3d(material), transform));
    }

    spawn_ui(&mut commands, &data.scene);
}

fn primitive_mesh(meshes: &mut Assets<Mesh>, kind: ActorKind) -> Handle<Mesh> {
    match kind {
        ActorKind::Sphere => meshes.add(Sphere::new(0.5)),
        ActorKind::Cone => meshes.add(Cone {
            radius: 0.5,
            height: 1.0,
        }),
        ActorKind::Cylinder => meshes.add(Cylinder::new(0.5, 1.0)),
        ActorKind::Torus => meshes.add(Torus::new(0.18, 0.35)),
        ActorKind::Character => meshes.add(Capsule3d::new(0.35, 1.0)),
        ActorKind::Plane => meshes.add(Cuboid::new(1.0, 0.05, 1.0)),
        _ => meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
    }
}

fn mesh_handle(meshes: &mut Assets<Mesh>, asset: &MeshAsset) -> Handle<Mesh> {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, asset.vertices.clone());
    if asset.normals.len() == asset.vertices.len() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, asset.normals.clone());
    }
    mesh.insert_indices(Indices::U32(asset.indices.clone()));
    meshes.add(mesh)
}

fn spawn_ui(commands: &mut Commands, scene: &Scene) {
    let canvas = scene.ui.size;
    for widget in &scene.ui.widgets {
        if !widget.visible {
            continue;
        }
        let left = percent(widget.position[0] / canvas[0].max(1.0) * 100.0);
        let top = percent(widget.position[1] / canvas[1].max(1.0) * 100.0);
        let width = percent(widget.size[0] / canvas[0].max(1.0) * 100.0);
        let height = percent(widget.size[1] / canvas[1].max(1.0) * 100.0);
        let mut entity = commands.spawn(Node {
            position_type: PositionType::Absolute,
            left,
            top,
            width,
            height,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        });

        if widget.kind != UiWidgetKind::Text {
            entity.insert(BackgroundColor(Color::srgba_u8(
                widget.color[0],
                widget.color[1],
                widget.color[2],
                widget.color[3],
            )));
        }
        if widget.kind == UiWidgetKind::Image {
            continue;
        }
        if !widget.text.is_empty() {
            let text_color = Color::srgba_u8(
                widget.text_color[0],
                widget.text_color[1],
                widget.text_color[2],
                widget.text_color[3],
            );
            entity.with_children(|parent| {
                parent.spawn((
                    Text::new(widget.text.clone()),
                    TextFont {
                        font_size: FontSize::Px(widget.font_size.max(6.0)),
                        ..default()
                    },
                    TextColor(text_color),
                ));
            });
        }
    }
}

fn close_on_escape(keys: Res<ButtonInput<KeyCode>>, mut commands: Commands) {
    if keys.just_pressed(KeyCode::Escape) {
        commands.write_message(AppExit::Success);
    }
}
