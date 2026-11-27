//! Rotationssymmetrische Bauteile (Ringe, Platten) aus Polar-Zellen.
//!
//! Der Raum wird in Radius-, Höhen- und Winkel-Intervalle zerlegt. Jede Zelle
//! ist voll oder leer; die Oberfläche besteht aus allen Zellflächen zwischen
//! vollen und leeren Zellen. Da alle Flächen auf einem gemeinsamen Gitter
//! liegen, ist das Ergebnis immer wasserdicht.

use crate::mesh::Mesh;
use std::f32::consts::TAU;

/// Periodisches Muster über den Umfang (z. B. Lüftungsschlitze).
#[derive(Clone, Copy, Debug)]
pub struct AngularPattern {
    pub count: u32,
    /// Anteil "an" pro Periode, 0..1.
    pub duty: f32,
    /// Verschiebung in Perioden.
    pub phase: f32,
}

impl AngularPattern {
    fn contains(&self, frac: f32) -> bool {
        let x = (frac * self.count as f32 + self.phase).rem_euclid(1.0);
        x < self.duty
    }
}

#[derive(Clone, Debug)]
struct Region {
    r0: f32,
    r1: f32,
    z0: f32,
    z1: f32,
    pattern: Option<AngularPattern>,
    add: bool,
}

#[derive(Clone, Debug)]
pub struct PolarSolid {
    segments: usize,
    regions: Vec<Region>,
}

impl PolarSolid {
    pub fn new(segments: usize) -> Self {
        Self { segments: segments.max(8), regions: Vec::new() }
    }

    /// Fügt einen vollen Ring hinzu (r0..r1, z0..z1).
    pub fn add(&mut self, r0: f32, r1: f32, z0: f32, z1: f32) -> &mut Self {
        self.regions.push(Region { r0, r1, z0, z1, pattern: None, add: true });
        self
    }

    /// Schneidet einen Ring (optional nur in einem Winkelmuster) heraus.
    pub fn cut(&mut self, r0: f32, r1: f32, z0: f32, z1: f32, pattern: Option<AngularPattern>) -> &mut Self {
        self.regions.push(Region { r0, r1, z0, z1, pattern, add: false });
        self
    }

    pub fn to_mesh(&self) -> Mesh {
        let mut radii: Vec<f32> = Vec::new();
        let mut zs: Vec<f32> = Vec::new();
        for r in &self.regions {
            if r.r1 > r.r0 && r.z1 > r.z0 {
                radii.extend([r.r0.max(0.0), r.r1]);
                zs.extend([r.z0, r.z1]);
            }
        }
        let dedup = |v: &mut Vec<f32>| {
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
        };
        dedup(&mut radii);
        dedup(&mut zs);
        let mut mesh = Mesh::new();
        if radii.len() < 2 || zs.len() < 2 {
            return mesh;
        }
        let ni = self.segments;
        let nj = radii.len() - 1;
        let nk = zs.len() - 1;

        // Zellen belegen (Zellmittelpunkt entscheidet)
        let mut solid = vec![false; ni * nj * nk];
        let cell = |k: usize, j: usize, i: usize| (k * nj + j) * ni + i;
        for k in 0..nk {
            let zc = 0.5 * (zs[k] + zs[k + 1]);
            for j in 0..nj {
                let rc = 0.5 * (radii[j] + radii[j + 1]);
                for i in 0..ni {
                    let frac = (i as f32 + 0.5) / ni as f32;
                    let mut s = false;
                    for r in &self.regions {
                        let inside = rc > r.r0 && rc < r.r1 && zc > r.z0 && zc < r.z1;
                        if inside && r.pattern.is_none_or(|p| p.contains(frac)) {
                            s = r.add;
                        }
                    }
                    solid[cell(k, j, i)] = s;
                }
            }
        }
        let is = |k: isize, j: isize, i: isize| -> bool {
            if k < 0 || k >= nk as isize || j < 0 || j >= nj as isize {
                return false;
            }
            let i = i.rem_euclid(ni as isize) as usize;
            solid[cell(k as usize, j as usize, i)]
        };

        // Gitterpunkte (lazy)
        let mut vid = vec![u32::MAX; (nk + 1) * (nj + 1) * ni];
        let (cos, sin): (Vec<f32>, Vec<f32>) =
            (0..ni).map(|i| TAU * i as f32 / ni as f32).map(|a| (a.cos(), a.sin())).unzip();
        let mut v = |mesh: &mut Mesh, k: usize, j: usize, i: usize| -> u32 {
            let i = if radii[j] == 0.0 { 0 } else { i % ni };
            let idx = (k * (nj + 1) + j) * ni + i;
            if vid[idx] == u32::MAX {
                let r = radii[j];
                vid[idx] = mesh.add_vertex([r * cos[i], r * sin[i], zs[k]]);
            }
            vid[idx]
        };

        let quad = |mesh: &mut Mesh, q: [u32; 4]| {
            if q[0] == q[1] {
                mesh.triangles.push([q[0], q[2], q[3]]);
            } else if q[0] == q[3] {
                mesh.triangles.push([q[0], q[1], q[2]]);
            } else if q[1] == q[2] {
                mesh.triangles.push([q[0], q[1], q[3]]);
            } else if q[2] == q[3] {
                mesh.triangles.push([q[0], q[1], q[2]]);
            } else {
                mesh.add_quad(q[0], q[1], q[2], q[3]);
            }
        };

        for k in 0..nk {
            for j in 0..nj {
                for i in 0..ni {
                    if !solid[cell(k, j, i)] {
                        continue;
                    }
                    let (ki, ji, ii) = (k as isize, j as isize, i as isize);
                    let i1 = i + 1;
                    // oben (+z)
                    if !is(ki + 1, ji, ii) {
                        let q = [v(&mut mesh, k + 1, j, i), v(&mut mesh, k + 1, j + 1, i), v(&mut mesh, k + 1, j + 1, i1), v(&mut mesh, k + 1, j, i1)];
                        quad(&mut mesh, q);
                    }
                    // unten (-z)
                    if !is(ki - 1, ji, ii) {
                        let q = [v(&mut mesh, k, j, i), v(&mut mesh, k, j, i1), v(&mut mesh, k, j + 1, i1), v(&mut mesh, k, j + 1, i)];
                        quad(&mut mesh, q);
                    }
                    // außen (+r)
                    if !is(ki, ji + 1, ii) {
                        let q = [v(&mut mesh, k, j + 1, i), v(&mut mesh, k, j + 1, i1), v(&mut mesh, k + 1, j + 1, i1), v(&mut mesh, k + 1, j + 1, i)];
                        quad(&mut mesh, q);
                    }
                    // innen (-r)
                    if radii[j] > 0.0 && !is(ki, ji - 1, ii) {
                        let q = [v(&mut mesh, k, j, i), v(&mut mesh, k + 1, j, i), v(&mut mesh, k + 1, j, i1), v(&mut mesh, k, j, i1)];
                        quad(&mut mesh, q);
                    }
                    // Seitenfläche bei θ_{i+1} (+θ)
                    if !is(ki, ji, ii + 1) {
                        let q = [v(&mut mesh, k, j, i1), v(&mut mesh, k + 1, j, i1), v(&mut mesh, k + 1, j + 1, i1), v(&mut mesh, k, j + 1, i1)];
                        quad(&mut mesh, q);
                    }
                    // Seitenfläche bei θ_i (-θ)
                    if !is(ki, ji, ii - 1) {
                        let q = [v(&mut mesh, k, j, i), v(&mut mesh, k, j + 1, i), v(&mut mesh, k + 1, j + 1, i), v(&mut mesh, k + 1, j, i)];
                        quad(&mut mesh, q);
                    }
                }
            }
        }
        mesh.orient_outward();
        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn simple_ring_volume() {
        let mut s = PolarSolid::new(360);
        s.add(10.0, 20.0, 0.0, 5.0);
        let m = s.to_mesh();
        m.check_watertight().unwrap();
        let exact = PI * (400.0 - 100.0) * 5.0;
        let v = m.signed_volume();
        assert!((v - exact).abs() / exact < 0.001, "{v} vs {exact}");
    }

    #[test]
    fn disc_with_center() {
        let mut s = PolarSolid::new(64);
        s.add(0.0, 10.0, 0.0, 2.0);
        let m = s.to_mesh();
        m.check_watertight().unwrap();
        assert!(m.signed_volume() > 0.0);
    }

    #[test]
    fn plate_with_groove_and_vents() {
        let mut s = PolarSolid::new(300);
        s.add(20.0, 55.0, 0.0, 3.0)
            .add(46.0, 48.0, 3.0, 9.0)
            .add(51.0, 55.0, 3.0, 9.0)
            .cut(30.0, 44.0, 0.0, 3.0, Some(AngularPattern { count: 8, duty: 0.5, phase: 0.0 }));
        let m = s.to_mesh();
        m.check_watertight().unwrap();
        let full = PI * (55.0f64.powi(2) - 20.0f64.powi(2)) * 3.0
            + PI * (48.0f64.powi(2) - 46.0f64.powi(2)) * 6.0
            + PI * (55.0f64.powi(2) - 51.0f64.powi(2)) * 6.0;
        let vents = 0.5 * PI * (44.0f64.powi(2) - 30.0f64.powi(2)) * 3.0;
        let exact = full - vents;
        let v = m.signed_volume();
        assert!((v - exact).abs() / exact < 0.01, "{v} vs {exact}");
    }
}
