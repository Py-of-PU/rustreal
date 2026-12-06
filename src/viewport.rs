use std::collections::HashMap;

use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};
use rapier3d::glamx::{EulerRot, Mat4, Vec3 as GVec3};
use rapier3d::prelude::*;

use crate::assets::MeshAsset;
use crate::icons::IconSet;
use crate::scene::{Actor, ActorKind, Scene, SkySettings, Vec3};
use crate::shader::{Program, ShadeCtx, V3};
use crate::theme;

/// Free-fly editor camera modeled after Godot: right mouse looks, WASD/QE fly,
/// the wheel changes fly speed, and velocity is damped so the camera glides a
/// little after the keys are released. The camera is not clamped to the scene,
/// so it can travel across the entire map.
pub struct EditorCamera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    velocity: Vec3,
    pub speed: f32,
    pub fov: f32,
    orbit_distance: f32,
}

impl Default for EditorCamera {
    fn default() -> Self {
        Self {
            position: Vec3::new(-8.0, 7.0, -12.0),
            yaw: 0.72,
            pitch: -0.32,
            velocity: Vec3::zero(),
            speed: 12.0,
            fov: 55.0,
            orbit_distance: 10.0,
        }
    }
}

impl EditorCamera {
    pub fn eye(&self) -> Vec3 {
        self.position
    }

    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(sy * cp, sp, cy * cp)
    }

    pub fn right(&self) -> Vec3 {
        // Screen-space right for a right-handed look_at with Y up:
        // right = forward × up. For forward = +Z this is -X.
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(-cy, 0.0, sy)
    }

    pub fn look_delta(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.003;
        self.pitch = (self.pitch - dy * 0.003).clamp(-1.52, 1.52);
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        let target = self.position + self.forward() * self.orbit_distance;
        self.yaw -= dx * 0.006;
        self.pitch = (self.pitch + dy * 0.006).clamp(-1.45, 1.45);
        self.position = target - self.forward() * self.orbit_distance;
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        let k = self.orbit_distance * 0.0018;
        let right = self.right();
        self.position.x += right.x * dx * k;
        self.position.y -= dy * k;
        self.position.z += right.z * dx * k;
    }

    /// Wheel zoom for the orbit mode; fly speed is handled separately.
    pub fn zoom(&mut self, delta: f32) {
        let target = self.position + self.forward() * self.orbit_distance;
        self.orbit_distance = (self.orbit_distance * (1.0 - delta * 0.0015)).clamp(0.5, 500.0);
        self.position = target - self.forward() * self.orbit_distance;
    }

    /// Godot-style wheel speed control for the fly camera.
    pub fn adjust_speed(&mut self, delta: f32) {
        self.speed = (self.speed * (1.0 + delta * 0.0015)).clamp(0.5, 400.0);
    }

    pub fn focus_on(&mut self, target: Vec3) {
        self.orbit_distance = 7.0;
        self.position = target - self.forward() * self.orbit_distance;
        self.velocity = Vec3::zero();
    }

    pub fn update(&mut self, ui: &egui::Ui, dt: f32, fly: bool) -> bool {
        let mut moved = false;

        if fly {
            let (look, right) = (self.forward(), self.right());
            let mut direction = Vec3::zero();
            ui.input(|input| {
                for (key, axis) in [
                    (egui::Key::W, look),
                    (egui::Key::S, Vec3::new(-look.x, -look.y, -look.z)),
                    (egui::Key::D, right),
                    (egui::Key::A, Vec3::new(-right.x, 0.0, -right.z)),
                    (egui::Key::E, Vec3::new(0.0, 1.0, 0.0)),
                    (egui::Key::Q, Vec3::new(0.0, -1.0, 0.0)),
                    (egui::Key::Space, Vec3::new(0.0, 1.0, 0.0)),
                ] {
                    if input.key_down(key) {
                        direction.x += axis.x;
                        direction.y += axis.y;
                        direction.z += axis.z;
                    }
                }
            });
            let len =
                (direction.x * direction.x + direction.y * direction.y + direction.z * direction.z)
                    .sqrt();
            if len > 0.0 {
                direction = Vec3::new(direction.x / len, direction.y / len, direction.z / len);
            }
            let boost = ui.input(|input| if input.modifiers.shift { 3.0 } else { 1.0 });
            let target = Vec3::new(
                direction.x * self.speed * boost,
                direction.y * self.speed * boost,
                direction.z * self.speed * boost,
            );
            let factor = 1.0 - (-dt * 9.0).exp();
            self.velocity = self.velocity.lerp(target, factor);
            if self.velocity.x.abs() + self.velocity.y.abs() + self.velocity.z.abs() > 0.002 {
                self.position.x += self.velocity.x * dt;
                self.position.y += self.velocity.y * dt;
                self.position.z += self.velocity.z * dt;
                moved = true;
            }
        } else {
            // Damped stop: the camera keeps drifting briefly after flying.
            let factor = 1.0 - (-dt * 7.0).exp();
            self.velocity = self.velocity.lerp(Vec3::zero(), factor);
            if self.velocity.x.abs() + self.velocity.y.abs() + self.velocity.z.abs() > 0.01 {
                self.position.x += self.velocity.x * dt;
                self.position.y += self.velocity.y * dt;
                self.position.z += self.velocity.z * dt;
                moved = true;
            }
        }
        moved
    }
}

#[derive(Default, Clone)]
pub struct ViewportStats {
    pub triangles: usize,
    pub cam_pos: Vec3,
}

#[allow(dead_code)]
pub struct PlaySim {
    world: PhysicsWorld,
    handles: Vec<(u64, RigidBodyHandle)>,
    initial: HashMap<u64, (Vec3, Vec3)>,
    accumulator: f32,
    pub time: f32,
}

impl PlaySim {
    pub fn start(scene: &Scene) -> Self {
        let mut world = PhysicsWorld::new();
        let mut handles = Vec::new();
        let mut initial = HashMap::new();

        for actor in &scene.actors {
            if !actor.kind.has_mesh() {
                continue;
            }
            initial.insert(actor.id, (actor.position, actor.rotation));
            let builder = if actor.dynamic_body {
                RigidBodyBuilder::dynamic()
            } else {
                RigidBodyBuilder::fixed()
            }
            .pose(Pose3::from_parts(
                actor.position.to_glam(),
                actor.rotation_quat(),
            ));

            let (sx, sy, sz) = (
                actor.scale.x.abs().max(0.05),
                actor.scale.y.abs().max(0.05),
                actor.scale.z.abs().max(0.05),
            );
            let collider = match actor.kind {
                ActorKind::Sphere => ColliderBuilder::ball(sx.min(sy).min(sz) * 0.5),
                ActorKind::Cone => ColliderBuilder::cone(sy * 0.5, sx * 0.5),
                ActorKind::Character => {
                    ColliderBuilder::capsule_y((sy * 0.5 - sx * 0.35).max(0.05), sx * 0.35)
                }
                _ => ColliderBuilder::cuboid(sx * 0.5, sy * 0.5, sz * 0.5),
            }
            .friction(0.75)
            .restitution(if actor.kind == ActorKind::Sphere {
                0.35
            } else {
                0.0
            });

            let (handle, _) = world.insert(builder, collider);
            handles.push((actor.id, handle));
        }

        Self {
            world,
            handles,
            initial,
            accumulator: 0.0,
            time: 0.0,
        }
    }

    pub fn step(&mut self, scene: &mut Scene, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        self.accumulator += dt;
        let fixed = 1.0 / 60.0;
        let mut steps = 0;
        while self.accumulator >= fixed && steps < 4 {
            self.world.step();
            self.accumulator -= fixed;
            self.time += fixed;
            steps += 1;
        }
        for (id, handle) in &self.handles {
            if let Some(body) = self.world.bodies.get(*handle) {
                let position = body.translation();
                let rotation = body.rotation();
                if let Some(actor) = scene.find_mut(*id) {
                    actor.position = Vec3::from_glam(position);
                    let (yaw, pitch, roll) = rotation.to_euler(EulerRot::YXZ);
                    actor.rotation =
                        Vec3::new(pitch.to_degrees(), yaw.to_degrees(), roll.to_degrees());
                }
            }
        }
    }

    pub fn restore(&self, scene: &mut Scene) {
        for (id, (position, rotation)) in &self.initial {
            if let Some(actor) = scene.find_mut(*id) {
                actor.position = *position;
                actor.rotation = *rotation;
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Marquee {
    pub start: Pos2,
    pub current: Pos2,
    pub additive: bool,
}

pub struct ViewportState {
    pub camera: EditorCamera,
    pub sim: Option<PlaySim>,
    pub stats: ViewportStats,
    pub show_grid: bool,
    pub show_icons: bool,
    pub marquee: Option<Marquee>,
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            camera: EditorCamera::default(),
            sim: None,
            stats: ViewportStats::default(),
            show_grid: true,
            show_icons: true,
            marquee: None,
        }
    }
}

struct Projector {
    vp: Mat4,
    rect: Rect,
}

impl Projector {
    #[allow(deprecated)]
    fn new(camera: &EditorCamera, rect: Rect) -> Self {
        let eye = camera.eye().to_glam();
        let target = (camera.eye() + camera.forward()).to_glam();
        let view = Mat4::look_at_rh(eye, target, GVec3::Y);
        let aspect = (rect.width() / rect.height().max(1.0)).max(0.1);
        let proj = Mat4::perspective_rh(camera.fov.to_radians(), aspect, 0.05, 50_000.0);
        Self {
            vp: proj * view,
            rect,
        }
    }

    fn project(&self, p: Vec3) -> Option<(Pos2, f32)> {
        let clip = self.vp * p.to_glam().extend(1.0);
        if clip.w <= 0.001 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        let pos = Pos2::new(
            self.rect.left() + (ndc.x * 0.5 + 0.5) * self.rect.width(),
            self.rect.top() + (0.5 - ndc.y * 0.5) * self.rect.height(),
        );
        Some((pos, clip.w))
    }
}

fn model_matrix(actor: &Actor) -> Mat4 {
    Mat4::from_scale_rotation_translation(
        actor.scale.to_glam(),
        actor.rotation_quat(),
        actor.position.to_glam(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LightKind {
    Directional,
    Point,
    Spot,
}

#[derive(Clone, Copy)]
struct ShadeLight {
    position: GVec3,
    /// Direction the light travels; shading uses `-travel`.
    travel: GVec3,
    color: GVec3,
    intensity: f32,
    range: f32,
    kind: LightKind,
}

struct Lighting {
    lights: Vec<ShadeLight>,
    ambient: GVec3,
}

impl Lighting {
    /// Direction towards the primary light, used as `light_dir` for materials.
    fn key_direction(&self) -> GVec3 {
        for light in &self.lights {
            if light.kind == LightKind::Directional {
                let direction = -light.travel;
                if direction.length_squared() > 1e-6 {
                    return direction.normalize();
                }
            }
        }
        GVec3::Y
    }
}

fn gather_lighting(scene: &Scene) -> Lighting {
    let mut lights = Vec::new();
    let mut has_sun = false;
    for actor in &scene.actors {
        if !actor.visible || !actor.is_light() {
            continue;
        }
        let color = GVec3::new(
            actor.color[0] as f32 / 255.0,
            actor.color[1] as f32 / 255.0,
            actor.color[2] as f32 / 255.0,
        );
        let intensity = actor.intensity();
        match actor.kind {
            ActorKind::Sun | ActorKind::DirectionalLight => {
                has_sun = true;
                lights.push(ShadeLight {
                    position: GVec3::ZERO,
                    travel: actor.forward().to_glam().normalize_or_zero(),
                    color,
                    intensity,
                    range: 0.0,
                    kind: LightKind::Directional,
                });
            }
            ActorKind::SkyLight => lights.push(ShadeLight {
                position: GVec3::ZERO,
                travel: -GVec3::Y,
                color,
                intensity: intensity * 0.6,
                range: 0.0,
                kind: LightKind::Directional,
            }),
            ActorKind::SpotLight => lights.push(ShadeLight {
                position: actor.position.to_glam(),
                travel: actor.forward().to_glam().normalize_or_zero(),
                color,
                intensity,
                range: actor.range(),
                kind: LightKind::Spot,
            }),
            _ => lights.push(ShadeLight {
                position: actor.position.to_glam(),
                travel: GVec3::NEG_Y,
                color,
                intensity,
                range: actor.range(),
                kind: LightKind::Point,
            }),
        }
    }
    if !has_sun {
        let (travel, color, intensity) = scene.sun_light();
        lights.push(ShadeLight {
            position: GVec3::ZERO,
            travel: travel.to_glam().normalize_or_zero(),
            color: GVec3::new(
                color[0] as f32 / 255.0,
                color[1] as f32 / 255.0,
                color[2] as f32 / 255.0,
            ),
            intensity: intensity.max(0.0),
            range: 0.0,
            kind: LightKind::Directional,
        });
    }
    let ambient = scene.ambient_color();
    Lighting {
        lights,
        ambient: GVec3::new(ambient[0], ambient[1], ambient[2]) * 0.45,
    }
}

fn shade_surface(
    base: GVec3,
    normal: GVec3,
    centroid: GVec3,
    lighting: &Lighting,
    program: Option<&Program>,
    eye: GVec3,
    time: f32,
    budget: &mut usize,
) -> Color32 {
    let normal = normal.normalize_or_zero();
    let mut lit = lighting.ambient;
    for light in &lighting.lights {
        let (direction, attenuation, weight) = match light.kind {
            LightKind::Directional => (-light.travel, 1.0, 0.95),
            LightKind::Point => {
                let offset = light.position - centroid;
                let distance = offset.length().max(1e-3);
                let attenuation =
                    1.0 / (1.0 + (distance / light.range.max(0.1)).powi(2) * 4.0);
                (offset / distance, attenuation, 0.9)
            }
            LightKind::Spot => {
                let offset = light.position - centroid;
                let distance = offset.length().max(1e-3);
                let direction = offset / distance;
                let cone = direction.dot(-light.travel).clamp(0.0, 1.0);
                let falloff = ((cone - 0.55) / 0.45).clamp(0.0, 1.0);
                let attenuation =
                    1.0 / (1.0 + (distance / light.range.max(0.1)).powi(2) * 4.0);
                (direction, attenuation, 0.9 * falloff * falloff)
            }
        };
        // Two-sided diffuse: imported meshes do not always have usable winding.
        let diffuse = normal.dot(direction).abs().clamp(0.0, 1.0);
        lit += light.color * light.intensity * diffuse * attenuation * weight;
    }
    let lit = GVec3::new(lit.x.max(0.0), lit.y.max(0.0), lit.z.max(0.0));

    let color = if let Some(program) = program {
        if *budget == 0 {
            base * lit
        } else {
            *budget -= 1;
            let ctx = ShadeCtx {
                albedo: V3([base.x, base.y, base.z]),
                normal: V3([normal.x, normal.y, normal.z]),
                light_dir: v3(lighting.key_direction()),
                view_dir: v3((eye - centroid).normalize_or_zero()),
                sun_color: V3([lit.x, lit.y, lit.z]),
                ambient: V3([
                    lighting.ambient.x,
                    lighting.ambient.y,
                    lighting.ambient.z,
                ]),
                world_pos: V3([centroid.x, centroid.y, centroid.z]),
                time,
                rough: 0.6,
                metal: 0.0,
            };
            let value = program.eval(&ctx);
            GVec3::new(value.0[0], value.0[1], value.0[2])
        }
    } else {
        base * lit
    };
    let clamp = |value: f32| (value.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgb(clamp(color.x), clamp(color.y), clamp(color.z))
}

fn v3(value: GVec3) -> V3 {
    V3([value.x, value.y, value.z])
}

fn shape_triangles(kind: ActorKind) -> Vec<([f32; 3], [f32; 3], [f32; 3])> {
    match kind {
        ActorKind::Cube | ActorKind::Plane | ActorKind::StaticMesh => cube_triangles(),
        ActorKind::Sphere => sphere_triangles(12, 8),
        ActorKind::Cone => cone_triangles(20),
        ActorKind::Cylinder => cylinder_triangles(20),
        ActorKind::Torus => torus_triangles(24, 10),
        ActorKind::Character => capsule_triangles(14, 10),
        _ => Vec::new(),
    }
}

fn cube_triangles() -> Vec<([f32; 3], [f32; 3], [f32; 3])> {
    let v = [
        [-0.5, -0.5, -0.5],
        [0.5, -0.5, -0.5],
        [0.5, 0.5, -0.5],
        [-0.5, 0.5, -0.5],
        [-0.5, -0.5, 0.5],
        [0.5, -0.5, 0.5],
        [0.5, 0.5, 0.5],
        [-0.5, 0.5, 0.5],
    ];
    let faces = [
        [0, 1, 2, 3],
        [5, 4, 7, 6],
        [4, 0, 3, 7],
        [1, 5, 6, 2],
        [3, 2, 6, 7],
        [4, 5, 1, 0],
    ];
    let mut tris = Vec::new();
    for face in faces {
        tris.push((v[face[0]], v[face[1]], v[face[2]]));
        tris.push((v[face[0]], v[face[2]], v[face[3]]));
    }
    tris
}

fn sphere_triangles(segments: usize, rings: usize) -> Vec<([f32; 3], [f32; 3], [f32; 3])> {
    let mut tris = Vec::new();
    let point = |ring: usize, seg: usize| -> [f32; 3] {
        let phi = std::f32::consts::PI * ring as f32 / rings as f32;
        let theta = std::f32::consts::TAU * seg as f32 / segments as f32;
        [
            0.5 * phi.sin() * theta.cos(),
            0.5 * phi.cos(),
            0.5 * phi.sin() * theta.sin(),
        ]
    };
    for ring in 0..rings {
        for seg in 0..segments {
            let a = point(ring, seg);
            let b = point(ring + 1, seg);
            let c = point(ring + 1, seg + 1);
            let d = point(ring, seg + 1);
            if ring + 1 < rings {
                tris.push((a, b, c));
            }
            if ring > 0 {
                tris.push((a, c, d));
            }
        }
    }
    tris
}

fn capsule_triangles(segments: usize, rings: usize) -> Vec<([f32; 3], [f32; 3], [f32; 3])> {
    let mut tris = Vec::new();
    let radius = 0.34f32;
    let half = 0.5f32;
    let cap = radius;
    let point = |ring: usize, seg: usize| -> [f32; 3] {
        let t = ring as f32 / rings as f32;
        let y = -half + 2.0 * half * t;
        let r = if y.abs() <= half - cap {
            radius
        } else {
            let d = (y.abs() - (half - cap)).min(cap);
            (radius * radius - d * d).max(0.0).sqrt()
        };
        let theta = std::f32::consts::TAU * seg as f32 / segments as f32;
        [r * theta.cos(), y, r * theta.sin()]
    };
    for ring in 0..rings {
        for seg in 0..segments {
            let a = point(ring, seg);
            let b = point(ring + 1, seg);
            let c = point(ring + 1, seg + 1);
            let d = point(ring, seg + 1);
            tris.push((a, b, c));
            tris.push((a, c, d));
        }
    }
    tris
}

fn cone_triangles(segments: usize) -> Vec<([f32; 3], [f32; 3], [f32; 3])> {
    let mut tris = Vec::new();
    let apex = [0.0, 0.5, 0.0];
    let base_y = -0.5;
    for i in 0..segments {
        let a0 = std::f32::consts::TAU * i as f32 / segments as f32;
        let a1 = std::f32::consts::TAU * (i + 1) as f32 / segments as f32;
        let p0 = [0.5 * a0.cos(), base_y, 0.5 * a0.sin()];
        let p1 = [0.5 * a1.cos(), base_y, 0.5 * a1.sin()];
        tris.push((apex, p0, p1));
        tris.push(([0.0, base_y, 0.0], p1, p0));
    }
    tris
}

fn cylinder_triangles(segments: usize) -> Vec<([f32; 3], [f32; 3], [f32; 3])> {
    let mut tris = Vec::new();
    let (top, bottom, radius) = (0.5f32, -0.5f32, 0.5f32);
    for i in 0..segments {
        let a0 = std::f32::consts::TAU * i as f32 / segments as f32;
        let a1 = std::f32::consts::TAU * (i + 1) as f32 / segments as f32;
        let b0 = [radius * a0.cos(), bottom, radius * a0.sin()];
        let b1 = [radius * a1.cos(), bottom, radius * a1.sin()];
        let t0 = [radius * a0.cos(), top, radius * a0.sin()];
        let t1 = [radius * a1.cos(), top, radius * a1.sin()];
        tris.push((b0, t0, t1));
        tris.push((b0, t1, b1));
        tris.push(([0.0, top, 0.0], t1, t0));
        tris.push(([0.0, bottom, 0.0], b0, b1));
    }
    tris
}

fn torus_triangles(segments: usize, sides: usize) -> Vec<([f32; 3], [f32; 3], [f32; 3])> {
    let mut tris = Vec::new();
    let (big, small) = (0.34f32, 0.15f32);
    let point = |ring: usize, side: usize| -> [f32; 3] {
        let u = std::f32::consts::TAU * ring as f32 / segments as f32;
        let v = std::f32::consts::TAU * side as f32 / sides as f32;
        [
            (big + small * v.cos()) * u.cos(),
            small * v.sin(),
            (big + small * v.cos()) * u.sin(),
        ]
    };
    for ring in 0..segments {
        for side in 0..sides {
            let a = point(ring, side);
            let b = point(ring + 1, side);
            let c = point(ring + 1, side + 1);
            let d = point(ring, side + 1);
            tris.push((a, b, c));
            tris.push((a, c, d));
        }
    }
    tris
}

pub struct ViewportOutput {
    pub clicked: Option<u64>,
    pub additive: bool,
    pub background_clicked: bool,
    pub background_additive: bool,
    pub marquee: Option<(Vec<u64>, bool)>,
}

pub fn draw(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut ViewportState,
    scene: &Scene,
    meshes: &[MeshAsset],
    selected: &[u64],
    icons: &IconSet,
    show_forward: bool,
) -> ViewportOutput {
    let response = ui.interact(
        rect,
        ui.scope_id().with("viewport_surface"),
        egui::Sense::click_and_drag(),
    );

    let additive =
        ui.input(|input| input.modifiers.shift || input.modifiers.alt || input.modifiers.command);
    let mut output = ViewportOutput {
        clicked: None,
        additive: false,
        background_clicked: false,
        background_additive: false,
        marquee: None,
    };

    let dt = ui.input(|input| input.stable_dt).clamp(0.0, 0.1);
    let rmb_down = ui.input(|input| input.pointer.button_down(egui::PointerButton::Secondary));
    let interaction = response.hovered() || response.dragged();
    if interaction
        && (rmb_down
            || response.dragged_by(egui::PointerButton::Middle)
            || (response.dragged_by(egui::PointerButton::Primary) && state.marquee.is_some()))
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::None);
    }

    if interaction {
        if response.dragged_by(egui::PointerButton::Secondary) {
            let delta = response.drag_delta();
            state.camera.look_delta(delta.x, delta.y);
        }
        if response.dragged_by(egui::PointerButton::Middle) {
            let delta = response.drag_delta();
            if ui.input(|input| input.modifiers.shift) {
                state.camera.pan(delta.x, delta.y);
            } else {
                state.camera.orbit(delta.x, delta.y);
            }
        }
        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll.abs() > 0.01 {
            if ui.input(|input| input.modifiers.alt) {
                state.camera.zoom(scroll);
            } else {
                state.camera.adjust_speed(scroll);
            }
        }
    }

    let flying = interaction && rmb_down && !ui.ctx().egui_wants_keyboard_input();
    if state.camera.update(ui, dt, flying) {
        ui.ctx().request_repaint();
    }

    if response.drag_started_by(egui::PointerButton::Primary) {
        if let Some(start) = ui.input(|input| input.pointer.press_origin()) {
            if rect.contains(start) && pick_actor(rect, &state.camera, scene, start).is_none() {
                state.marquee = Some(Marquee {
                    start,
                    current: start,
                    additive,
                });
            }
        }
    }
    if let Some(marquee) = &mut state.marquee {
        if let Some(pointer) = ui.input(|input| input.pointer.hover_pos()) {
            marquee.current = pointer;
            ui.ctx().request_repaint();
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            let selection_rect = Rect::from_two_pos(marquee.start, marquee.current);
            if selection_rect.width().abs() < 3.0 && selection_rect.height().abs() < 3.0 {
                output.background_clicked = true;
                output.background_additive = marquee.additive;
            } else {
                let projector = Projector::new(&state.camera, rect);
                let ids = scene
                    .actors
                    .iter()
                    .filter(|actor| {
                        projector
                            .project(actor.position)
                            .map(|(position, _)| selection_rect.contains(position))
                            .unwrap_or(false)
                    })
                    .map(|actor| actor.id)
                    .collect::<Vec<_>>();
                output.marquee = Some((ids, marquee.additive));
            }
            state.marquee = None;
        }
    }

    if response.clicked() {
        output.background_clicked = true;
        output.background_additive = additive;
        if let Some(pointer) = response.interact_pointer_pos() {
            if let Some(id) = pick_actor(rect, &state.camera, scene, pointer) {
                output.clicked = Some(id);
                output.additive = additive;
                output.background_clicked = false;
            }
        }
    }

    let painter = ui.painter_at(rect);
    if scene.sky.enabled {
        draw_sky(&painter, rect, &scene.sky);
        let direction = scene.sun_direction();
        let (_, color, intensity) = scene.sun_light();
        draw_sun(&painter, rect, &state.camera, direction, color, intensity);
    } else {
        painter.rect_filled(rect, 0.0, theme::BG_VIEWPORT);
    }
    let projector = Projector::new(&state.camera, rect);

    if state.show_grid {
        draw_grid(&painter, rect, &projector, &state.camera);
    }

    let mut triangles: Vec<(f32, [Pos2; 3], Color32)> = Vec::new();
    let mut icons_to_draw: Vec<(Pos2, u64, &'static str, Color32)> = Vec::new();

    let lighting = gather_lighting(scene);
    let mut programs: HashMap<String, Option<Program>> = HashMap::new();
    for material in &scene.materials {
        programs.insert(material.name.clone(), material.compile().ok());
    }
    let eye = state.camera.eye().to_glam();
    let time = ui.input(|input| input.time) as f32;
    let mut shader_budget = 80_000usize;

    for actor in &scene.actors {
        if !actor.visible {
            continue;
        }
        let model = model_matrix(actor);
        let base = GVec3::new(
            actor.color[0] as f32 / 255.0,
            actor.color[1] as f32 / 255.0,
            actor.color[2] as f32 / 255.0,
        );
        let base_color = Color32::from_rgb(actor.color[0], actor.color[1], actor.color[2]);
        let program = programs.get(&actor.material).and_then(|program| program.as_ref());
        let imported = if actor.mesh.is_empty() {
            None
        } else {
            meshes
                .iter()
                .find(|mesh| mesh.name == actor.mesh && mesh.is_ready())
        };
        if let Some(mesh) = imported {
            let normal_matrix = Mat4::from_mat3(glam_mat3(model));
            for chunk in mesh.indices.chunks_exact(3).take(60_000) {
                let (ia, ib, ic) = (chunk[0] as usize, chunk[1] as usize, chunk[2] as usize);
                let (Some(va), Some(vb), Some(vc)) = (
                    mesh.vertices.get(ia),
                    mesh.vertices.get(ib),
                    mesh.vertices.get(ic),
                ) else {
                    continue;
                };
                let wa = model.transform_point3(GVec3::new(va[0], va[1], va[2]));
                let wb = model.transform_point3(GVec3::new(vb[0], vb[1], vb[2]));
                let wc = model.transform_point3(GVec3::new(vc[0], vc[1], vc[2]));
                let normal = normal_matrix
                    .transform_vector3((wb - wa).cross(wc - wa))
                    .normalize_or_zero();
                let centroid = (wa + wb + wc) / 3.0;
                let color = shade_surface(
                    base,
                    normal,
                    centroid,
                    &lighting,
                    program,
                    eye,
                    time,
                    &mut shader_budget,
                );
                let pa = projector.project(Vec3::new(wa.x, wa.y, wa.z));
                let pb = projector.project(Vec3::new(wb.x, wb.y, wb.z));
                let pc = projector.project(Vec3::new(wc.x, wc.y, wc.z));
                if let (Some(pa), Some(pb), Some(pc)) = (pa, pb, pc) {
                    let depth = (pa.1 + pb.1 + pc.1) / 3.0;
                    if pa.0.x.is_finite() && pb.0.x.is_finite() && pc.0.x.is_finite() {
                        triangles.push((depth, [pa.0, pb.0, pc.0], color));
                    }
                }
            }
        } else if actor.kind.has_mesh() {
            let normal_matrix = Mat4::from_mat3(glam_mat3(model));
            for (a, b, c) in shape_triangles(actor.kind) {
                let wa = model.transform_point3(GVec3::from(a));
                let wb = model.transform_point3(GVec3::from(b));
                let wc = model.transform_point3(GVec3::from(c));
                let normal =
                    (normal_matrix.transform_vector3((wb - wa).cross(wc - wa))).normalize_or_zero();
                let centroid = (wa + wb + wc) / 3.0;
                let color = shade_surface(
                    base,
                    normal,
                    centroid,
                    &lighting,
                    program,
                    eye,
                    time,
                    &mut shader_budget,
                );
                let pa = projector.project(Vec3::new(wa.x, wa.y, wa.z));
                let pb = projector.project(Vec3::new(wb.x, wb.y, wb.z));
                let pc = projector.project(Vec3::new(wc.x, wc.y, wc.z));
                if let (Some(pa), Some(pb), Some(pc)) = (pa, pb, pc) {
                    let depth = (pa.1 + pb.1 + pc.1) / 3.0;
                    if pa.0.x.is_finite() && pb.0.x.is_finite() && pc.0.x.is_finite() {
                        triangles.push((depth, [pa.0, pb.0, pc.0], color));
                    }
                }
            }
        }
        if state.show_icons && !actor.kind.has_mesh() && !actor.kind.is_camera() {
            if let Some((pos, _)) = projector.project(actor.position) {
                icons_to_draw.push((pos, actor.id, actor.kind.icon(), base_color));
            }
        }
        if let Some((pos, _)) = projector.project(actor.position) {
            if actor.kind.is_light() {
                draw_light_gizmo(&painter, pos, base_color);
            } else if actor.kind.is_camera() {
                draw_camera_gizmo(&painter, pos, Color32::from_rgb(0xB8, 0xB8, 0xC4));
            }
        }
    }

    triangles.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    state.stats.triangles = triangles.len();
    for (_, points, color) in &triangles {
        painter.add(egui::Shape::convex_polygon(
            points.to_vec(),
            *color,
            Stroke::NONE,
        ));
    }

    for (pos, id, icon, tint) in icons_to_draw {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_center_size(pos, Vec2::splat(26.0)))
                .layout(egui::Layout::centered_and_justified(
                    egui::Direction::TopDown,
                )),
        );
        icons.show(
            &mut child,
            icon,
            24.0,
            if selected.contains(&id) {
                Color32::WHITE
            } else {
                tint
            },
        );
        draw_selection_ring(
            &painter,
            pos,
            16.0,
            if selected.contains(&id) {
                theme::ACCENT
            } else {
                tint
            },
        );
    }

    for id in selected {
        if let Some(actor) = scene.find(*id) {
            draw_selection_box(&painter, &projector, actor);
        }
    }

    if show_forward {
        let targets: Vec<&Actor> = if selected.is_empty() {
            scene
                .actors
                .iter()
                .filter(|actor| actor.visible)
                .collect()
        } else {
            selected.iter().filter_map(|id| scene.find(*id)).collect()
        };
        for actor in targets {
            draw_forward_arrow(&painter, &projector, actor);
        }
    }

    if let Some(marquee) = &state.marquee {
        let selection_rect = Rect::from_two_pos(marquee.start, marquee.current);
        painter.rect_filled(selection_rect, 0.0, Color32::from_white_alpha(16));
        painter.rect_stroke(
            selection_rect,
            0.0,
            Stroke::new(1.5, Color32::WHITE),
            egui::StrokeKind::Inside,
        );
    }

    draw_axis_gizmo(&painter, rect, &state.camera);
    state.stats.cam_pos = state.camera.eye();

    output
}

pub fn pick_actor(rect: Rect, camera: &EditorCamera, scene: &Scene, pointer: Pos2) -> Option<u64> {
    let projector = Projector::new(camera, rect);
    let mut best: Option<(f32, u64)> = None;
    for actor in &scene.actors {
        if let Some((pos, depth)) = projector.project(actor.position) {
            let distance = pos.distance(pointer);
            if distance < 28.0 && best.map(|(d, _)| depth < d).unwrap_or(true) {
                best = Some((depth, actor.id));
            }
        }
    }
    best.map(|(_, id)| id)
}

fn draw_sky(painter: &Painter, rect: Rect, sky: &SkySettings) {
    let top = Color32::from_rgb(sky.top_color[0], sky.top_color[1], sky.top_color[2]);
    let horizon = Color32::from_rgb(
        sky.horizon_color[0],
        sky.horizon_color[1],
        sky.horizon_color[2],
    );
    let ground = Color32::from_rgb(
        sky.ground_color[0],
        sky.ground_color[1],
        sky.ground_color[2],
    );
    let horizon_y = rect.top() + rect.height() * 0.55;
    paint_gradient(
        painter,
        Rect::from_min_max(rect.min, egui::pos2(rect.max.x, horizon_y)),
        top,
        horizon,
    );
    paint_gradient(
        painter,
        Rect::from_min_max(egui::pos2(rect.min.x, horizon_y), rect.max),
        horizon,
        ground,
    );
}

fn paint_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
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

fn draw_sun(
    painter: &Painter,
    rect: Rect,
    camera: &EditorCamera,
    direction: Vec3,
    color: [u8; 3],
    intensity: f32,
) {
    let length =
        (direction.x * direction.x + direction.y * direction.y + direction.z * direction.z)
            .sqrt()
            .max(0.001);
    let point = Vec3::new(
        camera.eye().x + direction.x / length * 200.0,
        camera.eye().y + direction.y / length * 200.0,
        camera.eye().z + direction.z / length * 200.0,
    );
    let projector = Projector::new(camera, rect);
    if let Some((pos, _)) = projector.project(point) {
        if rect.contains(pos) {
            let boost = (intensity / 1.0).clamp(0.0, 2.0);
            let color = Color32::from_rgb(color[0], color[1], color[2]);
            painter.circle_filled(pos, 42.0, color.gamma_multiply(0.18 * boost));
            painter.circle_filled(pos, 22.0, color.gamma_multiply(0.45 * boost));
            painter.circle_filled(pos, 10.0, color);
        }
    }
}

fn glam_mat3(m: Mat4) -> rapier3d::glamx::Mat3 {
    let cols = m.to_cols_array();
    rapier3d::glamx::Mat3::from_cols_array(&[
        cols[0], cols[1], cols[2], cols[4], cols[5], cols[6], cols[8], cols[9], cols[10],
    ])
}

/// Infinite ground grid. The spacing follows the camera altitude so the grid
/// stays readable from any distance, the grid is re-centred on the camera every
/// frame and lines fade out before they pile up on the horizon.
fn draw_grid(painter: &Painter, rect: Rect, projector: &Projector, camera: &EditorCamera) {
    let eye = camera.eye();
    let height = eye.y.abs().max(0.6);

    // Pick a 1-2-5 spacing close to 0.45 × camera height.
    let target = (height * 0.45).clamp(0.1, 100_000.0);
    let power = 10f32.powf(target.log10().floor());
    let mantissa = target / power;
    let minor = if mantissa <= 1.0 {
        1.0
    } else if mantissa <= 2.0 {
        2.0
    } else if mantissa <= 5.0 {
        5.0
    } else {
        10.0
    } * power;
    let minor = minor.max(0.05);
    let major = minor * 10.0;

    let cells = 40i32;
    let radius = cells as f32 * minor;
    let segments = 16usize;
    let fade_start = radius * 0.15;

    let alpha_at = |point: GVec3, max_alpha: f32| -> f32 {
        let distance = (point - eye.to_glam()).length();
        let t = ((distance - fade_start) / (radius - fade_start)).clamp(0.0, 1.0);
        (1.0 - t).powf(1.7) * max_alpha
    };

    let minor_color = Color32::from_rgb(0x26, 0x26, 0x2E);
    let major_color = Color32::from_rgb(0x33, 0x33, 0x3C);

    let base_x = (eye.x / minor).floor() * minor;
    let base_z = (eye.z / minor).floor() * minor;

    for line in -cells..=cells {
        let offset = line as f32 * minor;
        let z = base_z + offset;
        let x = base_x + offset;
        let z_major = ((z / major).round() * major - z).abs() < minor * 0.01;
        let x_major = ((x / major).round() * major - x).abs() < minor * 0.01;

        // Lines parallel to X (constant Z).
        let is_major = z_major;
        let color = if is_major { major_color } else { minor_color };
        let width = if is_major { 1.3 } else { 1.0 };
        let alpha = if is_major { 0.9 } else { 0.65 };
        let mut previous: Option<Pos2> = None;
        for step in 0..=segments {
            let t = step as f32 / segments as f32;
            let world_x = eye.x - radius + radius * 2.0 * t;
            let point = GVec3::new(world_x, 0.0, z);
            let projected = projector.project(Vec3::new(point.x, point.y, point.z));
            if let (Some(previous), Some(current)) = (previous, projected.map(|p| p.0)) {
                let fade = alpha_at(point, alpha);
                if fade > 0.02 && previous.distance(current) > 1.2 {
                    painter.line_segment(
                        [previous, current],
                        Stroke::new(width, color.linear_multiply(fade)),
                    );
                }
            }
            previous = projected.map(|p| p.0);
        }

        // Lines parallel to Z (constant X).
        let is_major = x_major;
        let color = if is_major { major_color } else { minor_color };
        let width = if is_major { 1.3 } else { 1.0 };
        let alpha = if is_major { 0.9 } else { 0.65 };
        let mut previous: Option<Pos2> = None;
        for step in 0..=segments {
            let t = step as f32 / segments as f32;
            let world_z = eye.z - radius + radius * 2.0 * t;
            let point = GVec3::new(x, 0.0, world_z);
            let projected = projector.project(Vec3::new(point.x, point.y, point.z));
            if let (Some(previous), Some(current)) = (previous, projected.map(|p| p.0)) {
                let fade = alpha_at(point, alpha);
                if fade > 0.02 && previous.distance(current) > 1.2 {
                    painter.line_segment(
                        [previous, current],
                        Stroke::new(width, color.linear_multiply(fade)),
                    );
                }
            }
            previous = projected.map(|p| p.0);
        }
    }

    // World axes, drawn on top of the regular lines.
    for (axis, color) in [
        (GVec3::X, Color32::from_rgb(0xE0, 0x4A, 0x4A)),
        (GVec3::Z, Color32::from_rgb(0x4A, 0x7A, 0xE0)),
    ] {
        let mut previous: Option<Pos2> = None;
        for step in 0..=segments {
            let t = step as f32 / segments as f32;
            let along = -radius + radius * 2.0 * t;
            let point = GVec3::new(axis.x * along, 0.002, axis.z * along);
            let projected = projector.project(Vec3::new(point.x, point.y, point.z));
            if let (Some(previous), Some(current)) = (previous, projected.map(|p| p.0)) {
                let fade = alpha_at(point, 0.85);
                if fade > 0.02 {
                    painter.line_segment(
                        [previous, current],
                        Stroke::new(1.6, color.linear_multiply(fade)),
                    );
                }
            }
            previous = projected.map(|p| p.0);
        }
    }

    let _ = rect;
}

fn draw_selection_box(painter: &Painter, projector: &Projector, actor: &Actor) {
    let model = model_matrix(actor);
    let corners: Vec<Pos2> = [
        [-0.5, -0.5, -0.5],
        [0.5, -0.5, -0.5],
        [0.5, 0.5, -0.5],
        [-0.5, 0.5, -0.5],
        [-0.5, -0.5, 0.5],
        [0.5, -0.5, 0.5],
        [0.5, 0.5, 0.5],
        [-0.5, 0.5, 0.5],
    ]
    .iter()
    .filter_map(|corner| {
        let p = model.transform_point3(GVec3::from(*corner));
        projector
            .project(Vec3::new(p.x, p.y, p.z))
            .map(|(pos, _)| pos)
    })
    .collect();
    if corners.len() < 8 {
        return;
    }
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let stroke = Stroke::new(1.4, theme::ACCENT);
    for (a, b) in edges {
        painter.line_segment([corners[a], corners[b]], stroke);
    }
}

fn draw_selection_ring(painter: &Painter, pos: Pos2, radius: f32, color: Color32) {
    let rect = Rect::from_center_size(pos, Vec2::splat(radius * 2.0));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, color.gamma_multiply(0.7)),
        egui::StrokeKind::Outside,
    );
}

/// Shows where an actor points: a world-space arrow along its local forward
/// axis, the pitch line and the label. Drawn while `G` is held.
fn draw_forward_arrow(painter: &Painter, projector: &Projector, actor: &Actor) {
    let forward = actor.forward();
    if forward.x.abs() + forward.y.abs() + forward.z.abs() < 0.001 {
        return;
    }
    let scale = actor.scale.x.abs().max(actor.scale.y.abs()).max(actor.scale.z.abs());
    let length = (2.0 * scale).clamp(1.0, 8.0);
    let start = GVec3::new(
        actor.position.x,
        actor.position.y,
        actor.position.z,
    );
    let tip = start + forward.to_glam() * length;

    let Some((a, _)) = projector.project(Vec3::new(start.x, start.y, start.z)) else {
        return;
    };
    let Some((b, _)) = projector.project(Vec3::new(tip.x, tip.y, tip.z)) else {
        return;
    };
    let delta = b - a;
    if delta.length() < 2.0 {
        return;
    }
    let direction = delta.normalized();
    let normal = Vec2::new(-direction.y, direction.x);
    let color = if actor.kind.is_light() {
        Color32::from_rgb(0xFF, 0xD8, 0x6A)
    } else if actor.kind.is_camera() {
        Color32::from_rgb(0xA8, 0xD8, 0xFF)
    } else {
        Color32::from_rgb(0x5A, 0xD8, 0x8A)
    };

    painter.line_segment([a, b], Stroke::new(2.0, color));
    painter.add(egui::Shape::convex_polygon(
        vec![
            b,
            b - direction * 11.0 + normal * 5.5,
            b - direction * 11.0 - normal * 5.5,
        ],
        color,
        Stroke::NONE,
    ));
    painter.circle_filled(a, 3.0, color);
    painter.text(
        b + Vec2::new(6.0, 4.0),
        egui::Align2::LEFT_TOP,
        format!(
            "{}  yaw {:.0}°  pitch {:.0}°",
            actor.name, actor.rotation.y, actor.rotation.x
        ),
        egui::FontId::proportional(10.0),
        color,
    );
}

fn draw_light_gizmo(painter: &Painter, pos: Pos2, color: Color32) {
    for i in 0..8 {
        let angle = std::f32::consts::TAU * i as f32 / 8.0;
        let dir = Vec2::angled(angle);
        painter.line_segment([pos + dir * 8.0, pos + dir * 14.0], Stroke::new(1.2, color));
    }
    painter.circle_filled(pos, 4.5, color);
}

fn draw_camera_gizmo(painter: &Painter, pos: Pos2, color: Color32) {
    let rect = Rect::from_center_size(pos, Vec2::new(22.0, 14.0));
    painter.rect_stroke(rect, 2.0, Stroke::new(1.2, color), egui::StrokeKind::Middle);
    painter.line_segment(
        [pos + Vec2::new(0.0, 7.0), pos + Vec2::new(0.0, 18.0)],
        Stroke::new(1.2, color),
    );
}

fn draw_axis_gizmo(painter: &Painter, rect: Rect, camera: &EditorCamera) {
    let origin = Pos2::new(rect.left() + 34.0, rect.bottom() - 34.0);
    let forward = camera.forward();
    let right = camera.right();
    let up = Vec3::new(
        right.y * forward.z - right.z * forward.y,
        right.z * forward.x - right.x * forward.z,
        right.x * forward.y - right.y * forward.x,
    );
    let axes = [
        (
            Vec3::new(1.0, 0.0, 0.0),
            Color32::from_rgb(0xC8, 0x4A, 0x4A),
            "X",
        ),
        (
            Vec3::new(0.0, 1.0, 0.0),
            Color32::from_rgb(0x6A, 0xB8, 0x5A),
            "Y",
        ),
        (
            Vec3::new(0.0, 0.0, 1.0),
            Color32::from_rgb(0x4A, 0x8A, 0xD8),
            "Z",
        ),
    ];
    for (direction, color, label) in axes {
        let screen = Vec2::new(
            direction.x * right.x + direction.y * right.y + direction.z * right.z,
            -(direction.x * up.x + direction.y * up.y + direction.z * up.z),
        );
        let end = origin + screen * 26.0;
        painter.line_segment([origin, end], Stroke::new(1.6, color));
        painter.text(
            end,
            egui::Align2::LEFT_TOP,
            label,
            egui::FontId::proportional(9.0),
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_right_matches_right_handed_view() {
        let mut camera = EditorCamera::default();
        camera.yaw = 0.0;
        camera.pitch = 0.0;
        let right = camera.right();
        let forward = camera.forward();
        assert!(right.x < -0.99, "screen right should be -X at yaw 0");
        assert!(forward.z > 0.99);
        assert!((right.x * forward.x + right.y * forward.y + right.z * forward.z).abs() < 0.001);
    }

    #[test]
    fn cube_falls_onto_floor() {
        let mut scene = Scene::starter("Blank");
        let cube_id = scene
            .actors
            .iter()
            .find(|a| a.kind == ActorKind::Cube)
            .map(|a| a.id)
            .expect("template contains a cube");
        if let Some(cube) = scene.find_mut(cube_id) {
            cube.position = Vec3::new(0.0, 4.0, 0.0);
        }
        let start = scene.find(cube_id).unwrap().position.y;
        let mut sim = PlaySim::start(&scene);
        for _ in 0..180 {
            sim.step(&mut scene, 1.0 / 60.0);
        }
        let end = scene.find(cube_id).unwrap().position.y;
        assert!(end < start, "cube should fall: {start} -> {end}");
        assert!(end > -0.5, "cube should not fall through the floor: {end}");
    }

    #[test]
    fn stop_restores_transforms() {
        let mut scene = Scene::starter("Blank");
        let id = scene.actors[0].id;
        let initial = scene.actors[0].position;
        let sim = PlaySim::start(&scene);
        if let Some(actor) = scene.find_mut(id) {
            actor.position = Vec3::new(3.0, 8.0, 3.0);
        }
        sim.restore(&mut scene);
        assert_eq!(scene.find(id).unwrap().position, initial);
    }
}
