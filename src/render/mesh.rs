use bytemuck::{Pod, Zeroable};
use glam::{EulerRot, Mat4, Quat, Vec3};

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct InstanceRaw {
    pub model: [[f32; 4]; 4],
    pub base_color_alpha: [f32; 4],
    pub emissive_rgb_str: [f32; 4],
    pub material_params: [f32; 4], // roughness, metallic, pattern_mode, unlit_flag
    pub tex_params: [f32; 4],      // layer, uv_scale_u, uv_scale_v, tex_blend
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
    PitchedRoof = 7,
}

pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
}

pub fn make_transform(pos: Vec3, yaw_deg: f32, pitch_deg: f32, bank_deg: f32, scale: Vec3) -> Mat4 {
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
        tex_params: [0.0, 1.0, 1.0, 0.0],
    }
}

pub fn inst_tex(
    model: Mat4,
    rgb: [f32; 3],
    alpha: f32,
    emissive: [f32; 3],
    emissive_str: f32,
    roughness: f32,
    metallic: f32,
    pattern_mode: f32,
    unlit: bool,
    tex_layer: u32,
    uv_scale: [f32; 2],
    tex_blend: f32,
) -> InstanceRaw {
    InstanceRaw {
        model: model.to_cols_array_2d(),
        base_color_alpha: [rgb[0], rgb[1], rgb[2], alpha],
        emissive_rgb_str: [emissive[0], emissive[1], emissive[2], emissive_str],
        material_params: [roughness, metallic, pattern_mode, if unlit { 1.0 } else { 0.0 }],
        tex_params: [tex_layer as f32, uv_scale[0], uv_scale[1], tex_blend],
    }
}

pub fn build_unit_box() -> MeshData {
    let faces = [
        ([0.0, 0.0, 1.0], [[-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]]),
        ([0.0, 0.0, -1.0], [[0.5, -0.5, -0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5]]),
        ([1.0, 0.0, 0.0], [[0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [0.5, 0.5, 0.5]]),
        ([-1.0, 0.0, 0.0], [[-0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5], [-0.5, 0.5, -0.5]]),
        ([0.0, 1.0, 0.0], [[-0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5]]),
        ([0.0, -1.0, 0.0], [[-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, 0.5]]),
    ];
    let face_uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (n, pts) in faces {
        let base = vertices.len() as u16;
        for (i, p) in pts.into_iter().enumerate() {
            vertices.push(Vertex { pos: p, normal: n, uv: face_uvs[i] });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    MeshData { vertices, indices }
}

pub fn build_cylinder(segs: u16) -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for i in 0..segs {
        let u0 = i as f32 / segs as f32;
        let u1 = (i + 1) as f32 / segs as f32;
        let a0 = u0 * std::f32::consts::TAU;
        let a1 = u1 * std::f32::consts::TAU;
        let (x0, z0) = (a0.cos() * 0.5, a0.sin() * 0.5);
        let (x1, z1) = (a1.cos() * 0.5, a1.sin() * 0.5);
        let n0 = [a0.cos(), 0.0, a0.sin()];
        let n1 = [a1.cos(), 0.0, a1.sin()];
        let base = vertices.len() as u16;
        vertices.push(Vertex { pos: [x0, -0.5, z0], normal: n0, uv: [u0, 1.0] });
        vertices.push(Vertex { pos: [x1, -0.5, z1], normal: n1, uv: [u1, 1.0] });
        vertices.push(Vertex { pos: [x1, 0.5, z1], normal: n1, uv: [u1, 0.0] });
        vertices.push(Vertex { pos: [x0, 0.5, z0], normal: n0, uv: [u0, 0.0] });
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let top_c = vertices.len() as u16;
    vertices.push(Vertex { pos: [0.0, 0.5, 0.0], normal: [0.0, 1.0, 0.0], uv: [0.5, 0.5] });
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let v0 = vertices.len() as u16;
        vertices.push(Vertex { pos: [a0.cos() * 0.5, 0.5, a0.sin() * 0.5], normal: [0.0, 1.0, 0.0], uv: [0.5 + a0.cos() * 0.5, 0.5 + a0.sin() * 0.5] });
        vertices.push(Vertex { pos: [a1.cos() * 0.5, 0.5, a1.sin() * 0.5], normal: [0.0, 1.0, 0.0], uv: [0.5 + a1.cos() * 0.5, 0.5 + a1.sin() * 0.5] });
        indices.extend_from_slice(&[top_c, v0 + 1, v0]);
    }
    let bot_c = vertices.len() as u16;
    vertices.push(Vertex { pos: [0.0, -0.5, 0.0], normal: [0.0, -1.0, 0.0], uv: [0.5, 0.5] });
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let v0 = vertices.len() as u16;
        vertices.push(Vertex { pos: [a0.cos() * 0.5, -0.5, a0.sin() * 0.5], normal: [0.0, -1.0, 0.0], uv: [0.5 + a0.cos() * 0.5, 0.5 + a0.sin() * 0.5] });
        vertices.push(Vertex { pos: [a1.cos() * 0.5, -0.5, a1.sin() * 0.5], normal: [0.0, -1.0, 0.0], uv: [0.5 + a1.cos() * 0.5, 0.5 + a1.sin() * 0.5] });
        indices.extend_from_slice(&[bot_c, v0, v0 + 1]);
    }
    MeshData { vertices, indices }
}

pub fn build_cone(segs: u16) -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for i in 0..segs {
        let u0 = i as f32 / segs as f32;
        let u1 = (i + 1) as f32 / segs as f32;
        let a0 = u0 * std::f32::consts::TAU;
        let a1 = u1 * std::f32::consts::TAU;
        let mid = (a0 + a1) * 0.5;
        let n = Vec3::new(mid.cos(), 0.45, mid.sin()).normalize().to_array();
        let base = vertices.len() as u16;
        vertices.push(Vertex { pos: [a0.cos() * 0.5, -0.5, a0.sin() * 0.5], normal: n, uv: [u0, 1.0] });
        vertices.push(Vertex { pos: [a1.cos() * 0.5, -0.5, a1.sin() * 0.5], normal: n, uv: [u1, 1.0] });
        vertices.push(Vertex { pos: [0.0, 0.5, 0.0], normal: n, uv: [(u0 + u1) * 0.5, 0.0] });
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    MeshData { vertices, indices }
}

/// Tapered aircraft fuselage aligned along -Z (nose) to +Z (tail)
pub fn build_fuselage() -> MeshData {
    let segs = 12u16;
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
        let u0 = z0 + 0.5;
        let u1 = z1 + 0.5;
        for i in 0..segs {
            let v0 = i as f32 / segs as f32;
            let v1 = (i + 1) as f32 / segs as f32;
            let a0 = v0 * std::f32::consts::TAU;
            let a1 = v1 * std::f32::consts::TAU;
            let n0 = Vec3::new(a0.cos(), a0.sin(), 0.0).normalize().to_array();
            let n1 = Vec3::new(a1.cos(), a1.sin(), 0.0).normalize().to_array();
            let base = vertices.len() as u16;
            vertices.push(Vertex { pos: [a0.cos() * rx0, a0.sin() * ry0, z0], normal: n0, uv: [u0, v0] });
            vertices.push(Vertex { pos: [a1.cos() * rx0, a1.sin() * ry0, z0], normal: n1, uv: [u0, v1] });
            vertices.push(Vertex { pos: [a1.cos() * rx1, a1.sin() * ry1, z1], normal: n1, uv: [u1, v1] });
            vertices.push(Vertex { pos: [a0.cos() * rx1, a0.sin() * ry1, z1], normal: n0, uv: [u1, v0] });
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    MeshData { vertices, indices }
}

pub fn build_swept_wing() -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let quads = [
        ([0.0, 1.0, 0.0], [[0.0, 0.04, -0.22], [-0.5, 0.06, 0.14], [-0.5, 0.06, 0.28], [0.0, 0.04, 0.08]]),
        ([0.0, -1.0, 0.0], [[0.0, -0.04, 0.08], [-0.5, 0.02, 0.28], [-0.5, 0.02, 0.14], [0.0, -0.04, -0.22]]),
        ([0.0, 1.0, 0.0], [[0.0, 0.04, -0.22], [0.0, 0.04, 0.08], [0.5, 0.06, 0.28], [0.5, 0.06, 0.14]]),
        ([0.0, -1.0, 0.0], [[0.0, -0.04, 0.08], [0.0, -0.04, -0.22], [0.5, 0.02, 0.14], [0.5, 0.02, 0.28]]),
    ];
    let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    for (n, pts) in quads {
        let base = vertices.len() as u16;
        for (i, p) in pts.into_iter().enumerate() {
            vertices.push(Vertex { pos: p, normal: n, uv: uvs[i] });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    MeshData { vertices, indices }
}

pub fn build_tailfin() -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let sides = [
        ([1.0, 0.0, 0.0], [[0.04, 0.0, -0.25], [0.04, 0.0, 0.35], [0.02, 1.0, 0.50], [0.02, 1.0, 0.16]]),
        ([-1.0, 0.0, 0.0], [[-0.04, 0.0, 0.35], [-0.04, 0.0, -0.25], [-0.02, 1.0, 0.16], [-0.02, 1.0, 0.50]]),
    ];
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for (n, pts) in sides {
        let base = vertices.len() as u16;
        for (i, p) in pts.into_iter().enumerate() {
            vertices.push(Vertex { pos: p, normal: n, uv: uvs[i] });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    MeshData { vertices, indices }
}

pub fn build_dome() -> MeshData {
    let segs = 12u16;
    let rings = 6u16;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in 0..rings {
        let v0 = r as f32 / rings as f32;
        let v1 = (r + 1) as f32 / rings as f32;
        let phi0 = v0 * std::f32::consts::FRAC_PI_2;
        let phi1 = v1 * std::f32::consts::FRAC_PI_2;
        for s in 0..segs {
            let u0 = s as f32 / segs as f32;
            let u1 = (s + 1) as f32 / segs as f32;
            let th0 = u0 * std::f32::consts::TAU;
            let th1 = u1 * std::f32::consts::TAU;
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
            vertices.push(Vertex { pos: p00, normal: n00, uv: [u0, v0] });
            vertices.push(Vertex { pos: p10, normal: n10, uv: [u1, v0] });
            vertices.push(Vertex { pos: p11, normal: n11, uv: [u1, v1] });
            vertices.push(Vertex { pos: p01, normal: n01, uv: [u0, v1] });
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    MeshData { vertices, indices }
}

/// Triangular pitched gable roof (base -0.5..+0.5 in X/Z, peak at y=+0.5, eaves at y=-0.5)
pub fn build_pitched_roof() -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let slope_l = Vec3::new(-1.0, 1.0, 0.0).normalize().to_array();
    let slope_r = Vec3::new(1.0, 1.0, 0.0).normalize().to_array();
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

    // Left slope
    let b0 = vertices.len() as u16;
    for (i, p) in [[-0.55, -0.5, 0.55], [-0.55, -0.5, -0.55], [0.0, 0.5, -0.55], [0.0, 0.5, 0.55]].into_iter().enumerate() {
        vertices.push(Vertex { pos: p, normal: slope_l, uv: uvs[i] });
    }
    indices.extend_from_slice(&[b0, b0 + 1, b0 + 2, b0, b0 + 2, b0 + 3]);

    // Right slope
    let b1 = vertices.len() as u16;
    for (i, p) in [[0.55, -0.5, -0.55], [0.55, -0.5, 0.55], [0.0, 0.5, 0.55], [0.0, 0.5, -0.55]].into_iter().enumerate() {
        vertices.push(Vertex { pos: p, normal: slope_r, uv: uvs[i] });
    }
    indices.extend_from_slice(&[b1, b1 + 1, b1 + 2, b1, b1 + 2, b1 + 3]);

    // Front gable (+Z)
    let b2 = vertices.len() as u16;
    vertices.push(Vertex { pos: [-0.5, -0.5, 0.5], normal: [0.0, 0.0, 1.0], uv: [0.0, 1.0] });
    vertices.push(Vertex { pos: [0.5, -0.5, 0.5], normal: [0.0, 0.0, 1.0], uv: [1.0, 1.0] });
    vertices.push(Vertex { pos: [0.0, 0.5, 0.5], normal: [0.0, 0.0, 1.0], uv: [0.5, 0.0] });
    indices.extend_from_slice(&[b2, b2 + 1, b2 + 2]);

    // Back gable (-Z)
    let b3 = vertices.len() as u16;
    vertices.push(Vertex { pos: [0.5, -0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [0.0, 1.0] });
    vertices.push(Vertex { pos: [-0.5, -0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [1.0, 1.0] });
    vertices.push(Vertex { pos: [0.0, 0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [0.5, 0.0] });
    indices.extend_from_slice(&[b3, b3 + 1, b3 + 2]);

    MeshData { vertices, indices }
}
