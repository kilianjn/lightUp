//! Indiziertes Dreiecksnetz, Prüfungen (wasserdicht / Volumen) und STL-Export.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    /// Texturkoordinaten für die Vorschau (leer oder gleich lang wie `positions`).
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_vertex(&mut self, p: [f32; 3]) -> u32 {
        self.positions.push(p);
        (self.positions.len() - 1) as u32
    }

    pub fn add_vertex_uv(&mut self, p: [f32; 3], uv: [f32; 2]) -> u32 {
        self.positions.push(p);
        self.uvs.push(uv);
        (self.positions.len() - 1) as u32
    }

    /// Viereck a-b-c-d (gegen den Uhrzeigersinn = Normale zum Betrachter).
    pub fn add_quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.triangles.push([a, b, c]);
        self.triangles.push([a, c, d]);
    }

    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    pub fn bbox(&self) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in &self.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    pub fn size(&self) -> [f32; 3] {
        let (lo, hi) = self.bbox();
        [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
    }

    /// Vorzeichenbehaftetes Volumen (positiv bei nach außen zeigenden Normalen).
    pub fn signed_volume(&self) -> f64 {
        let mut v = 0.0f64;
        for t in &self.triangles {
            let a = self.positions[t[0] as usize].map(|x| x as f64);
            let b = self.positions[t[1] as usize].map(|x| x as f64);
            let c = self.positions[t[2] as usize].map(|x| x as f64);
            v += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
        v / 6.0
    }

    /// Dreht die Umlaufrichtung aller Dreiecke um.
    pub fn flip_winding(&mut self) {
        for t in &mut self.triangles {
            t.swap(1, 2);
        }
    }

    /// Sorgt dafür, dass die Normalen nach außen zeigen.
    pub fn orient_outward(&mut self) {
        if self.signed_volume() < 0.0 {
            self.flip_winding();
        }
    }

    pub fn translate(&mut self, d: [f32; 3]) {
        for p in &mut self.positions {
            p[0] += d[0];
            p[1] += d[1];
            p[2] += d[2];
        }
    }

    /// Fügt ein anderes Netz hinzu.
    pub fn append(&mut self, other: &Mesh) {
        let base = self.positions.len() as u32;
        let with_uv = !self.uvs.is_empty() || self.positions.is_empty();
        self.positions.extend_from_slice(&other.positions);
        if with_uv && other.uvs.len() == other.positions.len() {
            self.uvs.extend_from_slice(&other.uvs);
        } else {
            self.uvs.clear();
        }
        self.triangles
            .extend(other.triangles.iter().map(|t| [t[0] + base, t[1] + base, t[2] + base]));
    }

    /// Verschmilzt Punkte mit identischer Position und entfernt dabei
    /// entartete Dreiecke sowie unbenutzte Punkte.
    pub fn weld_and_clean(&mut self) {
        let mut map: HashMap<[u32; 3], u32> = HashMap::with_capacity(self.positions.len());
        let mut remap = vec![0u32; self.positions.len()];
        let mut new_pos = Vec::with_capacity(self.positions.len());
        let mut new_uv = Vec::new();
        let has_uv = self.uvs.len() == self.positions.len();
        for (i, p) in self.positions.iter().enumerate() {
            // -0.0 und 0.0 gleich behandeln
            let key = [(p[0] + 0.0).to_bits(), (p[1] + 0.0).to_bits(), (p[2] + 0.0).to_bits()];
            let idx = *map.entry(key).or_insert_with(|| {
                new_pos.push(*p);
                if has_uv {
                    new_uv.push(self.uvs[i]);
                }
                (new_pos.len() - 1) as u32
            });
            remap[i] = idx;
        }
        self.positions = new_pos;
        self.uvs = new_uv;
        self.triangles = self
            .triangles
            .iter()
            .map(|t| [remap[t[0] as usize], remap[t[1] as usize], remap[t[2] as usize]])
            .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
            .collect();
        self.remove_unused();
    }

    /// Entfernt Punkte, die von keinem Dreieck benutzt werden.
    pub fn remove_unused(&mut self) {
        let mut used = vec![u32::MAX; self.positions.len()];
        let mut new_pos = Vec::with_capacity(self.positions.len());
        let mut new_uv = Vec::new();
        let has_uv = self.uvs.len() == self.positions.len();
        for t in &mut self.triangles {
            for v in t.iter_mut() {
                let old = *v as usize;
                if used[old] == u32::MAX {
                    used[old] = new_pos.len() as u32;
                    new_pos.push(self.positions[old]);
                    if has_uv {
                        new_uv.push(self.uvs[old]);
                    }
                }
                *v = used[old];
            }
        }
        self.positions = new_pos;
        self.uvs = new_uv;
    }

    /// Prüft, ob das Netz geschlossen und konsistent orientiert ist:
    /// jede gerichtete Kante kommt genau einmal vor, ihre Gegenkante ebenfalls.
    pub fn check_watertight(&self) -> Result<(), String> {
        let mut edges: HashMap<(u32, u32), u32> = HashMap::with_capacity(self.triangles.len() * 3);
        for t in &self.triangles {
            for k in 0..3 {
                let a = t[k];
                let b = t[(k + 1) % 3];
                if a == b {
                    return Err("entartetes Dreieck".into());
                }
                *edges.entry((a, b)).or_insert(0) += 1;
            }
        }
        for (&(a, b), &n) in &edges {
            if n != 1 {
                return Err(format!("Kante {a}-{b} kommt {n}-mal in gleicher Richtung vor"));
            }
            match edges.get(&(b, a)) {
                Some(1) => {}
                Some(m) => return Err(format!("Gegenkante {b}-{a} kommt {m}-mal vor")),
                None => {
                    let p = self.positions[a as usize];
                    return Err(format!(
                        "offene Kante {a}-{b} bei ({:.2}, {:.2}, {:.2})",
                        p[0], p[1], p[2]
                    ));
                }
            }
        }
        Ok(())
    }

    /// Schreibt eine binäre STL-Datei.
    pub fn write_stl(&self, path: &Path, name: &str) -> std::io::Result<()> {
        let file = std::fs::File::create(path)?;
        let mut w = std::io::BufWriter::with_capacity(1 << 20, file);
        self.write_stl_to(&mut w, name)?;
        w.flush()
    }

    pub fn write_stl_to<W: Write>(&self, w: &mut W, name: &str) -> std::io::Result<()> {
        let mut header = [b' '; 80];
        let text = format!("lightUp Lithophan: {name}");
        let bytes = text.as_bytes();
        let n = bytes.len().min(80);
        header[..n].copy_from_slice(&bytes[..n]);
        w.write_all(&header)?;
        w.write_all(&(self.triangles.len() as u32).to_le_bytes())?;
        let mut buf = [0u8; 50];
        for t in &self.triangles {
            let a = self.positions[t[0] as usize];
            let b = self.positions[t[1] as usize];
            let c = self.positions[t[2] as usize];
            let n = normal(a, b, c);
            let vals = [n, a, b, c];
            let mut o = 0;
            for v in vals {
                for x in v {
                    buf[o..o + 4].copy_from_slice(&x.to_le_bytes());
                    o += 4;
                }
            }
            buf[48] = 0;
            buf[49] = 0;
            w.write_all(&buf)?;
        }
        Ok(())
    }
}

pub fn normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if l > 0.0 {
        [n[0] / l, n[1] / l, n[2] / l]
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// Liest eine binäre STL-Datei (für Tests).
pub fn read_stl_triangle_count(path: &Path) -> std::io::Result<u32> {
    let data = std::fs::read(path)?;
    if data.len() < 84 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "zu kurz"));
    }
    let n = u32::from_le_bytes([data[80], data[81], data[82], data[83]]);
    if data.len() != 84 + n as usize * 50 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "Länge passt nicht"));
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Mesh {
        let mut m = Mesh::new();
        let p = |x, y, z| [x as f32, y as f32, z as f32];
        let v: Vec<u32> = [
            p(0, 0, 0),
            p(1, 0, 0),
            p(1, 1, 0),
            p(0, 1, 0),
            p(0, 0, 1),
            p(1, 0, 1),
            p(1, 1, 1),
            p(0, 1, 1),
        ]
        .into_iter()
        .map(|q| m.add_vertex(q))
        .collect();
        m.add_quad(v[0], v[3], v[2], v[1]);
        m.add_quad(v[4], v[5], v[6], v[7]);
        m.add_quad(v[0], v[1], v[5], v[4]);
        m.add_quad(v[1], v[2], v[6], v[5]);
        m.add_quad(v[2], v[3], v[7], v[6]);
        m.add_quad(v[3], v[0], v[4], v[7]);
        m
    }

    #[test]
    fn cube_is_watertight_with_unit_volume() {
        let m = cube();
        m.check_watertight().unwrap();
        assert!((m.signed_volume() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn stl_roundtrip_size() {
        let m = cube();
        let mut buf = Vec::new();
        m.write_stl_to(&mut buf, "cube").unwrap();
        assert_eq!(buf.len(), 84 + 12 * 50);
    }

    #[test]
    fn weld_merges_duplicates() {
        let mut m = cube();
        // doppelten Punkt erzeugen und ein Dreieck darauf umbiegen
        let dup = m.add_vertex([0.0, 0.0, 0.0]);
        m.triangles[0][0] = dup;
        m.weld_and_clean();
        assert_eq!(m.positions.len(), 8);
        m.check_watertight().unwrap();
    }
}
