use bytemuck::{Pod, Zeroable};
use glam::{EulerRot, Mat4, Quat, Vec3};

pub const MESH_COUNT: usize = 17;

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
    ChamferBox = 8,
    EngineNacelle = 9,
    Skyscraper = 10,
    PineTree = 11,
    VehicleBody = 12,
    TerrainHills = 13,
    DeskConsole = 14,
    OfficeChair = 15,
    /// Full UV sphere of radius 0.5 (particles / puffs).
    Sphere = 16,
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

/// Push a flat-shaded quad oriented so cross(p1 - p0, p2 - p0) matches expected normal direction.
fn push_quad(
    verts: &mut Vec<Vertex>,
    idxs: &mut Vec<u16>,
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    p3: [f32; 3],
    uvs: [[f32; 2]; 4],
) {
    let e1 = Vec3::from(p1) - Vec3::from(p0);
    let e2 = Vec3::from(p2) - Vec3::from(p0);
    let n = e1.cross(e2).normalize_or_zero().to_array();
    let base = verts.len() as u16;
    verts.push(Vertex { pos: p0, normal: n, uv: uvs[0] });
    verts.push(Vertex { pos: p1, normal: n, uv: uvs[1] });
    verts.push(Vertex { pos: p2, normal: n, uv: uvs[2] });
    verts.push(Vertex { pos: p3, normal: n, uv: uvs[3] });
    idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Append a scaled & translated unit box (with per-face outward normals & tiled UVs) into an existing mesh.
fn append_box(
    verts: &mut Vec<Vertex>,
    idxs: &mut Vec<u16>,
    center: [f32; 3],
    size: [f32; 3],
) {
    let hx = size[0] * 0.5;
    let hy = size[1] * 0.5;
    let hz = size[2] * 0.5;
    let cx = center[0];
    let cy = center[1];
    let cz = center[2];
    let faces = [
        [[cx - hx, cy - hy, cz + hz], [cx + hx, cy - hy, cz + hz], [cx + hx, cy + hy, cz + hz], [cx - hx, cy + hy, cz + hz]],
        [[cx + hx, cy - hy, cz - hz], [cx - hx, cy - hy, cz - hz], [cx - hx, cy + hy, cz - hz], [cx + hx, cy + hy, cz - hz]],
        [[cx + hx, cy - hy, cz + hz], [cx + hx, cy - hy, cz - hz], [cx + hx, cy + hy, cz - hz], [cx + hx, cy + hy, cz + hz]],
        [[cx - hx, cy - hy, cz - hz], [cx - hx, cy - hy, cz + hz], [cx - hx, cy + hy, cz + hz], [cx - hx, cy + hy, cz - hz]],
        [[cx - hx, cy + hy, cz + hz], [cx + hx, cy + hy, cz + hz], [cx + hx, cy + hy, cz - hz], [cx - hx, cy + hy, cz - hz]],
        [[cx - hx, cy - hy, cz - hz], [cx + hx, cy - hy, cz - hz], [cx + hx, cy - hy, cz + hz], [cx - hx, cy - hy, cz + hz]],
    ];
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for pts in faces {
        push_quad(verts, idxs, pts[0], pts[1], pts[2], pts[3], uvs);
    }
}

/// Append a smooth lofted radial surface along arbitrary center-line rings with averaged outward normals.
/// Rings contain `(ring_u, Vec<(pos, expected_radial_out)>)`.
fn append_loft(verts: &mut Vec<Vertex>, idxs: &mut Vec<u16>, rings: &[(f32, Vec<(Vec3, Vec3)>)]) {
    if rings.len() < 2 {
        return;
    }
    let segs = rings[0].1.len();
    for r in 0..rings.len() - 1 {
        let (u0, ref pts0) = rings[r];
        let (u1, ref pts1) = rings[r + 1];
        for i in 0..segs {
            let i1 = (i + 1) % segs;
            let v0 = i as f32 / segs as f32;
            let v1 = (i + 1) as f32 / segs as f32;
            let (p00, n00) = pts0[i];
            let (p10, n10) = pts0[i1];
            let (p11, n11) = pts1[i1];
            let (p01, n01) = pts1[i];
            let base = verts.len() as u16;
            verts.push(Vertex { pos: p00.to_array(), normal: n00.normalize_or_zero().to_array(), uv: [u0, v0] });
            verts.push(Vertex { pos: p10.to_array(), normal: n10.normalize_or_zero().to_array(), uv: [u0, v1] });
            verts.push(Vertex { pos: p11.to_array(), normal: n11.normalize_or_zero().to_array(), uv: [u1, v1] });
            verts.push(Vertex { pos: p01.to_array(), normal: n01.normalize_or_zero().to_array(), uv: [u1, v0] });
            // Wind each triangle independently so twisted loft quads never have an inverted half-quad
            let f1 = (p10 - p00).cross(p11 - p00);
            let n1 = n00 + n10 + n11;
            if f1.dot(n1) >= 0.0 {
                idxs.extend_from_slice(&[base, base + 1, base + 2]);
            } else {
                idxs.extend_from_slice(&[base, base + 2, base + 1]);
            }
            let f2 = (p11 - p00).cross(p01 - p00);
            let n2 = n00 + n11 + n01;
            if f2.dot(n2) >= 0.0 {
                idxs.extend_from_slice(&[base, base + 2, base + 3]);
            } else {
                idxs.extend_from_slice(&[base, base + 3, base + 2]);
            }
        }
    }
}

pub fn build_unit_box() -> MeshData {
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    append_box(&mut vertices, &mut indices, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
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
        indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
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
    vertices.push(Vertex { pos: [0.0, -0.5, 0.0], normal: [0.0, -1.0, 0.0], uv: [0.5, 2.5] });
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let v0 = vertices.len() as u16;
        vertices.push(Vertex { pos: [a0.cos() * 0.5, -0.5, a0.sin() * 0.5], normal: [0.0, -1.0, 0.0], uv: [0.5 + a0.cos() * 0.5, 2.0 + a0.sin() * 0.5] });
        vertices.push(Vertex { pos: [a1.cos() * 0.5, -0.5, a1.sin() * 0.5], normal: [0.0, -1.0, 0.0], uv: [0.5 + a1.cos() * 0.5, 2.0 + a1.sin() * 0.5] });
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
        let n0 = Vec3::new(a0.cos(), 0.45, a0.sin()).normalize().to_array();
        let n1 = Vec3::new(a1.cos(), 0.45, a1.sin()).normalize().to_array();
        let nm = Vec3::new(((a0 + a1) * 0.5).cos(), 0.45, ((a0 + a1) * 0.5).sin()).normalize().to_array();
        let base = vertices.len() as u16;
        vertices.push(Vertex { pos: [a0.cos() * 0.5, -0.5, a0.sin() * 0.5], normal: n0, uv: [u0, 1.0] });
        vertices.push(Vertex { pos: [a1.cos() * 0.5, -0.5, a1.sin() * 0.5], normal: n1, uv: [u1, 1.0] });
        vertices.push(Vertex { pos: [0.0, 0.5, 0.0], normal: nm, uv: [(u0 + u1) * 0.5, 0.0] });
        indices.extend_from_slice(&[base, base + 2, base + 1]);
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

/// Sculpted 24-segment airliner fuselage aligned -Z (radome nose) to +Z (upswept APU tailcone),
/// with cockpit eyebrow crease, wide cabin oval, belly wing-box fairing, and rear empennage upsweep.
pub fn build_fuselage() -> MeshData {
    let segs = 24usize;
    // (z, yc, rx, ry_top, ry_bot)
    let profile: &[(f32, f32, f32, f32, f32)] = &[
        (-0.500, -0.08, 0.02, 0.02, 0.02),
        (-0.482, -0.07, 0.14, 0.12, 0.11),
        (-0.455, -0.04, 0.26, 0.21, 0.20),
        (-0.415,  0.00, 0.36, 0.31, 0.34), // cockpit windshield step
        (-0.365,  0.02, 0.45, 0.44, 0.44),
        (-0.300,  0.00, 0.49, 0.49, 0.49),
        (-0.160,  0.00, 0.50, 0.50, 0.52), // front wing-box belly
        ( 0.040,  0.00, 0.50, 0.50, 0.52), // aft wing-box belly
        ( 0.180,  0.00, 0.49, 0.49, 0.48),
        ( 0.280,  0.03, 0.41, 0.40, 0.38),
        ( 0.370,  0.09, 0.29, 0.28, 0.24),
        ( 0.445,  0.15, 0.17, 0.17, 0.14),
        ( 0.500,  0.20, 0.05, 0.06, 0.05),
    ];

    let mut rings = Vec::with_capacity(profile.len());
    for (idx, &(z, yc, rx, ry_top, ry_bot)) in profile.iter().enumerate() {
        let z_slope = if idx == 0 {
            -0.55
        } else if idx + 1 == profile.len() {
            0.45
        } else {
            let prev = profile[idx - 1];
            let next = profile[idx + 1];
            let dr = (next.2 - prev.2) / (next.0 - prev.0);
            -dr
        };
        let mut pts = Vec::with_capacity(segs);
        for s in 0..segs {
            let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
            let ca = a.cos();
            let sa = a.sin();
            let ry = if sa >= 0.0 { ry_top } else { ry_bot };
            let p = Vec3::new(ca * rx, yc + sa * ry, z);
            let n = Vec3::new(ca, sa * 0.96, z_slope).normalize_or_zero();
            pts.push((p, n));
        }
        rings.push((z + 0.5, pts));
    }
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    append_loft(&mut verts, &mut idxs, &rings);
    MeshData { vertices: verts, indices: idxs }
}

/// Symmetrical 3D NACA cambered swept wing pair with progressive dihedral and upturned sharklet winglets.
pub fn build_swept_wing() -> MeshData {
    // 10 airfoil cross-section points around closed NACA 2412 profile (t=0..1 chord fraction)
    let airfoil: &[(f32, f32)] = &[
        (1.00, 0.000), // TE
        (0.70, 0.036),
        (0.40, 0.058),
        (0.16, 0.054),
        (0.03, 0.028),
        (0.00, 0.002), // LE
        (0.04, -0.020),
        (0.18, -0.030),
        (0.45, -0.022),
        (0.75, -0.008),
    ];
    let stations: &[(f32, f32, f32, f32)] = &[
        // (span |x|, y_offset, le_z, chord)
        (0.00, -0.020, -0.24, 0.36),
        (0.14,  0.005, -0.11, 0.27),
        (0.32,  0.040,  0.05, 0.18),
        (0.45,  0.068,  0.17, 0.11),
        (0.49,  0.115,  0.22, 0.075), // canted winglet transition
        (0.50,  0.175,  0.25, 0.055), // upturned sharklet tip
    ];

    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    for &sign in &[-1.0_f32, 1.0_f32] {
        let mut rings = Vec::with_capacity(stations.len());
        for (si, &(abs_x, y_off, le_z, chord)) in stations.iter().enumerate() {
            let thick_scale = (1.15 - (abs_x * 1.4).min(0.65)).max(0.35);
            let mut pts = Vec::with_capacity(airfoil.len());
            for &(ct, cy) in airfoil {
                let p = Vec3::new(sign * abs_x, y_off + cy * thick_scale, le_z + ct * chord);
                let out_x = if si >= 4 { sign * 0.45 } else { 0.0 };
                let n_y = if cy > 0.005 { 1.0 } else if cy < -0.005 { -1.0 } else if ct < 0.05 { 0.0 } else { 0.2 };
                let n_z = if ct < 0.05 { -1.0 } else if ct > 0.9 { 0.4 } else { 0.0 };
                let n = Vec3::new(out_x, n_y, n_z).normalize_or_zero();
                pts.push((p, n));
            }
            rings.push((abs_x * 2.0, pts));
        }
        append_loft(&mut verts, &mut idxs, &rings);
    }
    MeshData { vertices: verts, indices: idxs }
}

/// 3D NACA symmetrical swept vertical stabilizer with dorsal root fillet.
pub fn build_tailfin() -> MeshData {
    let profile: &[(f32, f32)] = &[
        (1.00, 0.000),
        (0.65, 0.026),
        (0.30, 0.044),
        (0.08, 0.032),
        (0.00, 0.000),
        (0.08, -0.032),
        (0.30, -0.044),
        (0.65, -0.026),
    ];
    let stations: &[(f32, f32, f32, f32)] = &[
        // (y, z_le, chord, thick_mul)
        (0.00, -0.34, 0.72, 1.35), // dorsal fillet base
        (0.16, -0.16, 0.56, 1.10),
        (0.55,  0.04, 0.44, 0.85),
        (0.94,  0.22, 0.30, 0.58),
        (1.00,  0.26, 0.25, 0.28),
    ];
    let mut rings = Vec::with_capacity(stations.len());
    for &(y, z_le, chord, tmul) in stations {
        let mut pts = Vec::with_capacity(profile.len());
        for &(ct, cx) in profile {
            let p = Vec3::new(cx * tmul, y, z_le + ct * chord);
            let n = if ct < 0.05 {
                Vec3::new(0.0, 0.2, -1.0)
            } else if cx > 0.0 {
                Vec3::new(1.0, 0.08, 0.0)
            } else {
                Vec3::new(-1.0, 0.08, 0.0)
            }
            .normalize_or_zero();
            pts.push((p, n));
        }
        rings.push((y, pts));
    }
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    append_loft(&mut verts, &mut idxs, &rings);
    MeshData { vertices: verts, indices: idxs }
}

/// Full sphere, radius 0.5, 20 x 14 — used by smoke / fire particles.
pub fn build_sphere() -> MeshData {
    let (segs, rings) = (20u16, 14u16);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = (v - 0.5) * std::f32::consts::PI;
        for s in 0..=segs {
            let u = s as f32 / segs as f32;
            let th = u * std::f32::consts::TAU;
            let n = Vec3::new(phi.cos() * th.cos(), phi.sin(), phi.cos() * th.sin());
            vertices.push(Vertex { pos: (n * 0.5).to_array(), normal: n.to_array(), uv: [u, v] });
        }
    }
    let w = segs + 1;
    for r in 0..rings {
        for s in 0..segs {
            let a = r * w + s;
            let b = a + 1;
            let c = a + w;
            let d = c + 1;
            indices.extend_from_slice(&[a, d, b, a, c, d]);
        }
    }
    MeshData { vertices, indices }
}

pub fn build_dome() -> MeshData {
    let segs = 24u16;
    let rings = 12u16;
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
            indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
    // Flat bottom closure so elevated domes never appear hollow from below
    let bot_c = vertices.len() as u16;
    vertices.push(Vertex { pos: [0.0, 0.0, 0.0], normal: [0.0, -1.0, 0.0], uv: [0.5, 0.5] });
    for s in 0..segs {
        let a0 = (s as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((s + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let v0 = vertices.len() as u16;
        vertices.push(Vertex { pos: [a0.cos() * 0.5, 0.0, a0.sin() * 0.5], normal: [0.0, -1.0, 0.0], uv: [0.5 + a0.cos() * 0.5, 0.5 + a0.sin() * 0.5] });
        vertices.push(Vertex { pos: [a1.cos() * 0.5, 0.0, a1.sin() * 0.5], normal: [0.0, -1.0, 0.0], uv: [0.5 + a1.cos() * 0.5, 0.5 + a1.sin() * 0.5] });
        indices.extend_from_slice(&[bot_c, v0, v0 + 1]);
    }
    MeshData { vertices, indices }
}

/// Sculpted residential gable roof with overhanging eaves, fascia trim skirt, and gables.
pub fn build_pitched_roof() -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

    // Left & right main roof slopes (overhanging +/-0.57)
    push_quad(&mut vertices, &mut indices, [-0.57, -0.5, 0.56], [-0.57, -0.5, -0.56], [0.0, 0.5, -0.56], [0.0, 0.5, 0.56], uvs);
    push_quad(&mut vertices, &mut indices, [0.57, -0.5, -0.56], [0.57, -0.5, 0.56], [0.0, 0.5, 0.56], [0.0, 0.5, -0.56], uvs);
    // Underside soffit closures
    push_quad(&mut vertices, &mut indices, [-0.57, -0.5, -0.56], [-0.57, -0.5, 0.56], [0.57, -0.5, 0.56], [0.57, -0.5, -0.56], uvs);

    // Front & back gables
    let b2 = vertices.len() as u16;
    vertices.push(Vertex { pos: [-0.52, -0.5, 0.50], normal: [0.0, 0.0, 1.0], uv: [0.0, 1.0] });
    vertices.push(Vertex { pos: [0.52, -0.5, 0.50], normal: [0.0, 0.0, 1.0], uv: [1.0, 1.0] });
    vertices.push(Vertex { pos: [0.0, 0.5, 0.50], normal: [0.0, 0.0, 1.0], uv: [0.5, 0.0] });
    indices.extend_from_slice(&[b2, b2 + 1, b2 + 2]);

    let b3 = vertices.len() as u16;
    vertices.push(Vertex { pos: [0.52, -0.5, -0.50], normal: [0.0, 0.0, -1.0], uv: [0.0, 1.0] });
    vertices.push(Vertex { pos: [-0.52, -0.5, -0.50], normal: [0.0, 0.0, -1.0], uv: [1.0, 1.0] });
    vertices.push(Vertex { pos: [0.0, 0.5, -0.50], normal: [0.0, 0.0, -1.0], uv: [0.5, 0.0] });
    indices.extend_from_slice(&[b3, b3 + 1, b3 + 2]);

    MeshData { vertices, indices }
}

/// Beveled 12-edge architectural block (-0.5..+0.5) so monitors, consoles, terminals, and structures
/// catch crisp specular edge highlights instead of flat razor-sharp boxes.
pub fn build_chamfer_box() -> MeshData {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    let c = 0.44_f32; // inner flat extent
    let o = 0.50_f32; // outer face plane

    // Six face quads rotated onto each cube face: maps (a, b, depth) -> 3D
    let face_axes: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),   // +Z
        ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]), // -Z
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),  // +X
        ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),  // -X
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),  // +Y
        ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]),  // -Y
    ];

    for (ax, ay, az) in face_axes {
        let u = Vec3::from(ax);
        let v = Vec3::from(ay);
        let w = Vec3::from(az);
        let pt = |px: f32, py: f32, pz: f32| -> [f32; 3] { (u * px + v * py + w * pz).to_array() };
        let uv = |px: f32, py: f32| -> [f32; 2] { [px + 0.5, 0.5 - py] };
        let nw = w.to_array();

        // Center flat face
        let base = verts.len() as u16;
        for (px, py) in [(-c, -c), (c, -c), (c, c), (-c, c)] {
            verts.push(Vertex { pos: pt(px, py, o), normal: nw, uv: uv(px, py) });
        }
        idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);

        // Smooth edge bevel collars (4 edges + 4 corners per face)
        let n_b = (w + (-v)).normalize().to_array();
        let n_t = (w + v).normalize().to_array();
        let n_l = (w + (-u)).normalize().to_array();
        let n_r = (w + u).normalize().to_array();
        let n_bl = (w - u - v).normalize().to_array();
        let n_br = (w + u - v).normalize().to_array();
        let n_tr = (w + u + v).normalize().to_array();
        let n_tl = (w - u + v).normalize().to_array();

        // Outer beveled border strips connecting inner face corner to chamfer rim (c..o on perimeter, z = c)
        let strips = [
            ((-c, -c, nw), (c, -c, nw), (c, -o, n_b), (-c, -o, n_b)),
            ((c, -c, nw), (c, c, nw), (o, c, n_r), (o, -c, n_r)),
            ((c, c, nw), (-c, c, nw), (-c, o, n_t), (c, o, n_t)),
            ((-c, c, nw), (-c, -c, nw), (-o, -c, n_l), (-o, c, n_l)),
        ];
        for ((x0, y0, n0), (x1, y1, n1), (x2, y2, n2), (x3, y3, n3)) in strips {
            let b = verts.len() as u16;
            verts.push(Vertex { pos: pt(x0, y0, o), normal: n0, uv: uv(x0, y0) });
            verts.push(Vertex { pos: pt(x1, y1, o), normal: n1, uv: uv(x1, y1) });
            verts.push(Vertex { pos: pt(x2, y2, c), normal: n2, uv: uv(x2, y2) });
            verts.push(Vertex { pos: pt(x3, y3, c), normal: n3, uv: uv(x3, y3) });
            idxs.extend_from_slice(&[b, b + 2, b + 1, b, b + 3, b + 2]);
        }

        // Corner bevel triangles (inner corner at o -> adjacent chamfer edges -> outer corner at c)
        let corners = [
            ((-c, -c, o), (-o, -c, c, n_l), (-c, -o, c, n_b), (-o, -o, c, n_bl)),
            ((c, -c, o), (c, -o, c, n_b), (o, -c, c, n_r), (o, -o, c, n_br)),
            ((c, c, o), (o, c, c, n_r), (c, o, c, n_t), (o, o, c, n_tr)),
            ((-c, c, o), (-c, o, c, n_t), (-o, c, c, n_l), (-o, o, c, n_tl)),
        ];
        for ((ix, iy, iz), (a1, b1, c1, _), (a2, b2, c2, _), (cx, cy, cz, nc)) in corners {
            let b = verts.len() as u16;
            verts.push(Vertex { pos: pt(ix, iy, iz), normal: nw, uv: uv(ix, iy) });
            verts.push(Vertex { pos: pt(a1, b1, c1), normal: nc, uv: uv(a1, b1) });
            verts.push(Vertex { pos: pt(cx, cy, cz), normal: nc, uv: uv(cx, cy) });
            verts.push(Vertex { pos: pt(a2, b2, c2), normal: nc, uv: uv(a2, b2) });
            idxs.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    }
    MeshData { vertices: verts, indices: idxs }
}

/// Sculpted high-bypass turbofan engine nacelle (-Z intake spinner -> +Z exhaust nozzle).
pub fn build_engine_nacelle() -> MeshData {
    let segs = 22usize;
    // (z, radius, outward_z_normal_tilt)
    let profile: &[(f32, f32, f32)] = &[
        (-0.46, 0.03, -0.95), // spinner tip recessed inside intake
        (-0.34, 0.14, -0.45), // spinner cone shoulder
        (-0.32, 0.36,  0.40), // dark fan disk throat
        (-0.49, 0.40, -0.85), // rounded intake lip inner/front
        (-0.46, 0.48, -0.35), // intake lip outer
        (-0.32, 0.50,  0.00), // bypass cowling max diameter
        ( 0.06, 0.49,  0.04),
        ( 0.34, 0.39,  0.24), // aft cowl taper
        ( 0.35, 0.28,  0.30), // core exhaust nozzle step
        ( 0.50, 0.17,  0.55), // hot exhaust exit cone
    ];
    let mut rings = Vec::with_capacity(profile.len());
    for &(z, r, nz) in profile {
        let mut pts = Vec::with_capacity(segs);
        for s in 0..segs {
            let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
            let p = Vec3::new(a.cos() * r, a.sin() * r, z);
            let n = Vec3::new(a.cos(), a.sin(), nz).normalize_or_zero();
            pts.push((p, n));
        }
        rings.push((z + 0.5, pts));
    }
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    append_loft(&mut verts, &mut idxs, &rings);
    MeshData { vertices: verts, indices: idxs }
}

/// Multi-tier setback architectural skyscraper with podium, chamfered core, upper terrace crown & spire.
pub fn build_skyscraper() -> MeshData {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    append_box(&mut verts, &mut idxs, [0.0, -0.43, 0.0], [1.00, 0.14, 1.00]); // wide urban podium
    append_box(&mut verts, &mut idxs, [0.0, -0.05, 0.0], [0.80, 0.62, 0.80]); // main curtain-wall tower shaft
    append_box(&mut verts, &mut idxs, [0.0,  0.33, 0.0], [0.60, 0.14, 0.60]); // upper stepped setback crown
    append_box(&mut verts, &mut idxs, [0.0,  0.425, 0.0], [0.34, 0.05, 0.34]); // rooftop mechanical penthouse
    append_box(&mut verts, &mut idxs, [0.0,  0.475, 0.0], [0.07, 0.05, 0.07]); // beacon spire
    MeshData { vertices: verts, indices: idxs }
}

/// Organic 5-tier conifer tree silhouette with drooping serrated boughs & tapered bark trunk.
pub fn build_pine_tree() -> MeshData {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();

    // Trunk
    let t_segs = 8usize;
    let trunk_rings = [
        (0.0, (0..t_segs).map(|s| {
            let a = (s as f32 / t_segs as f32) * std::f32::consts::TAU;
            (Vec3::new(a.cos() * 0.12, -0.50, a.sin() * 0.12), Vec3::new(a.cos(), 0.0, a.sin()))
        }).collect()),
        (1.0, (0..t_segs).map(|s| {
            let a = (s as f32 / t_segs as f32) * std::f32::consts::TAU;
            (Vec3::new(a.cos() * 0.06, 0.10, a.sin() * 0.06), Vec3::new(a.cos(), 0.0, a.sin()))
        }).collect()),
    ];
    append_loft(&mut verts, &mut idxs, &trunk_rings);

    // 5 scalloped drooping bough tiers
    let segs = 12usize;
    let tiers: &[(f32, f32, f32)] = &[
        (-0.34, -0.08, 0.48),
        (-0.18,  0.08, 0.42),
        (-0.02,  0.24, 0.34),
        ( 0.14,  0.38, 0.25),
        ( 0.28,  0.50, 0.15),
    ];
    for (ti, &(y_bot, y_top, max_r)) in tiers.iter().enumerate() {
        let rot = ti as f32 * 0.42;
        for s in 0..segs {
            let s1 = (s + 1) % segs;
            let a0 = (s as f32 / segs as f32) * std::f32::consts::TAU + rot;
            let a1 = (s1 as f32 / segs as f32) * std::f32::consts::TAU + rot;
            let r0 = max_r * if s % 2 == 0 { 1.0 } else { 0.78 };
            let r1 = max_r * if s1 % 2 == 0 { 1.0 } else { 0.78 };
            let p0 = [a0.cos() * r0, y_bot, a0.sin() * r0];
            let p1 = [a1.cos() * r1, y_bot, a1.sin() * r1];
            let p2 = [0.0, y_top, 0.0];
            let e1 = Vec3::from(p1) - Vec3::from(p0);
            let e2 = Vec3::from(p2) - Vec3::from(p0);
            let mut n = e1.cross(e2).normalize_or_zero();
            if n.y < 0.0 {
                n = -n;
            }
            let base = verts.len() as u16;
            verts.push(Vertex { pos: p0, normal: n.to_array(), uv: [0.0, 1.0] });
            verts.push(Vertex { pos: p1, normal: n.to_array(), uv: [1.0, 1.0] });
            verts.push(Vertex { pos: p2, normal: [0.0, 1.0, 0.0], uv: [0.5, 0.0] });
            if Vec3::from(p1).sub(Vec3::from(p0)).cross(Vec3::from(p2) - Vec3::from(p0)).dot(n) >= 0.0 {
                idxs.extend_from_slice(&[base, base + 1, base + 2]);
            } else {
                idxs.extend_from_slice(&[base, base + 2, base + 1]);
            }
        }
    }
    MeshData { vertices: verts, indices: idxs }
}

/// Sculpted airport ground vehicle chassis with sloped front cab windshield (-Z forward),
/// recessed bumper skirt, and rear equipment deck (-0.5..+0.5).
pub fn build_vehicle_body() -> MeshData {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

    // Lower body apron (-0.5..+0.02 in Y, -0.5..+0.5 Z)
    append_box(&mut verts, &mut idxs, [0.0, -0.24, 0.0], [0.98, 0.52, 1.0]);
    // Rear upper deck / utility box (+0.02..+0.42 in Y, -0.05..+0.48 in Z)
    append_box(&mut verts, &mut idxs, [0.0, 0.21, 0.21], [0.94, 0.38, 0.52]);

    // Sloped forward cab enclosure (Y: 0.02..0.46, Z: -0.46..+0.02, sloped windshield from Z=-0.46.. -0.28)
    let w = 0.45_f32;
    // Roof (+Y normal)
    push_quad(&mut verts, &mut idxs, [-w, 0.46, -0.04], [w, 0.46, -0.04], [w, 0.46, -0.28], [-w, 0.46, -0.28], uvs);
    // Sloped windshield (-Z + Y normal)
    push_quad(&mut verts, &mut idxs, [-w, 0.02, -0.46], [-w, 0.46, -0.28], [w, 0.46, -0.28], [w, 0.02, -0.46], uvs);
    // Cab sides
    push_quad(&mut verts, &mut idxs, [w, 0.02, -0.04], [w, 0.02, -0.46], [w, 0.46, -0.28], [w, 0.46, -0.04], uvs);
    push_quad(&mut verts, &mut idxs, [-w, 0.02, -0.46], [-w, 0.02, -0.04], [-w, 0.46, -0.04], [-w, 0.46, -0.28], uvs);
    // Cab back (+Z normal)
    push_quad(&mut verts, &mut idxs, [-w, 0.02, -0.04], [w, 0.02, -0.04], [w, 0.46, -0.04], [-w, 0.46, -0.04], uvs);

    MeshData { vertices: verts, indices: idxs }
}

/// Surrounding procedural mountain & coastal hill ring (`r = 0.24..1.0` in normalized XZ, height `0..1.0` in Y)
/// giving realistic distant terrain ridges around every airfield basin.
pub fn build_terrain_hills() -> MeshData {
    let ang_segs = 56usize;
    let rad_segs = 12usize;
    let r_inner = 0.24_f32; // ~1630m when scaled by 6800
    let r_outer = 1.00_f32;

    let height_at = |r: f32, theta: f32| -> f32 {
        let t = ((r - r_inner) / (r_outer - r_inner)).clamp(0.0, 1.0);
        // Smooth rise from flat airfield floor, peaking across mid-far ring, tapering back down near sky horizon
        let envelope = (t * std::f32::consts::PI).sin().powf(1.35) * smooth01(t * 4.5);
        let ridge1 = (theta * 3.0 + r * 5.2).sin() * 0.42 + 0.58;
        let ridge2 = (theta * 7.0 - r * 11.0).cos().abs() * 0.35;
        let ridge3 = (theta * 13.0 + r * 19.0).sin() * 0.14;
        (envelope * (ridge1 + ridge2 + ridge3)).clamp(0.0, 1.0)
    };

    let mut verts = Vec::with_capacity((ang_segs + 1) * (rad_segs + 1));
    let mut idxs = Vec::with_capacity(ang_segs * rad_segs * 6);

    for ri in 0..=rad_segs {
        let rt = ri as f32 / rad_segs as f32;
        let r = r_inner + (r_outer - r_inner) * rt;
        for ai in 0..=ang_segs {
            let u = ai as f32 / ang_segs as f32;
            let th = u * std::f32::consts::TAU;
            let h = if ri == 0 || ri == rad_segs { -0.015 } else { height_at(r, th) };
            let x = th.cos() * r;
            let z = th.sin() * r;
            verts.push(Vertex {
                pos: [x, h, z],
                normal: [0.0, 0.0, 0.0],
                uv: [u * 12.0, rt * 4.0],
            });
        }
    }

    let stride = ang_segs + 1;
    for ri in 0..rad_segs {
        for ai in 0..ang_segs {
            let a = (ri * stride + ai) as u16;
            let b = a + 1;
            let c = ((ri + 1) * stride + ai) as u16;
            let d = c + 1;
            idxs.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    // Accumulate exact smooth area-weighted vertex normals from actual mesh triangles
    for tri in idxs.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let p0 = Vec3::from(verts[i0].pos);
        let p1 = Vec3::from(verts[i1].pos);
        let p2 = Vec3::from(verts[i2].pos);
        let fn_v = (p1 - p0).cross(p2 - p0);
        for &idx in &[i0, i1, i2] {
            verts[idx].normal[0] += fn_v.x;
            verts[idx].normal[1] += fn_v.y;
            verts[idx].normal[2] += fn_v.z;
        }
    }
    for v in &mut verts {
        let mut n = Vec3::from(v.normal).normalize_or_zero();
        if n.y < 0.0 {
            n = -n;
        }
        v.normal = n.to_array();
    }
    MeshData { vertices: verts, indices: idxs }
}

fn smooth01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Sculpted angled ATC workstation console with keyboard deck, sloped control bay, and pedestal legs.
pub fn build_desk_console() -> MeshData {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

    // Worktop shelf
    append_box(&mut verts, &mut idxs, [0.0, 0.10, 0.14], [1.0, 0.14, 0.72]);
    // Slanted rear equipment turret (+Y rises toward -Z)
    append_box(&mut verts, &mut idxs, [0.0, 0.28, -0.26], [0.98, 0.38, 0.44]);
    // Sloped fascia between worktop and turret top
    push_quad(&mut verts, &mut idxs, [-0.49, 0.17, -0.02], [0.49, 0.17, -0.02], [0.49, 0.47, -0.20], [-0.49, 0.47, -0.20], uvs);
    // Open knee-recess pedestal C-legs left & right
    append_box(&mut verts, &mut idxs, [-0.43, -0.22, -0.05], [0.12, 0.56, 0.78]);
    append_box(&mut verts, &mut idxs, [0.43, -0.22, -0.05], [0.12, 0.56, 0.78]);
    // Foot rails
    append_box(&mut verts, &mut idxs, [-0.43, -0.47, 0.0], [0.14, 0.06, 0.92]);
    append_box(&mut verts, &mut idxs, [0.43, -0.47, 0.0], [0.14, 0.06, 0.92]);

    MeshData { vertices: verts, indices: idxs }
}

/// Sculpted ergonomic ATC task chair (5-star base, stem, seat cushion, lumbar backrest, armrests).
pub fn build_office_chair() -> MeshData {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();

    // 5-star caster base bars
    append_box(&mut verts, &mut idxs, [0.0, -0.46, 0.0], [0.88, 0.06, 0.10]);
    append_box(&mut verts, &mut idxs, [0.0, -0.46, 0.0], [0.10, 0.06, 0.88]);
    // Central pneumatic cylinder column
    append_box(&mut verts, &mut idxs, [0.0, -0.26, 0.0], [0.12, 0.40, 0.12]);
    // Contoured seat pan
    append_box(&mut verts, &mut idxs, [0.0, -0.04, 0.02], [0.84, 0.10, 0.78]);
    // Tall ergonomic backrest with lumbar bend
    append_box(&mut verts, &mut idxs, [0.0, 0.22, -0.34], [0.76, 0.44, 0.10]);
    append_box(&mut verts, &mut idxs, [0.0, 0.44, -0.37], [0.68, 0.12, 0.10]);
    // Armrests
    append_box(&mut verts, &mut idxs, [-0.43, 0.10, 0.0], [0.08, 0.22, 0.08]);
    append_box(&mut verts, &mut idxs, [0.43, 0.10, 0.0], [0.08, 0.22, 0.08]);
    append_box(&mut verts, &mut idxs, [-0.43, 0.20, 0.04], [0.10, 0.05, 0.44]);
    append_box(&mut verts, &mut idxs, [0.43, 0.20, 0.04], [0.10, 0.05, 0.44]);

    MeshData { vertices: verts, indices: idxs }
}

pub fn build_all_meshes() -> [MeshData; MESH_COUNT] {
    [
        build_unit_box(),
        build_cylinder(24),
        build_cone(20),
        build_fuselage(),
        build_swept_wing(),
        build_tailfin(),
        build_dome(),
        build_pitched_roof(),
        build_chamfer_box(),
        build_engine_nacelle(),
        build_skyscraper(),
        build_pine_tree(),
        build_vehicle_body(),
        build_terrain_hills(),
        build_desk_console(),
        build_office_chair(),
        build_sphere(),
    ]
}

use std::ops::Sub;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_17_sculpted_meshes_have_valid_geometry() {
        let meshes = build_all_meshes();
        assert_eq!(meshes.len(), MESH_COUNT);
        for (idx, m) in meshes.iter().enumerate() {
            assert!(!m.vertices.is_empty(), "mesh {idx} empty verts");
            assert!(!m.indices.is_empty(), "mesh {idx} empty idxs");
            assert_eq!(m.indices.len() % 3, 0, "mesh {idx} non-triangle index count");
            for v in &m.vertices {
                assert!(v.pos.iter().all(|x| x.is_finite()), "mesh {idx} non-finite pos");
                assert!(v.normal.iter().all(|x| x.is_finite()), "mesh {idx} non-finite normal");
            }
            for &i in &m.indices {
                assert!((i as usize) < m.vertices.len(), "mesh {idx} index {i} out of bounds");
            }
            // Verify outward CCW triangle winding aligns with stored vertex normals on all non-degenerate triangles
            for tri in m.indices.chunks_exact(3) {
                let p0 = Vec3::from(m.vertices[tri[0] as usize].pos);
                let p1 = Vec3::from(m.vertices[tri[1] as usize].pos);
                let p2 = Vec3::from(m.vertices[tri[2] as usize].pos);
                let fn_dir = (p1 - p0).cross(p2 - p0);
                if fn_dir.length_squared() < 1e-10 {
                    continue;
                }
                let n_avg = (Vec3::from(m.vertices[tri[0] as usize].normal)
                    + Vec3::from(m.vertices[tri[1] as usize].normal)
                    + Vec3::from(m.vertices[tri[2] as usize].normal))
                .normalize_or_zero();
                if idx == 13 {
                    assert!(fn_dir.y > 0.0, "TerrainHills triangle must wind upward (+Y)");
                } else {
                    assert!(
                        fn_dir.normalize().dot(n_avg) > -0.1,
                        "mesh {idx} inverted triangle winding detected"
                    );
                }
            }
        }
    }
}
