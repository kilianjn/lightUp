//! Alle einstellbaren Parameter eines Lampenprojekts und die daraus
//! abgeleiteten Maße (Radien, Höhen, Positionen im Zusammenbau).
//!
//! Alle Längen sind in Millimetern.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Wie das Bild in die Zielfläche eingepasst wird.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum FitMode {
    /// Bild wird verzerrt, bis es die Fläche exakt füllt.
    Stretch,
    /// Bild füllt die Fläche, Überstand wird abgeschnitten.
    Cover,
    /// Bild passt komplett hinein, Rest wird mit Hintergrund gefüllt.
    Contain,
}

impl FitMode {
    pub const ALL: [FitMode; 3] = [FitMode::Cover, FitMode::Contain, FitMode::Stretch];
    pub fn label(self) -> &'static str {
        match self {
            FitMode::Stretch => "Strecken",
            FitMode::Cover => "Füllen (zuschneiden)",
            FitMode::Contain => "Einpassen (mit Rand)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Rotation {
    R0,
    R90,
    R180,
    R270,
}

impl Rotation {
    pub const ALL: [Rotation; 4] = [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270];
    pub fn label(self) -> &'static str {
        match self {
            Rotation::R0 => "0°",
            Rotation::R90 => "90°",
            Rotation::R180 => "180°",
            Rotation::R270 => "270°",
        }
    }
}

/// Zuordnung Helligkeit -> Wandstärke.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum ThicknessCurve {
    /// Wandstärke linear zur Helligkeit (klassisch).
    Linear,
    /// Lichtdurchlässigkeit linear zur Helligkeit (Beer-Lambert,
    /// physikalisch korrekter, mehr Zeichnung in den Lichtern).
    BeerLambert,
}

impl ThicknessCurve {
    pub const ALL: [ThicknessCurve; 2] = [ThicknessCurve::Linear, ThicknessCurve::BeerLambert];
    pub fn label(self) -> &'static str {
        match self {
            ThicknessCurve::Linear => "Linear",
            ThicknessCurve::BeerLambert => "Physikalisch (Beer-Lambert)",
        }
    }
}

/// Bildbearbeitung für ein Lithophan-Bild.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct ImageAdjust {
    pub rotation: Rotation,
    pub mirror_h: bool,
    pub mirror_v: bool,
    pub fit: FitMode,
    /// Zoom (1 = kein Zoom).
    pub zoom: f32,
    /// Bildausschnitt verschieben, -1..1.
    pub offset_x: f32,
    pub offset_y: f32,
    /// Hintergrund beim Einpassen: hell (dünn) oder dunkel (dick).
    pub pad_light: bool,
    /// -1..1
    pub brightness: f32,
    /// -1..1 (Faktor 0.25..4)
    pub contrast: f32,
    /// 0.2..5, >1 hellt Mitteltöne auf
    pub gamma: f32,
    /// Tonwertkorrektur 0..1
    pub black_point: f32,
    pub white_point: f32,
    /// Automatische Tonwertspreizung (0,5 % / 99,5 %).
    pub auto_levels: bool,
    /// Histogrammausgleich 0..1
    pub equalize: f32,
    /// Weichzeichnen / Entrauschen (Radius in mm).
    pub blur_mm: f32,
    /// Schärfen (Unscharf maskieren), Stärke 0..3.
    pub sharpen: f32,
    /// Schärferadius in mm.
    pub sharpen_radius_mm: f32,
    /// Negativ (hell wird dick).
    pub invert: bool,
}

impl Default for ImageAdjust {
    fn default() -> Self {
        Self {
            rotation: Rotation::R0,
            mirror_h: false,
            mirror_v: false,
            fit: FitMode::Cover,
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            pad_light: true,
            brightness: 0.0,
            contrast: 0.0,
            gamma: 1.0,
            black_point: 0.0,
            white_point: 1.0,
            auto_levels: false,
            equalize: 0.0,
            blur_mm: 0.0,
            sharpen: 0.0,
            sharpen_radius_mm: 0.8,
            invert: false,
        }
    }
}

/// Material / Relief-Abbildung, gilt für Zylinder und Deckel.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct ReliefParams {
    pub curve: ThicknessCurve,
    /// Lichtdämpfung des Filaments in 1/mm (weißes PLA ca. 0,8–1,5).
    pub attenuation: f32,
}

impl Default for ReliefParams {
    fn default() -> Self {
        Self { curve: ThicknessCurve::Linear, attenuation: 1.1 }
    }
}

/// Der Lithophan-Zylinder (Lampenschirm).
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct CylinderParams {
    /// Außendurchmesser im Randbereich (Passmaß für die Nuten).
    pub diameter: f32,
    /// Gesamthöhe inklusive Ränder.
    pub height: f32,
    /// Höhe des massiven Rands unten (steckt in der Sockelplatte).
    pub rim_bottom: f32,
    /// Höhe des massiven Rands oben (steckt im Deckelring).
    pub rim_top: f32,
    /// Wandstärke der Ränder (mind. = max. Bildstärke).
    pub rim_thickness: f32,
    /// Minimale Wandstärke (hellste Bildstelle).
    pub t_min: f32,
    /// Maximale Wandstärke (dunkelste Bildstelle).
    pub t_max: f32,
    /// Relief innen (außen glatt) oder außen.
    pub relief_inside: bool,
    /// Wie oft das Bild rundherum wiederholt wird.
    pub repeats: u32,
    /// Auflösung beim Export (mm pro Bildpunkt).
    pub resolution: f32,
}

impl Default for CylinderParams {
    fn default() -> Self {
        Self {
            diameter: 100.0,
            height: 150.0,
            rim_bottom: 8.0,
            rim_top: 7.0,
            rim_thickness: 3.0,
            t_min: 0.8,
            t_max: 3.0,
            relief_inside: true,
            repeats: 1,
            resolution: 0.25,
        }
    }
}

impl CylinderParams {
    pub fn effective_rim_thickness(&self) -> f32 {
        self.rim_thickness.max(self.t_max)
    }
    pub fn image_height(&self) -> f32 {
        (self.height - self.rim_bottom - self.rim_top).max(1.0)
    }
    /// Breite einer Bildwiederholung in mm (Umfang / Wiederholungen).
    pub fn image_width(&self) -> f32 {
        std::f32::consts::PI * self.diameter / self.repeats.max(1) as f32
    }
}

/// Deckel-Lithophan (runde Platte oben, eigenes Bild).
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct LidParams {
    pub enabled: bool,
    pub t_min: f32,
    pub t_max: f32,
    /// Stärke des massiven Auflagerands.
    pub rim_thickness: f32,
    pub resolution: f32,
}

impl Default for LidParams {
    fn default() -> Self {
        Self { enabled: true, t_min: 0.8, t_max: 3.0, rim_thickness: 3.0, resolution: 0.25 }
    }
}

impl LidParams {
    pub fn effective_rim_thickness(&self) -> f32 {
        self.rim_thickness.max(self.t_max)
    }
}

/// Fassungstypen mit typischen Maßen. Immer nachmessen!
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum SocketPreset {
    E27,
    E14,
    Custom,
}

impl SocketPreset {
    pub const ALL: [SocketPreset; 3] = [SocketPreset::E27, SocketPreset::E14, SocketPreset::Custom];
    pub fn label(self) -> &'static str {
        match self {
            SocketPreset::E27 => "E27 (Außengewinde ~40 mm)",
            SocketPreset::E14 => "E14 (Außengewinde ~28 mm)",
            SocketPreset::Custom => "Benutzerdefiniert",
        }
    }
    /// (Lochdurchmesser, Schraubring-Außendurchmesser, Birnen-Ø, Birnenlänge über Fassung)
    pub fn defaults(self) -> Option<(f32, f32, f32, f32)> {
        match self {
            SocketPreset::E27 => Some((40.5, 54.0, 60.0, 85.0)),
            SocketPreset::E14 => Some((29.0, 40.0, 45.0, 60.0)),
            SocketPreset::Custom => None,
        }
    }
}

/// Sockelplatte: wird mit dem Schraubring der Fassung festgeklemmt,
/// der Zylinder steckt in ihrer Nut.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct PlateParams {
    pub socket: SocketPreset,
    /// Loch für das Fassungsgewinde.
    pub hole_diameter: f32,
    /// Außendurchmesser des Schraubrings (Klemmfläche bleibt geschlossen).
    pub clamp_diameter: f32,
    pub thickness: f32,
    pub vents: bool,
    pub vent_count: u32,
    /// Anteil der Öffnung am Umfang (0.2..0.8).
    pub vent_fraction: f32,
    /// Für Vorschau und Passprüfung: Leuchtmittel.
    pub bulb_diameter: f32,
    pub bulb_length: f32,
}

impl Default for PlateParams {
    fn default() -> Self {
        Self {
            socket: SocketPreset::E27,
            hole_diameter: 40.5,
            clamp_diameter: 54.0,
            thickness: 3.0,
            vents: true,
            vent_count: 8,
            vent_fraction: 0.5,
            bulb_diameter: 60.0,
            bulb_length: 85.0,
        }
    }
}

impl PlateParams {
    pub fn apply_preset(&mut self) {
        if let Some((hole, clamp, bulb_d, bulb_l)) = self.socket.defaults() {
            self.hole_diameter = hole;
            self.clamp_diameter = clamp;
            self.bulb_diameter = bulb_d;
            self.bulb_length = bulb_l;
        }
    }
}

/// Passungen der Nuten und Ringe.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct FitParams {
    /// Spiel pro Seite (radial) zwischen Zylinderrand und Nut.
    pub clearance: f32,
    /// Wandstärke der Nutwände und Ringe.
    pub wall: f32,
    /// Nuttiefe in der Sockelplatte.
    pub groove_depth_bottom: f32,
    /// Nuttiefe im Deckelring.
    pub groove_depth_top: f32,
    /// Stärke des Deckelring-Stegs, auf dem der Deckel liegt.
    pub flange: f32,
}

impl Default for FitParams {
    fn default() -> Self {
        Self { clearance: 0.2, wall: 2.0, groove_depth_bottom: 6.0, groove_depth_top: 5.0, flange: 2.0 }
    }
}

/// Optionaler Fassungs-Adapterring (Reduzierring), z. B. Platte für E27
/// mit E14-Fassung nutzen.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct AdapterParams {
    pub enabled: bool,
    /// Innenloch (kleinere Fassung).
    pub inner_diameter: f32,
    /// Bundbreite über dem Plattenloch.
    pub collar_width: f32,
    pub collar_thickness: f32,
}

impl Default for AdapterParams {
    fn default() -> Self {
        Self { enabled: false, inner_diameter: 29.0, collar_width: 5.0, collar_thickness: 2.0 }
    }
}

/// Ein komplettes Lampenprojekt.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Project {
    pub name: String,
    pub cylinder_image: Option<PathBuf>,
    pub lid_image: Option<PathBuf>,
    pub cylinder_adjust: ImageAdjust,
    pub lid_adjust: ImageAdjust,
    pub relief: ReliefParams,
    pub cylinder: CylinderParams,
    pub lid: LidParams,
    pub plate: PlateParams,
    pub fit: FitParams,
    pub adapter: AdapterParams,
    /// Auflösung der Live-Vorschau (mm pro Bildpunkt).
    pub preview_resolution: f32,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            name: "lampe".into(),
            cylinder_image: None,
            lid_image: None,
            cylinder_adjust: ImageAdjust::default(),
            lid_adjust: ImageAdjust::default(),
            relief: ReliefParams::default(),
            cylinder: CylinderParams::default(),
            lid: LidParams::default(),
            plate: PlateParams::default(),
            fit: FitParams::default(),
            adapter: AdapterParams::default(),
            preview_resolution: 0.6,
        }
    }
}

impl Project {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("Projektdatei fehlerhaft: {e}"))
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Dateinamen-taugliche Version des Projektnamens.
    pub fn file_stem(&self) -> String {
        let s: String = self
            .name
            .trim()
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        if s.is_empty() { "lampe".into() } else { s }
    }
}

/// Aus den Parametern abgeleitete Maße aller Teile.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// Außenradius Zylinder (Randbereich).
    pub r_cyl: f32,
    pub cyl_rim_t: f32,
    /// Nut: innen / außen.
    pub r_groove_in: f32,
    pub r_groove_out: f32,
    /// Außenradius Sockelplatte und Deckelring.
    pub r_outer: f32,
    /// Innenradius der inneren Nutwand = Lichtöffnung des Deckelrings.
    pub r_inner_wall: f32,
    pub r_hole: f32,
    /// Lüftungsschlitze: Radienbereich (falls Platz).
    pub vent_band: Option<(f32, f32)>,
    /// Deckel: Außenradius und Bildradius.
    pub r_lid: f32,
    pub r_lid_image: f32,
    pub lid_rim_t: f32,
    /// Höhen.
    pub plate_t: f32,
    pub groove_bottom: f32,
    pub groove_top: f32,
    pub flange: f32,
    pub ring_height: f32,
    /// Z-Position der Teile im Zusammenbau.
    pub z_cylinder: f32,
    pub z_ring: f32,
    pub z_lid: f32,
    pub z_top: f32,
    /// Fassungsadapter (falls aktiv): Innen-, Zapfen-, Bundradius.
    pub adapter: Option<(f32, f32, f32)>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

impl Layout {
    pub fn new(p: &Project) -> Self {
        let c = &p.cylinder;
        let f = &p.fit;
        let mut warnings = Vec::new();
        let mut errors = Vec::new();

        let r_cyl = c.diameter * 0.5;
        let cyl_rim_t = c.effective_rim_thickness();
        let r_groove_out = r_cyl + f.clearance;
        let r_groove_in = r_cyl - cyl_rim_t - f.clearance;
        let r_outer = r_groove_out + f.wall;
        let r_inner_wall = r_groove_in - f.wall;
        let r_hole = p.plate.hole_diameter * 0.5;

        if c.t_min >= c.t_max {
            errors.push("Zylinder: minimale Wandstärke muss kleiner als die maximale sein.".into());
        }
        if c.t_min < 0.6 {
            warnings.push(format!(
                "Zylinder: minimale Wandstärke {:.2} mm ist sehr dünn (empfohlen ≥ 0,6 mm).",
                c.t_min
            ));
        }
        if c.rim_thickness < c.t_max {
            warnings.push(format!(
                "Randstärke wird auf die maximale Bildstärke {:.2} mm angehoben.",
                c.t_max
            ));
        }
        if c.rim_bottom < f.groove_depth_bottom {
            warnings.push(format!(
                "Unterer Rand ({:.1} mm) ist niedriger als die Nuttiefe ({:.1} mm): Bild verschwindet teilweise in der Nut.",
                c.rim_bottom, f.groove_depth_bottom
            ));
        }
        if c.rim_top < f.groove_depth_top {
            warnings.push(format!(
                "Oberer Rand ({:.1} mm) ist niedriger als die Nuttiefe des Deckelrings ({:.1} mm).",
                c.rim_top, f.groove_depth_top
            ));
        }
        if c.height - c.rim_bottom - c.rim_top < 10.0 {
            errors.push("Zylinder: Bildhöhe zu klein (Höhe minus Ränder < 10 mm).".into());
        }
        if r_hole + 2.0 > r_inner_wall {
            errors.push(format!(
                "Fassungsloch Ø{:.1} mm passt nicht in den Zylinder (Innenwand Ø{:.1} mm). Durchmesser vergrößern.",
                p.plate.hole_diameter,
                2.0 * r_inner_wall
            ));
        }

        // Lüftung: zwischen Klemmfläche des Schraubrings und innerer Nutwand.
        let v0 = (p.plate.clamp_diameter * 0.5 + 1.5).max(r_hole + 3.0);
        let v1 = r_inner_wall - 2.0;
        let vent_band = if p.plate.vents && p.plate.vent_count > 0 {
            if v1 - v0 >= 3.0 {
                Some((v0, v1))
            } else {
                warnings.push(
                    "Kein Platz für Lüftungsschlitze zwischen Schraubring und Zylinder.".into(),
                );
                None
            }
        } else {
            None
        };

        // Leuchtmittel-Passprüfung.
        let inner_d = 2.0 * (r_cyl - cyl_rim_t);
        if p.plate.bulb_diameter + 4.0 > inner_d {
            warnings.push(format!(
                "Leuchtmittel Ø{:.0} mm ist zu breit für den Zylinder (innen Ø{:.0} mm).",
                p.plate.bulb_diameter, inner_d
            ));
        }

        let plate_t = p.plate.thickness;
        let groove_bottom = f.groove_depth_bottom;
        let groove_top = f.groove_depth_top;
        let flange = f.flange;

        let lid_rim_t = p.lid.effective_rim_thickness();
        let r_lid = r_groove_out - f.clearance; // = r_cyl
        let r_lid_image = (r_inner_wall + 0.5).min(r_lid - 1.5);
        let ring_height = groove_top + flange + if p.lid.enabled { lid_rim_t } else { 0.0 };

        if p.lid.enabled && p.lid.t_min >= p.lid.t_max {
            errors.push("Deckel: minimale Wandstärke muss kleiner als die maximale sein.".into());
        }

        let z_cylinder = plate_t;
        let z_ring = plate_t + c.height - groove_top;
        let z_lid = z_ring + groove_top + flange;
        let z_top = z_ring + ring_height;

        let bulb_top = plate_t + 10.0 + p.plate.bulb_length;
        if bulb_top > z_ring + groove_top - 3.0 {
            warnings.push(format!(
                "Leuchtmittel (Oberkante ca. {:.0} mm) ist höher als der Zylinder ({:.0} mm).",
                bulb_top,
                z_ring + groove_top
            ));
        }

        let adapter = if p.adapter.enabled {
            let r_in = p.adapter.inner_diameter * 0.5;
            let r_spigot = r_hole - f.clearance;
            let r_collar = r_hole + p.adapter.collar_width;
            if r_in + 1.0 > r_spigot {
                errors.push(format!(
                    "Adapterring: Innenloch Ø{:.1} mm muss mindestens 2 mm kleiner als das Plattenloch Ø{:.1} mm sein.",
                    p.adapter.inner_diameter, p.plate.hole_diameter
                ));
                None
            } else {
                Some((r_in, r_spigot, r_collar))
            }
        } else {
            None
        };

        Self {
            r_cyl,
            cyl_rim_t,
            r_groove_in,
            r_groove_out,
            r_outer,
            r_inner_wall,
            r_hole,
            vent_band,
            r_lid,
            r_lid_image,
            lid_rim_t,
            plate_t,
            groove_bottom,
            groove_top,
            flange,
            ring_height,
            z_cylinder,
            z_ring,
            z_lid,
            z_top,
            adapter,
            warnings,
            errors,
        }
    }

    /// Anzahl der Umfangssegmente für Ringe und Platten (Sehnenlänge ~0,6 mm).
    pub fn ring_segments(&self) -> usize {
        let n = (std::f32::consts::TAU * self.r_outer / 0.6).round() as usize;
        n.clamp(96, 960)
    }
}
