//! Loader for real-world airport data baked by `tools/bake_airport.py`.
//!
//! Files (looked up in `$DFL_ASSETS`, `<exe dir>/assets`, then `./assets`):
//!   `real/<ICAO>.geo`      vector geometry (polygons, polylines, points)
//!   `real/<ICAO>_lc.png`   RGBA8 land cover  (R forest, G water, B built-up, A farmland)
//!   `real/<ICAO>_dem.png`  16-bit terrain    (height_m = v / 40 - 200)
//! Map data (c) OpenStreetMap contributors (ODbL).

use std::path::PathBuf;

// polygon kinds
pub const P_APRON: u8 = 0;
pub const P_TERMINAL: u8 = 1;
pub const P_BUILDING: u8 = 2;
pub const P_HANGAR: u8 = 3;
pub const P_PARKING: u8 = 4;
// line kinds
pub const L_TAXIWAY: u8 = 0;
pub const L_TAXILANE: u8 = 1;
pub const L_ROAD_MAJOR: u8 = 2;
pub const L_ROAD_MINOR: u8 = 3;
pub const L_RAIL: u8 = 4;
pub const L_JETBRIDGE: u8 = 5;
pub const L_SERVICE: u8 = 6;
pub const L_RUNWAY: u8 = 7;
// point kinds
pub const PT_HOLD: u8 = 0;
pub const PT_WINDSOCK: u8 = 1;
pub const PT_PAPI: u8 = 2;
pub const PT_TREE: u8 = 3;
pub const PT_LAMP: u8 = 4;

/// Half extent (m) of the land-cover raster.
pub const LC_HALF_EXTENT_M: f32 = 6000.0;
/// Full side length (m) of the DEM raster.
pub const DEM_SIZE_M: f32 = 36000.0;

pub struct GeoPoly {
    pub kind: u8,
    pub height: f32,
    pub pts: Vec<[f32; 2]>,
}
pub struct GeoLine {
    pub kind: u8,
    /// 0 = at grade, 1..3 = bridge / flyover layer
    pub level: u8,
    pub width: f32,
    pub pts: Vec<[f32; 2]>,
}
pub struct GeoPoint {
    pub kind: u8,
    pub x: f32,
    pub z: f32,
    pub heading: f32,
}
#[derive(Default)]
pub struct GeoData {
    pub polys: Vec<GeoPoly>,
    pub lines: Vec<GeoLine>,
    pub points: Vec<GeoPoint>,
}
pub struct LandCover {
    pub size: u32,
    pub rgba: Vec<u8>,
}
pub struct Dem {
    pub size: u32,
    /// metres above sea level, row-major, row 0 = north edge
    pub heights: Vec<f32>,
}

pub fn assets_root() -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("DFL_ASSETS") {
        cands.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("assets"));
            if let Some(dd) = d.parent() {
                cands.push(dd.join("assets"));
                if let Some(ddd) = dd.parent() {
                    cands.push(ddd.join("assets"));
                }
            }
        }
    }
    cands.push(PathBuf::from("assets"));
    cands.into_iter().find(|c| c.join("real").is_dir())
}

fn real_path(file: &str) -> Option<PathBuf> {
    let p = assets_root()?.join("real").join(file);
    p.is_file().then_some(p)
}

/// True when baked real-world data exists for this airport.
pub fn has_geo(icao: &str) -> bool {
    real_path(&format!("{icao}.geo")).is_some()
}

struct Rd<'a> {
    b: &'a [u8],
    o: usize,
}
impl<'a> Rd<'a> {
    fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.o)?;
        self.o += 1;
        Some(v)
    }
    fn u32(&mut self) -> Option<u32> {
        let v = u32::from_le_bytes(self.b.get(self.o..self.o + 4)?.try_into().ok()?);
        self.o += 4;
        Some(v)
    }
    fn f32(&mut self) -> Option<f32> {
        let v = f32::from_le_bytes(self.b.get(self.o..self.o + 4)?.try_into().ok()?);
        self.o += 4;
        Some(v)
    }
    fn pts(&mut self, n: u32) -> Option<Vec<[f32; 2]>> {
        let mut v = Vec::with_capacity(n as usize);
        for _ in 0..n {
            v.push([self.f32()?, self.f32()?]);
        }
        Some(v)
    }
}

pub fn load_geo(icao: &str) -> Option<GeoData> {
    let bytes = std::fs::read(real_path(&format!("{icao}.geo"))?).ok()?;
    if bytes.get(0..4)? != b"DFLG" {
        return None;
    }
    let mut r = Rd { b: &bytes, o: 8 };
    let mut g = GeoData::default();
    for _ in 0..r.u32()? {
        let kind = r.u8()?;
        let height = r.f32()?;
        let n = r.u32()?;
        g.polys.push(GeoPoly { kind, height, pts: r.pts(n)? });
    }
    for _ in 0..r.u32()? {
        let kind = r.u8()?;
        let width = r.f32()?;
        let n = r.u32()?;
        g.lines.push(GeoLine { kind: kind & 0x0F, level: kind >> 4, width, pts: r.pts(n)? });
    }
    for _ in 0..r.u32()? {
        let kind = r.u8()?;
        let (x, z, heading) = (r.f32()?, r.f32()?, r.f32()?);
        g.points.push(GeoPoint { kind, x, z, heading });
    }
    Some(g)
}

fn decode_png(path: &PathBuf) -> Option<(png::OutputInfo, Vec<u8>)> {
    let file = std::fs::File::open(path).ok()?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::IDENTITY);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Some((info, buf))
}

pub fn load_landcover(icao: &str) -> Option<LandCover> {
    let (info, buf) = decode_png(&real_path(&format!("{icao}_lc.png"))?)?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight || info.width != info.height {
        return None;
    }
    Some(LandCover { size: info.width, rgba: buf })
}

pub fn load_dem(icao: &str) -> Option<Dem> {
    let (info, buf) = decode_png(&real_path(&format!("{icao}_dem.png"))?)?;
    if info.color_type != png::ColorType::Grayscale || info.bit_depth != png::BitDepth::Sixteen || info.width != info.height {
        return None;
    }
    let heights = buf
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]) as f32 / 40.0 - 200.0)
        .collect();
    Some(Dem { size: info.width, heights })
}
