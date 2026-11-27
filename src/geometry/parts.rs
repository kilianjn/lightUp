//! Alle Teile einer Lampe in einem Rutsch erzeugen.

use super::lithophane::{brightness_to_thickness, build_cylinder, build_lid, cylinder_grid, lid_grid};
use super::polar::{AngularPattern, PolarSolid};
use super::sweep::{sweep, Rz, SweepSpec};
use crate::imaging::{self, GrayF};
use crate::mesh::Mesh;
use crate::params::{ImageAdjust, Layout, Project, Rotation};
use std::collections::HashMap;
use std::sync::Arc;

/// Ringe/Platte werden in der Lichtsimulation dunkler dargestellt als ihre
/// Wandstärke ergäbe, damit das Lithophan im Vordergrund steht.
const RING_GLOW_FACTOR: f32 = 1.8;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PartKind {
    Cylinder,
    Plate,
    TopRing,
    Lid,
    Adapter,
    SocketDummy,
    BulbDummy,
}

impl PartKind {
    pub fn label(self) -> &'static str {
        match self {
            PartKind::Cylinder => "Lithophan-Zylinder",
            PartKind::Plate => "Sockelplatte",
            PartKind::TopRing => "Deckelring (Adapterring oben)",
            PartKind::Lid => "Deckel-Lithophan",
            PartKind::Adapter => "Fassungs-Adapterring",
            PartKind::SocketDummy => "Fassung (nur Vorschau)",
            PartKind::BulbDummy => "Leuchtmittel (nur Vorschau)",
        }
    }

    pub fn file_suffix(self) -> Option<&'static str> {
        match self {
            PartKind::Cylinder => Some("zylinder"),
            PartKind::Plate => Some("sockelplatte"),
            PartKind::TopRing => Some("deckelring"),
            PartKind::Lid => Some("deckel_lithophan"),
            PartKind::Adapter => Some("fassungsadapter"),
            PartKind::SocketDummy | PartKind::BulbDummy => None,
        }
    }

    pub fn is_dummy(self) -> bool {
        self.file_suffix().is_none()
    }
}

/// Wandstärkenkarte für die beleuchtete Vorschau.
#[derive(Clone)]
pub struct ThicknessTexture {
    pub width: usize,
    pub height: usize,
    /// Wandstärke / `scale_mm`, 0..255.
    pub data: Vec<u8>,
    pub scale_mm: f32,
    /// Runde Textur (Deckel): außerhalb des Kreises gilt die Randstärke.
    pub circular: bool,
}

#[derive(Clone)]
pub struct Part {
    pub kind: PartKind,
    /// Netz in Druckausrichtung (steht auf z = 0, Achse = z).
    pub mesh: Mesh,
    pub texture: Option<ThicknessTexture>,
    /// Wandstärke für die Lichtsimulation, wo keine Textur greift.
    pub rim_thickness: f32,
    /// Zusammenbau: erst um 180° um X drehen (falls `flip`), dann um z verschieben.
    pub assembly_z: f32,
    pub assembly_flip: bool,
}

/// Geladene Bilder (Graustufen, noch nicht ausgerichtet).
#[derive(Clone, Default)]
pub struct ImageInputs {
    pub cylinder: Option<Arc<GrayF>>,
    pub lid: Option<Arc<GrayF>>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Quality {
    Preview,
    Export,
}

/// Ergebnis einer Generierung.
pub struct Generated {
    pub parts: Vec<Part>,
    pub layout: Layout,
    /// Bearbeitete Helligkeitskarten (für die 2D-Ansicht).
    pub cylinder_bright: GrayF,
    pub lid_bright: Option<GrayF>,
    pub cylinder_res: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Cylinder,
    Lid,
}

#[derive(Clone, PartialEq)]
struct OrientKey {
    src: usize,
    rot: Rotation,
    mh: bool,
    mv: bool,
}

#[derive(Clone, PartialEq)]
struct FrameKey {
    orient: OrientKey,
    fit: crate::params::FitMode,
    zoom: u32,
    ox: u32,
    oy: u32,
    pad: bool,
    tw: u32,
    th: u32,
}

/// Zwischenspeicher, damit Helligkeit/Kontrast-Änderungen nicht jedes Mal
/// das große Quellbild neu skalieren.
#[derive(Default)]
pub struct ImageCache {
    oriented: HashMap<Slot, (OrientKey, Arc<GrayF>, Arc<GrayF>)>,
    framed: HashMap<Slot, (FrameKey, imaging::Framed)>,
}

impl ImageCache {
    fn framed(&mut self, slot: Slot, src: &Arc<GrayF>, adj: &ImageAdjust, tw: u32, th: u32) -> imaging::Framed {
        let okey = OrientKey {
            src: Arc::as_ptr(src) as usize,
            rot: adj.rotation,
            mh: adj.mirror_h,
            mv: adj.mirror_v,
        };
        let oriented = match self.oriented.get(&slot) {
            Some((k, _, o)) if *k == okey => o.clone(),
            _ => {
                let o = Arc::new(imaging::orient(src, adj.rotation, adj.mirror_h, adj.mirror_v));
                // Quelle mit ablegen, damit die Zeigeradresse gültig bleibt
                self.oriented.insert(slot, (okey.clone(), src.clone(), o.clone()));
                o
            }
        };
        let fkey = FrameKey {
            orient: okey,
            fit: adj.fit,
            zoom: adj.zoom.to_bits(),
            ox: adj.offset_x.to_bits(),
            oy: adj.offset_y.to_bits(),
            pad: adj.pad_light,
            tw,
            th,
        };
        if let Some((k, f)) = self.framed.get(&slot) {
            if *k == fkey {
                return f.clone();
            }
        }
        let f = imaging::frame(&oriented, adj, tw, th);
        self.framed.insert(slot, (fkey, f.clone()));
        f
    }
}

/// Seitenverhältnis (Breite/Höhe) des ausgerichteten Bildes.
pub fn oriented_aspect(src: &GrayF, adj: &ImageAdjust) -> f32 {
    let (w, h) = (src.width() as f32, src.height() as f32);
    match adj.rotation {
        Rotation::R90 | Rotation::R270 => h / w,
        _ => w / h,
    }
}

/// Zylinderhöhe so wählen, dass das Bild unverzerrt und ohne Beschnitt passt.
pub fn height_for_image(project: &Project, src: &GrayF) -> f32 {
    let aspect = oriented_aspect(src, &project.cylinder_adjust).max(0.01);
    let c = &project.cylinder;
    c.image_width() / aspect + c.rim_bottom + c.rim_top
}

fn texture_from(t: &[f32], w: usize, h: usize, scale: f32, circular: bool) -> ThicknessTexture {
    let data = t.iter().map(|v| ((v / scale).clamp(0.0, 1.0) * 255.0).round() as u8).collect();
    ThicknessTexture { width: w, height: h, data, scale_mm: scale, circular }
}

/// Erzeugt alle Teile. Bei `Quality::Preview` mit Vorschau-Auflösung,
/// Texturen und Fassungs-/Leuchtmittel-Attrappe.
pub fn generate(
    project: &Project,
    inputs: &ImageInputs,
    cache: &mut ImageCache,
    quality: Quality,
) -> Result<Generated, String> {
    let layout = Layout::new(project);
    if let Some(e) = layout.errors.first() {
        return Err(e.clone());
    }
    let preview = quality == Quality::Preview;
    let res_of = |r: f32| if preview { r.max(project.preview_resolution) } else { r };
    let mut parts = Vec::new();

    // --- Zylinder ---
    let cres = res_of(project.cylinder.resolution);
    let (w, h, tile_w) = cylinder_grid(&project.cylinder, cres);
    let tile = match &inputs.cylinder {
        Some(src) => {
            let framed = cache.framed(Slot::Cylinder, src, &project.cylinder_adjust, tile_w, h);
            imaging::adjust(&framed, &project.cylinder_adjust, cres)
        }
        None => imaging::placeholder(tile_w, h),
    };
    let cylinder_bright = imaging::tile_horizontal(&tile, project.cylinder.repeats);
    debug_assert_eq!(cylinder_bright.dimensions(), (w, h));
    let cyl_mesh = build_cylinder(&project.cylinder, &project.relief, &layout, &cylinder_bright, preview);
    let cyl_tex = preview.then(|| {
        let c = &project.cylinder;
        let t: Vec<f32> = cylinder_bright
            .as_raw()
            .iter()
            .map(|&b| brightness_to_thickness(b, c.t_min, c.t_max, &project.relief))
            .collect();
        texture_from(&t, w as usize, h as usize, layout.cyl_rim_t.max(c.t_max), false)
    });
    parts.push(Part {
        kind: PartKind::Cylinder,
        mesh: cyl_mesh,
        texture: cyl_tex,
        rim_thickness: layout.cyl_rim_t,
        assembly_z: layout.z_cylinder,
        assembly_flip: false,
    });

    let segments = if preview { layout.ring_segments().min(360) } else { layout.ring_segments() };

    // --- Sockelplatte ---
    {
        let p = layout.plate_t;
        let g = layout.groove_bottom;
        let mut s = PolarSolid::new(segments);
        s.add(layout.r_hole, layout.r_outer, 0.0, p)
            .add(layout.r_inner_wall, layout.r_groove_in, p, p + g)
            .add(layout.r_groove_out, layout.r_outer, p, p + g);
        if let Some((v0, v1)) = layout.vent_band {
            let count = project.plate.vent_count.max(1);
            s.cut(
                v0,
                v1,
                0.0,
                p,
                Some(AngularPattern {
                    count,
                    duty: project.plate.vent_fraction.clamp(0.1, 0.9),
                    phase: 0.0,
                }),
            );
        }
        parts.push(Part {
            kind: PartKind::Plate,
            mesh: s.to_mesh(),
            texture: None,
            rim_thickness: project.fit.wall * RING_GLOW_FACTOR,
            assembly_z: 0.0,
            assembly_flip: false,
        });
    }

    // --- Deckelring ---
    {
        let g = layout.groove_top;
        let f = layout.flange;
        let mut s = PolarSolid::new(segments);
        s.add(layout.r_inner_wall, layout.r_groove_in, 0.0, g)
            .add(layout.r_groove_out, layout.r_outer, 0.0, g)
            .add(layout.r_inner_wall, layout.r_outer, g, g + f);
        if project.lid.enabled {
            s.add(layout.r_groove_out, layout.r_outer, g + f, layout.ring_height);
        }
        parts.push(Part {
            kind: PartKind::TopRing,
            mesh: s.to_mesh(),
            texture: None,
            rim_thickness: project.fit.wall * RING_GLOW_FACTOR,
            assembly_z: layout.z_ring,
            assembly_flip: false,
        });
    }

    // --- Deckel-Lithophan ---
    let mut lid_bright = None;
    if project.lid.enabled {
        let lres = res_of(project.lid.resolution);
        let n = lid_grid(&layout, lres);
        let bright = match &inputs.lid {
            Some(src) => {
                let framed = cache.framed(Slot::Lid, src, &project.lid_adjust, n, n);
                imaging::adjust(&framed, &project.lid_adjust, lres)
            }
            // Ohne Bild: gleichmäßige Streuscheibe
            None => imaging::uniform(n, n, 0.75),
        };
        let mesh = build_lid(&project.lid, &project.relief, &layout, &bright, lres, preview);
        let tex = preview.then(|| {
            let l = &project.lid;
            let t: Vec<f32> = bright
                .as_raw()
                .iter()
                .map(|&b| brightness_to_thickness(b, l.t_min, l.t_max, &project.relief))
                .collect();
            texture_from(&t, n as usize, n as usize, layout.lid_rim_t.max(l.t_max), true)
        });
        parts.push(Part {
            kind: PartKind::Lid,
            mesh,
            texture: tex,
            rim_thickness: layout.lid_rim_t,
            assembly_z: layout.z_lid,
            assembly_flip: false,
        });
        lid_bright = Some(bright);
    }

    // --- Fassungs-Adapterring ---
    if let Some((r_in, r_spigot, r_collar)) = layout.adapter {
        let ct = project.adapter.collar_thickness;
        let mut s = PolarSolid::new(segments);
        s.add(r_in, r_collar, 0.0, ct).add(r_in, r_spigot, ct, ct + layout.plate_t);
        parts.push(Part {
            kind: PartKind::Adapter,
            mesh: s.to_mesh(),
            texture: None,
            rim_thickness: project.fit.wall * RING_GLOW_FACTOR,
            assembly_z: layout.plate_t + ct,
            assembly_flip: true,
        });
    }

    // --- Vorschau-Attrappen ---
    if preview {
        parts.extend(dummies(project, &layout));
    }

    Ok(Generated { parts, layout, cylinder_bright, lid_bright, cylinder_res: cres })
}

fn dummies(project: &Project, layout: &Layout) -> Vec<Part> {
    let clamp_base = layout.plate_t
        + if layout.adapter.is_some() { project.adapter.collar_thickness } else { 0.0 };
    let r_body = layout.adapter.map_or(layout.r_hole, |a| a.0) - 0.4;
    let r_ring = (project.plate.clamp_diameter * 0.5).max(r_body + 3.0);
    let z_socket_top = layout.plate_t + 10.0;

    let mut socket = PolarSolid::new(96);
    socket
        .add(0.0, r_body, -28.0, z_socket_top)
        .add(r_body, r_ring, clamp_base, clamp_base + 6.0);
    let socket = Part {
        kind: PartKind::SocketDummy,
        mesh: socket.to_mesh(),
        texture: None,
        rim_thickness: 10.0,
        assembly_z: 0.0,
        assembly_flip: false,
    };

    let rb = project.plate.bulb_diameter * 0.5;
    let len = project.plate.bulb_length.max(rb * 2.0);
    let rn = (r_body * 0.75).min(rb * 0.6);
    let zc = z_socket_top + len - rb;
    let neck_top = z_socket_top + 8.0;
    let phi0 = (rn / rb).clamp(0.0, 1.0).asin();
    let arc = 24usize;
    let mut prof: Vec<Rz> = vec![(rn, z_socket_top), (rn, neck_top)];
    for i in 0..arc {
        let phi = phi0 + (std::f32::consts::PI - phi0) * i as f32 / arc as f32;
        let z = zc - rb * phi.cos();
        if z > neck_top + 0.5 {
            prof.push((rb * phi.sin(), z));
        }
    }
    let pf = |_c: usize, k: usize| prof[k];
    let bulb_mesh = sweep(&SweepSpec {
        columns: 48,
        points: prof.len(),
        closed: false,
        poles: Some((z_socket_top, zc + rb)),
        seam_duplicate: false,
        profile: &pf,
        uv: None,
    });
    let bulb = Part {
        kind: PartKind::BulbDummy,
        mesh: bulb_mesh,
        texture: None,
        rim_thickness: 0.0,
        assembly_z: 0.0,
        assembly_flip: false,
    };
    vec![socket, bulb]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export_parts(p: &Project) -> Vec<Part> {
        let mut cache = ImageCache::default();
        let mut q = p.clone();
        q.cylinder.resolution = 1.0;
        q.lid.resolution = 1.0;
        generate(&q, &ImageInputs::default(), &mut cache, Quality::Export).unwrap().parts
    }

    #[test]
    fn all_parts_watertight() {
        let mut p = Project::default();
        p.adapter.enabled = true;
        let parts = export_parts(&p);
        assert_eq!(parts.len(), 5);
        for part in &parts {
            part.mesh
                .check_watertight()
                .unwrap_or_else(|e| panic!("{}: {e}", part.kind.label()));
            assert!(part.mesh.signed_volume() > 0.0, "{}", part.kind.label());
        }
    }

    #[test]
    fn cylinder_fits_grooves() {
        let p = Project::default();
        let l = Layout::new(&p);
        // Zylinderrand liegt mit Spiel zwischen den Nutwänden
        assert!(l.r_groove_out > l.r_cyl);
        assert!(l.r_groove_in < l.r_cyl - l.cyl_rim_t);
        assert!((l.r_groove_out - l.r_cyl - p.fit.clearance).abs() < 1e-5);
        // Deckel passt in die Aussparung des Deckelrings
        assert!(l.r_lid < l.r_groove_out);
        // Deckelbild deckt die Lichtöffnung ab
        assert!(l.r_lid_image >= l.r_inner_wall);
    }

    #[test]
    fn variants_watertight() {
        let mut p = Project::default();
        p.cylinder.diameter = 70.0;
        p.cylinder.relief_inside = false;
        p.plate.socket = crate::params::SocketPreset::E14;
        p.plate.apply_preset();
        p.plate.vents = true;
        p.plate.vent_count = 5;
        p.lid.enabled = false;
        for part in export_parts(&p) {
            part.mesh
                .check_watertight()
                .unwrap_or_else(|e| panic!("{}: {e}", part.kind.label()));
        }
    }

    #[test]
    fn preview_has_textures_and_dummies() {
        let mut cache = ImageCache::default();
        let g = generate(&Project::default(), &ImageInputs::default(), &mut cache, Quality::Preview).unwrap();
        assert!(g.parts.iter().any(|p| p.kind == PartKind::BulbDummy));
        let cyl = g.parts.iter().find(|p| p.kind == PartKind::Cylinder).unwrap();
        assert!(cyl.texture.is_some());
        assert_eq!(cyl.mesh.uvs.len(), cyl.mesh.positions.len());
    }

    #[test]
    fn error_when_socket_too_big() {
        let mut p = Project::default();
        p.cylinder.diameter = 40.0;
        let mut cache = ImageCache::default();
        assert!(generate(&p, &ImageInputs::default(), &mut cache, Quality::Preview).is_err());
    }
}
