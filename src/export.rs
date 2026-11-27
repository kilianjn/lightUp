//! Export aller Teile in einen Ordner: STL-Dateien, Projektdatei und Anleitung.

use crate::geometry::{generate, ImageCache, ImageInputs, Quality};
use crate::params::{Layout, Project};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ExportReport {
    pub files: Vec<PathBuf>,
    pub notes: Vec<String>,
}

/// Erzeugt alle Teile in Export-Auflösung und schreibt sie nach `dir`.
pub fn export_all(
    project: &Project,
    inputs: &ImageInputs,
    dir: &Path,
    progress: &dyn Fn(&str),
) -> Result<ExportReport, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    progress("Erzeuge Geometrie in voller Auflösung …");
    let mut cache = ImageCache::default();
    let generated = generate(project, inputs, &mut cache, Quality::Export)?;
    let stem = project.file_stem();
    let mut files = Vec::new();
    let mut notes = Vec::new();

    for part in &generated.parts {
        let Some(suffix) = part.kind.file_suffix() else { continue };
        if let Err(e) = part.mesh.check_watertight() {
            notes.push(format!("{}: Netz nicht geschlossen ({e})", part.kind.label()));
        }
        let path = dir.join(format!("{stem}_{suffix}.stl"));
        progress(&format!(
            "Schreibe {} ({} Dreiecke) …",
            path.file_name().unwrap_or_default().to_string_lossy(),
            part.mesh.triangle_count()
        ));
        part.mesh
            .write_stl(&path, part.kind.label())
            .map_err(|e| format!("{}: {e}", path.display()))?;
        files.push(path);
    }

    let proj_path = dir.join(format!("{stem}_projekt.json"));
    project.save(&proj_path)?;
    files.push(proj_path);

    let info_path = dir.join(format!("{stem}_anleitung.txt"));
    std::fs::write(&info_path, instructions(project, &generated.layout, &generated.parts))
        .map_err(|e| format!("{}: {e}", info_path.display()))?;
    files.push(info_path);

    progress("Export abgeschlossen.");
    Ok(ExportReport { files, notes })
}

/// Montage- und Druckanleitung mit allen wichtigen Maßen.
pub fn instructions(p: &Project, l: &Layout, parts: &[crate::geometry::Part]) -> String {
    let mut s = String::new();
    let stem = p.file_stem();
    let _ = writeln!(s, "lightUp – Lithophan-Lampe \"{}\"", p.name);
    let _ = writeln!(s, "==========================================\n");
    let _ = writeln!(s, "TEILE");
    for part in parts {
        if let Some(suf) = part.kind.file_suffix() {
            let sz = part.mesh.size();
            let _ = writeln!(
                s,
                "  - {stem}_{suf}.stl  {}  ({:.1} x {:.1} x {:.1} mm, {} Dreiecke)",
                part.kind.label(),
                sz[0],
                sz[1],
                sz[2],
                part.mesh.triangle_count()
            );
        }
    }
    let c = &p.cylinder;
    let _ = writeln!(s, "\nMASSE");
    let _ = writeln!(s, "  Zylinder: Ø{:.1} mm außen, Höhe {:.1} mm, Bildhöhe {:.1} mm", c.diameter, c.height, c.image_height());
    let _ = writeln!(s, "  Wandstärke Bild: {:.2} – {:.2} mm, Rand {:.2} mm", c.t_min, c.t_max, l.cyl_rim_t);
    let _ = writeln!(s, "  Nut: {:.2} mm breit (Spiel {:.2} mm je Seite)", l.r_groove_out - l.r_groove_in, p.fit.clearance);
    let _ = writeln!(s, "  Sockelplatte/Deckelring: Ø{:.1} mm außen", 2.0 * l.r_outer);
    let _ = writeln!(s, "  Fassungsloch: Ø{:.1} mm", p.plate.hole_diameter);
    if p.lid.enabled {
        let _ = writeln!(s, "  Deckel: Ø{:.1} mm, Bild Ø{:.1} mm, Lichtöffnung Ø{:.1} mm", 2.0 * l.r_lid, 2.0 * l.r_lid_image, 2.0 * l.r_inner_wall);
    }
    if let Some((r_in, _, _)) = l.adapter {
        let _ = writeln!(s, "  Fassungs-Adapterring: Innenloch Ø{:.1} mm", 2.0 * r_in);
    }
    let _ = writeln!(s, "  Gesamthöhe zusammengebaut: ca. {:.1} mm", l.z_top);

    let _ = writeln!(s, "\nDRUCKHINWEISE");
    let _ = writeln!(s, "  - Lithophan-Teile in Weiß drucken, 100 % Füllung (bzw. genug Wandlinien),");
    let _ = writeln!(s, "    Schichthöhe 0,1–0,15 mm, keine Stützstrukturen nötig.");
    let _ = writeln!(s, "  - Zylinder stehend drucken (so wie exportiert), ggf. mit Brim.");
    let _ = writeln!(s, "  - Deckel flach drucken, Relief nach oben.");
    let _ = writeln!(s, "  - Deckelring so drucken wie exportiert (Nut unten, wird überbrückt).");
    let _ = writeln!(s, "  - Sockelplatte/Ringe gern in PETG (wärmebeständiger als PLA).");
    let _ = writeln!(s, "  - Fassungsloch vor dem Druck an die eigene Fassung anpassen (Gewinde messen!).");

    let _ = writeln!(s, "\nMONTAGE");
    let mut n = 1;
    let mut step = |s: &mut String, t: &str| {
        let _ = writeln!(s, "  {n}. {t}");
        n += 1;
    };
    if l.adapter.is_some() {
        step(&mut s, "Fassungs-Adapterring mit dem Zapfen nach unten in das Loch der Sockelplatte setzen.");
    }
    step(&mut s, "Schraubring der Fassung abschrauben, Sockelplatte (Nut nach oben) über das Gewinde stecken.");
    step(&mut s, "Schraubring wieder aufschrauben und die Platte damit festklemmen.");
    step(&mut s, "LED-Leuchtmittel einschrauben (keine Glühbirne – Wärme!).");
    step(&mut s, "Lithophan-Zylinder in die Nut der Sockelplatte stecken.");
    step(&mut s, "Deckelring mit der Nut nach unten auf den oberen Zylinderrand stecken.");
    if p.lid.enabled {
        step(&mut s, "Deckel-Lithophan (Relief nach oben) in die Aussparung des Deckelrings legen.");
    }
    let _ = writeln!(s, "\n  Sitzt die Nut zu stramm/locker: Spiel in den Passungs-Einstellungen anpassen.");

    if !l.warnings.is_empty() {
        let _ = writeln!(s, "\nHINWEISE");
        for w in &l.warnings {
            let _ = writeln!(s, "  - {w}");
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::read_stl_triangle_count;

    #[test]
    fn export_writes_all_files() {
        let dir = std::env::temp_dir().join(format!("lightup_test_{}", std::process::id()));
        let mut p = Project { name: "Test Lampe".into(), ..Default::default() };
        p.cylinder.resolution = 1.0;
        p.lid.resolution = 1.0;
        p.adapter.enabled = true;
        let rep = export_all(&p, &ImageInputs::default(), &dir, &|_| {}).unwrap();
        assert!(rep.notes.is_empty(), "{:?}", rep.notes);
        assert_eq!(rep.files.len(), 7);
        for f in &rep.files {
            assert!(f.exists());
            if f.extension().is_some_and(|e| e == "stl") {
                assert!(read_stl_triangle_count(f).unwrap() > 100);
            }
        }
        assert!(dir.join("Test_Lampe_zylinder.stl").exists());
        let loaded = Project::load(&dir.join("Test_Lampe_projekt.json")).unwrap();
        assert_eq!(loaded, p);
        std::fs::remove_dir_all(&dir).ok();
    }
}
