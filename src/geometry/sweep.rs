//! Rotationskörper mit Profil, das sich pro Winkelspalte ändern darf
//! (für Lithophan-Zylinder, Deckel und Vorschau-Leuchtmittel).

use crate::mesh::Mesh;
use std::f32::consts::TAU;

/// Profilpunkt (Radius, Höhe).
pub type Rz = (f32, f32);

/// Profilfunktion: (Spalte, Profilindex) -> (Radius, Höhe).
pub type ProfileFn<'a> = &'a (dyn Fn(usize, usize) -> Rz + Sync);

/// Texturkoordinate: (Spalte, Profilindex, Position) -> (u, v).
pub type UvFn<'a> = &'a (dyn Fn(usize, usize, [f32; 3]) -> [f32; 2] + Sync);

pub struct SweepSpec<'a> {
    /// Anzahl Winkelspalten über 360°.
    pub columns: usize,
    /// Profilpunkte pro Spalte.
    pub points: usize,
    /// Geschlossenes Profil (Rohr) oder offen zwischen zwei Polen.
    pub closed: bool,
    /// Bei offenem Profil: Höhe des Start- und Endpols auf der Achse.
    pub poles: Option<(f32, f32)>,
    /// Naht doppelt anlegen (für Texturkoordinaten in der Vorschau).
    pub seam_duplicate: bool,
    pub profile: ProfileFn<'a>,
    /// Optionale Texturkoordinate je Punkt: (Spalte, Profilindex, x, y, z).
    pub uv: Option<UvFn<'a>>,
}

pub fn sweep(spec: &SweepSpec) -> Mesh {
    let n = spec.columns.max(3);
    let m = spec.points;
    let vcols = if spec.seam_duplicate { n + 1 } else { n };
    let mut mesh = Mesh::new();
    mesh.positions.reserve(vcols * m + 2);
    let with_uv = spec.uv.is_some();

    for c in 0..vcols {
        let angle = TAU * c as f32 / n as f32;
        let (s, co) = angle.sin_cos();
        let pc = c % n;
        for k in 0..m {
            let (r, z) = (spec.profile)(pc, k);
            let p = [r * co, r * s, z];
            if let Some(uvf) = spec.uv {
                mesh.add_vertex_uv(p, uvf(c, k, p));
            } else {
                mesh.add_vertex(p);
            }
        }
    }
    let vid = |c: usize, k: usize| (c * m + k) as u32;

    let seg = if spec.closed { m } else { m - 1 };
    mesh.triangles.reserve(n * seg * 2 + 2 * n);
    for c in 0..n {
        let c2 = if spec.seam_duplicate { c + 1 } else { (c + 1) % n };
        for k in 0..seg {
            let k2 = (k + 1) % m;
            mesh.add_quad(vid(c, k), vid(c2, k), vid(c2, k2), vid(c, k2));
        }
    }

    if !spec.closed {
        if let Some((z_start, z_end)) = spec.poles {
            let uv_at = |p: [f32; 3]| spec.uv.map(|f| f(0, usize::MAX, p));
            let ps = [0.0, 0.0, z_start];
            let pe = [0.0, 0.0, z_end];
            let a = match uv_at(ps) {
                Some(uv) if with_uv => mesh.add_vertex_uv(ps, uv),
                _ => mesh.add_vertex(ps),
            };
            let b = match uv_at(pe) {
                Some(uv) if with_uv => mesh.add_vertex_uv(pe, uv),
                _ => mesh.add_vertex(pe),
            };
            for c in 0..n {
                let c2 = if spec.seam_duplicate { c + 1 } else { (c + 1) % n };
                mesh.triangles.push([a, vid(c2, 0), vid(c, 0)]);
                mesh.triangles.push([b, vid(c, m - 1), vid(c2, m - 1)]);
            }
        }
    }
    mesh.orient_outward();
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tube_is_watertight() {
        let prof = |_c: usize, k: usize| -> Rz { [(10.0, 0.0), (10.0, 5.0), (8.0, 5.0), (8.0, 0.0)][k] };
        let mesh = sweep(&SweepSpec {
            columns: 64,
            points: 4,
            closed: true,
            poles: None,
            seam_duplicate: false,
            profile: &prof,
            uv: None,
        });
        mesh.check_watertight().unwrap();
        assert!(mesh.signed_volume() > 0.0);
    }

    #[test]
    fn capped_disc_is_watertight() {
        let prof = |_c: usize, k: usize| -> Rz { [(5.0, 2.0), (10.0, 2.0), (10.0, 0.0)][k] };
        let mesh = sweep(&SweepSpec {
            columns: 48,
            points: 3,
            closed: false,
            poles: Some((2.0, 0.0)),
            seam_duplicate: false,
            profile: &prof,
            uv: None,
        });
        mesh.check_watertight().unwrap();
        let exact = std::f64::consts::PI * 100.0 * 2.0;
        assert!((mesh.signed_volume() - exact).abs() / exact < 0.01);
    }
}
