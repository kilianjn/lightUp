//! Lithophan-Zylinder und runder Deckel aus Helligkeitskarten.

use super::sweep::{sweep, Rz, SweepSpec};
use crate::imaging::{sample_bilinear, GrayF};
use crate::mesh::Mesh;
use crate::params::{CylinderParams, Layout, LidParams, ReliefParams, ThicknessCurve};
use std::f32::consts::{PI, TAU};

/// Helligkeit (0 = schwarz, 1 = weiß) -> Wandstärke in mm.
pub fn brightness_to_thickness(b: f32, t_min: f32, t_max: f32, relief: &ReliefParams) -> f32 {
    let b = b.clamp(0.0, 1.0);
    match relief.curve {
        ThicknessCurve::Linear => t_max - b * (t_max - t_min),
        ThicknessCurve::BeerLambert => {
            let k = relief.attenuation.max(0.05);
            let hi = (-k * t_min).exp();
            let lo = (-k * t_max).exp();
            let trans = lo + b * (hi - lo);
            (-trans.ln() / k).clamp(t_min, t_max)
        }
    }
}

/// Größe der Helligkeitskarte des Zylinders (Spalten rundherum, Zeilen)
/// sowie Breite einer Kachel. Die Spaltenzahl ist ein Vielfaches der
/// Wiederholungen.
pub fn cylinder_grid(p: &CylinderParams, res: f32) -> (u32, u32, u32) {
    let res = res.max(0.05);
    let reps = p.repeats.max(1);
    let circ = PI * p.diameter;
    let tile_w = ((circ / res / reps as f32).round() as u32).max(8);
    let rows = ((p.image_height() / res).round() as u32 + 1).max(4);
    (tile_w * reps, rows, tile_w)
}

/// Seitenlänge der quadratischen Helligkeitskarte des Deckels.
pub fn lid_grid(layout: &Layout, res: f32) -> u32 {
    ((2.0 * layout.r_lid_image / res.max(0.05)).round() as u32).max(8)
}

/// Erzeugt den Lithophan-Zylinder. `bright` hat die Größe aus
/// [`cylinder_grid`] (Zeile 0 = oben). Mit `preview` werden
/// Texturkoordinaten und eine doppelte Naht angelegt.
pub fn build_cylinder(
    p: &CylinderParams,
    relief: &ReliefParams,
    layout: &Layout,
    bright: &GrayF,
    preview: bool,
) -> Mesh {
    let (w, h) = (bright.width() as usize, bright.height() as usize);
    let r_out = layout.r_cyl;
    let tr = layout.cyl_rim_t;
    let r_in = r_out - tr;
    let height = p.height;
    let hb = p.rim_bottom;
    let ht = p.rim_top;
    let hi = height - hb - ht;
    let dz = hi / (h - 1) as f32;

    // Wandstärke je Spalte und Zeile (Zeile 0 = unten)
    let mut t = vec![0.0f32; w * h];
    let raw = bright.as_raw();
    for row in 0..h {
        let img_row = h - 1 - row;
        for c in 0..w {
            let mut v = brightness_to_thickness(raw[img_row * w + c], p.t_min, p.t_max, relief);
            if tr - v < 1e-3 {
                v = tr;
            }
            t[row * w + c] = v;
        }
    }
    let th = |c: usize, row: usize| t[row * w + c];
    let z_row = |row: usize| hb + row as f32 * dz;
    let chamfer = |c: usize, row: usize, rim_h: f32| (tr - th(c, row)).min(rim_h * 0.9).max(0.0);

    let m = h + 6;
    let inside = p.relief_inside;
    let profile = move |c: usize, k: usize| -> Rz {
        if inside {
            match k {
                0 => (r_out, 0.0),
                1 => (r_out, height),
                2 => (r_in, height),
                3 => (r_in, height - ht + chamfer(c, h - 1, ht)),
                _ if k < 4 + h => {
                    let row = h - 1 - (k - 4);
                    (r_out - th(c, row), z_row(row))
                }
                _ if k == 4 + h => (r_in, hb - chamfer(c, 0, hb)),
                _ => (r_in, 0.0),
            }
        } else {
            match k {
                0 => (r_out, 0.0),
                1 => (r_out, hb - chamfer(c, 0, hb)),
                _ if k < 2 + h => {
                    let row = k - 2;
                    (r_in + th(c, row), z_row(row))
                }
                _ if k == 2 + h => (r_out, height - ht + chamfer(c, h - 1, ht)),
                _ if k == 3 + h => (r_out, height),
                _ if k == 4 + h => (r_in, height),
                _ => (r_in, 0.0),
            }
        }
    };
    let uv = move |c: usize, _k: usize, pos: [f32; 3]| -> [f32; 2] {
        [c as f32 / w as f32, 1.0 - (pos[2] - hb) / hi]
    };
    let mut mesh = sweep(&SweepSpec {
        columns: w,
        points: m,
        closed: true,
        poles: None,
        seam_duplicate: preview,
        profile: &profile,
        uv: if preview { Some(&uv) } else { None },
    });
    if !preview {
        mesh.weld_and_clean();
    }
    mesh
}

/// Erzeugt das runde Deckel-Lithophan (flache Unterseite, Relief oben).
/// `bright` ist quadratisch (Zeile 0 = hinten/oben im Bild).
pub fn build_lid(
    lp: &LidParams,
    relief: &ReliefParams,
    layout: &Layout,
    bright: &GrayF,
    res: f32,
    preview: bool,
) -> Mesh {
    let r_lid = layout.r_lid;
    let ri = layout.r_lid_image;
    let tr = layout.lid_rim_t;
    let res = res.max(0.05);
    let nr = ((ri / res).ceil() as usize).max(4);
    let ncol = ((TAU * ri / res).round() as usize).max(32);

    let to_uv = move |x: f32, y: f32| [(x + ri) / (2.0 * ri), (ri - y) / (2.0 * ri)];
    let thick = |x: f32, y: f32| {
        let [u, v] = to_uv(x, y);
        let mut t = brightness_to_thickness(sample_bilinear(bright, u, v, false), lp.t_min, lp.t_max, relief);
        if tr - t < 1e-3 {
            t = tr;
        }
        t
    };
    // Werte vorab berechnen
    let mut tv = vec![0.0f32; ncol * nr];
    for c in 0..ncol {
        let a = TAU * c as f32 / ncol as f32;
        let (s, co) = a.sin_cos();
        for j in 0..nr {
            let r = ri * (j + 1) as f32 / nr as f32;
            tv[c * nr + j] = thick(r * co, r * s);
        }
    }
    let t_center = thick(0.0, 0.0);
    let m = nr + 3;
    let profile = |c: usize, k: usize| -> Rz {
        if k < nr {
            (ri * (k + 1) as f32 / nr as f32, tv[c * nr + k])
        } else if k == nr {
            (ri, tr)
        } else if k == nr + 1 {
            (r_lid, tr)
        } else {
            (r_lid, 0.0)
        }
    };
    let uv = move |_c: usize, _k: usize, p: [f32; 3]| to_uv(p[0], p[1]);
    let mut mesh = sweep(&SweepSpec {
        columns: ncol,
        points: m,
        closed: false,
        poles: Some((t_center, 0.0)),
        seam_duplicate: false,
        profile: &profile,
        uv: if preview { Some(&uv) } else { None },
    });
    if !preview {
        mesh.weld_and_clean();
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::imaging::{placeholder, uniform};
    use crate::params::Project;

    #[test]
    fn thickness_mapping_bounds() {
        let r = ReliefParams::default();
        assert!((brightness_to_thickness(0.0, 0.8, 3.0, &r) - 3.0).abs() < 1e-6);
        assert!((brightness_to_thickness(1.0, 0.8, 3.0, &r) - 0.8).abs() < 1e-6);
        let bl = ReliefParams { curve: ThicknessCurve::BeerLambert, attenuation: 1.2 };
        assert!((brightness_to_thickness(0.0, 0.8, 3.0, &bl) - 3.0).abs() < 1e-4);
        assert!((brightness_to_thickness(1.0, 0.8, 3.0, &bl) - 0.8).abs() < 1e-4);
        let mid_lin = brightness_to_thickness(0.5, 0.8, 3.0, &r);
        let mid_bl = brightness_to_thickness(0.5, 0.8, 3.0, &bl);
        assert!(mid_bl < mid_lin);
    }

    fn check_cylinder(project: &Project) {
        let layout = Layout::new(project);
        let (w, h, _) = cylinder_grid(&project.cylinder, 1.0);
        let img = placeholder(w, h);
        let mesh = build_cylinder(&project.cylinder, &project.relief, &layout, &img, false);
        mesh.check_watertight().unwrap();
        let size = mesh.size();
        assert!((size[0] - project.cylinder.diameter).abs() < 0.05, "{size:?}");
        assert!((size[2] - project.cylinder.height).abs() < 1e-3);
        assert!(mesh.signed_volume() > 0.0);
    }

    #[test]
    fn cylinder_inside_relief_watertight() {
        check_cylinder(&Project::default());
    }

    #[test]
    fn cylinder_outside_relief_watertight() {
        let mut p = Project::default();
        p.cylinder.relief_inside = false;
        p.cylinder.repeats = 3;
        check_cylinder(&p);
    }

    #[test]
    fn cylinder_black_image_welds() {
        // komplett schwarz: Bildstärke == Randstärke -> Fasen fallen weg
        let p = Project::default();
        let layout = Layout::new(&p);
        let (w, h, _) = cylinder_grid(&p.cylinder, 2.0);
        let mesh = build_cylinder(&p.cylinder, &p.relief, &layout, &uniform(w, h, 0.0), false);
        mesh.check_watertight().unwrap();
    }

    #[test]
    fn lid_watertight() {
        let p = Project::default();
        let layout = Layout::new(&p);
        let n = lid_grid(&layout, 1.0);
        for img in [placeholder(n, n), uniform(n, n, 0.0), uniform(n, n, 1.0)] {
            let mesh = build_lid(&p.lid, &p.relief, &layout, &img, 1.0, false);
            mesh.check_watertight().unwrap();
            let size = mesh.size();
            assert!((size[0] - 2.0 * layout.r_lid).abs() < 0.1, "{size:?}");
            assert!(mesh.signed_volume() > 0.0);
        }
    }
}
