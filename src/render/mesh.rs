use bytemuck::{Pod, Zeroable};
use glam::{EulerRot, Mat4, Quat, Vec3};

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct InstanceRaw {
    pub model: [[f32; 4]; 4],
    pub base_color_alpha: [f32; 4],
    pub emissive_rgb_str: [f32; 4],
    pub material_params: [f32; 4], // roughness, metallic, pattern_mode, unlit_flag
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum MeshKind {
    Box = 0,
    Cylinder = 1,
    Cone = 2,
    Fuselage = 3,
    SweptWing = 4,
    TailFin = 5,
    Dome = 6,
}

pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
}

pub fn make_transform(pos: Vec3, yaw_deg: f32, pitch_deg: f32, bank_deg: f32, scale: Vec3) -> Mat4 {
    // Heading 0 = North (-Z), +90 = East (+X), so yaw around Y is -yaw_deg
    let q = Quat::from_euler(
        EulerRot::YXZ,
        (-yaw_deg).to_radians(),
        pitch_deg.to_radians(),
        (-bank_deg).to_radians(),
    );
    Mat4::from_scale_rotation_translation(scale, q, pos)
}

pub fn inst(
    model: Mat4,
    rgb: [f32; 3],
    alpha: f32,
    emissive: [f32; 3],
    emissive_str: f32,
    roughness: f32,
    metallic: f32,
    pattern_mode: f32,
    unlit: bool,
) -> InstanceRaw {
    InstanceRaw {
        model: model.to_cols_array_2d(),
        base_color_alpha: [rgb[0], rgb[1], rgb[2], alpha],
        emissive_rgb_str: [emissive[0], emissive[1], emissive[2], emissive_str],
        material_params: [roughness, metallic, pattern_mode, if unlit { 1.0 } else { 0.0 }],
    }
}

pub fn build_unit_box() -> MeshData {
    let faces = [
        // +Z
        ([0.0, 0.0, 1.0], [[-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]]),
        // -Z
        ([0.0, 0.0, -1.0], [[0.5, -0.5, -0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5]]),
        // +X
        ([1.0, 0.0, 0.0], [[0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [0.5, 0.5, 0.5]]),
        // -X
        ([-1.0, 0.0, 0.0], [[-0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5], [-0.5, 0.5, -0.5]]),
        // +Y
        ([0.0, 1.0, 0.0], [[-0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5]]),
        // -Y
        ([0.0, -1.0, 0.0], [[-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, 0.5]]),
    ];
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (n, pts) in faces {
        let base = vertices.len() as u16;
        for p in pts {
            vertices.push(Vertex { pos: p, normal: n });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    MeshData { vertices, indices }
}

pub fn build_cylinder(segs: u16) -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let (x0, z0) = (a0.cos() * 0.5, a0.sin() * 0.5);
        let (x1, z1) = (a1.cos() * 0.5, a1.sin() * 0.5);
        let n0 = [a0.cos(), 0.0, a0.sin()];
        let n1 = [a1.cos(), 0.0, a1.sin()];
        let base = vertices.len() as u16;
        vertices.push(Vertex { pos: [x0, -0.5, z0], normal: n0 });
        vertices.push(Vertex { pos: [x1, -0.5, z1], normal: n1 });
        vertices.push(Vertex { pos: [x1, 0.5, z1], normal: n1 });
        vertices.push(Vertex { pos: [x0, 0.5, z0], normal: n0 });
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    // Caps
    let top_c = vertices.len() as u16;
    vertices.push(Vertex { pos: [0.0, 0.5, 0.0], normal: [0.0, 1.0, 0.0] });
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let v0 = vertices.len() as u16;
        vertices.push(Vertex { pos: [a0.cos() * 0.5, 0.5, a0.sin() * 0.5], normal: [0.0, 1.0, 0.0] });
        vertices.push(Vertex { pos: [a1.cos() * 0.5, 0.5, a1.sin() * 0.5], normal: [0.0, 1.0, 0.0] });
        indices.extend_from_slice(&[top_c, v0 + 1, v0]);
    }
    let bot_c = vertices.len() as u16;
    vertices.push(Vertex { pos: [0.0, -0.5, 0.0], normal: [0.0, -1.0, 0.0] });
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let v0 = vertices.len() as u16;
        vertices.push(Vertex { pos: [a0.cos() * 0.5, -0.5, a0.sin() * 0.5], normal: [0.0, -1.0, 0.0] });
        vertices.push(Vertex { pos: [a1.cos() * 0.5, -0.5, a1.sin() * 0.5], normal: [0.0, -1.0, 0.0] });
        indices.extend_from_slice(&[bot_c, v0, v0 + 1]);
    }
    MeshData { vertices, indices }
}

pub fn build_cone(segs: u16) -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let mid = (a0 + a1) * 0.5;
        let n = Vec3::new(mid.cos(), 0.45, mid.sin()).normalize().to_array();
        let base = vertices.len() as u16;
        vertices.push(Vertex { pos: [a0.cos() * 0.5, -0.5, a0.sin() * 0.5], normal: n });
        vertices.push(Vertex { pos: [a1.cos() * 0.5, -0.5, a1.sin() * 0.5], normal: n });
        vertices.push(Vertex { pos: [0.0, 0.5, 0.0], normal: n });
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    MeshData { vertices, indices }
}

/// Tapered aircraft fuselage aligned along -Z (nose) to +Z (tail)
pub fn build_fuselage() -> MeshData {
    let segs = 12u16;
    // (z, radius_x, radius_y)
    let rings: &[(f32, f32, f32)] = &[
        (-0.50, 0.03, 0.03),
        (-0.43, 0.30, 0.28),
        (-0.30, 0.48, 0.48),
        (0.18, 0.48, 0.48),
        (0.38, 0.28, 0.30),
        (0.50, 0.08, 0.12),
    ];
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in 0..rings.len() - 1 {
        let (z0, rx0, ry0) = rings[r];
        let (z1, rx1, ry1) = rings[r + 1];
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            let n0 = Vec3::new(a0.cos(), a0.sin(), 0.0).normalize().to_array();
            let n1 = Vec3::new(a1.cos(), a1.sin(), 0.0).normalize().to_array();
            let base = vertices.len() as u16;
            vertices.push(Vertex { pos: [a0.cos() * rx0, a0.sin() * ry0, z0], normal: n0 });
            vertices.push(Vertex { pos: [a1.cos() * rx0, a1.sin() * ry0, z0], normal: n1 });
            vertices.push(Vertex { pos: [a1.cos() * rx1, a1.sin() * ry1, z1], normal: n1 });
            vertices.push(Vertex { pos: [a0.cos() * rx1, a0.sin() * ry1, z1], normal: n0 });
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    MeshData { vertices, indices }
}

/// Swept wing slab (span along X, swept back toward +Z)
pub fn build_swept_wing() -> MeshData {
    // Symmetric swept wing pair from x = -0.5..+0.5
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let quads = [
        // Left wing top
        ([0.0, 1.0, 0.0], [[0.0, 0.04, -0.22], [-0.5, 0.06, 0.14], [-0.5, 0.06, 0.28], [0.0, 0.04, 0.08]]),
        // Left wing bottom
        ([0.0, -1.0, 0.0], [[0.0, -0.04, 0.08], [-0.5, 0.02, 0.28], [-0.5, 0.02, 0.14], [0.0, -0.04, -0.22]]),
        // Right wing top
        ([0.0, 1.0, 0.0], [[0.0, 0.04, -0.22], [0.0, 0.04, 0.08], [0.5, 0.06, 0.28], [0.5, 0.06, 0.14]]),
        // Right wing bottom
        ([0.0, -1.0, 0.0], [[0.0, -0.04, 0.08], [0.0, -0.04, -0.22], [0.5, 0.02, 0.14], [0.5, 0.02, 0.28]]),
    ];
    for (n, pts) in quads {
        let base = vertices.len() as u16;
        for p in pts {
            vertices.push(Vertex { pos: p, normal: n });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    MeshData { vertices, indices }
}

/// Vertical swept tailfin
pub fn build_tailfin() -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let sides = [
        ([1.0, 0.0, 0.0], [[0.04, 0.0, -0.25], [0.04, 0.0, 0.35], [0.02, 1.0, 0.50], [0.02, 1.0, 0.16]]),
        ([-1.0, 0.0, 0.0], [[-0.04, 0.0, 0.35], [-0.04, 0.0, -0.25], [-0.02, 1.0, 0.16], [-0.02, 1.0, 0.50]]),
    ];
    for (n, pts) in sides {
        let base = vertices.len() as u16;
        for p in pts {
            vertices.push(Vertex { pos: p, normal: n });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    MeshData { vertices, indices }
}

/// Hemisphere / Dome for LAX Theme Building, Lotus T2, globes
pub fn build_dome() -> MeshData {
    let segs = 12u16;
    let rings = 6u16;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in 0..rings {
        let phi0 = (r as f32 / rings as f32) * std::f32::consts::FRAC_PI_2;
        let phi1 = ((r + 1) as f32 / rings as f32) * std::f32::consts::FRAC_PI_2;
        for s in 0..segs {
            let th0 = (s as f32 / segs as f32) * std::f32::consts::TAU;
            let th1 = ((s + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            let p = |phi: f32, th: f32| -> ([f32; 3], [f32; 3]) {
                let x = phi.cos() * th.cos() * 0.5;
                let y = phi.sin() * 0.5;
                let z = phi.cos() * th.sin() * 0.5;
                let n = Vec3::new(x, y, z).normalize().to_array();
                ([x, y, z], n)
            };
            let (p00, n00) = p(phi0, th0);
            let (p10, n10) = p(phi0, th1);
            let (p11, n11) = p(phi1, th1);
            let (p01, n01) = p(phi1, th0);
            let base = vertices.len() as u16;
            vertices.push(Vertex { pos: p00, normal: n00 });
            vertices.push(Vertex { pos: p10, normal: n10 });
            vertices.push(Vertex { pos: p11, normal: n11 });
            vertices.push(Vertex { pos: p01, normal: n01 });
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    MeshData { vertices, indices }
}
