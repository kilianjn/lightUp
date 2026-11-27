//! Grafische Oberfläche: Parameter links, Live-3D-Vorschau rechts.

mod viewer;
mod widgets;
mod worker;

use eframe::egui::{self, Color32, RichText};
use eframe::egui_glow;
use lightup::geometry::lithophane::brightness_to_thickness;
use lightup::geometry::parts::height_for_image;
use lightup::geometry::{Generated, ImageInputs, PartKind};
use lightup::imaging::{GrayF, LoadedImage};
use lightup::params::{
    FitMode, ImageAdjust, Layout, Project, Rotation, SocketPreset, ThicknessCurve,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use viewer::{kind_index, Camera, DrawParams, Viewer, ALL_KINDS, KIND_COUNT};
use widgets::{checkbox, grid, section, slider, slider_log, slider_u32};
use worker::{ImageSlot, Worker, WorkerMsg};

/// Abstand der Teile in der Explosionsansicht (Anteil der Gesamthöhe).
const EXPLODE_SPREAD: f32 = 0.25;

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp", "gif", "tif", "tiff"];

pub fn run(initial_project: Option<PathBuf>) -> eframe::Result<()> {
    // Erst mit Kantenglättung versuchen; manche Treiber (VMs, Software-GL)
    // bieten keine passende Konfiguration – dann ohne bzw. mit weniger Tiefe.
    let attempts: [(u16, u8); 3] = [(4, 24), (0, 24), (0, 16)];
    let mut last_err = None;
    for (msaa, depth) in attempts {
        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("lightUp – Lithophan-Lampen-Generator")
                .with_inner_size([1440.0, 920.0])
                .with_min_inner_size([960.0, 620.0])
                .with_drag_and_drop(true),
            renderer: eframe::Renderer::Glow,
            depth_buffer: depth,
            multisampling: msaa,
            ..Default::default()
        };
        let project = initial_project.clone();
        match eframe::run_native(
            "lightUp",
            options,
            Box::new(move |cc| Ok(Box::new(App::new(cc, project)))),
        ) {
            Ok(()) => return Ok(()),
            Err(e) => {
                let text = e.to_string();
                if !(text.contains("config") || text.contains("Config")) {
                    return Err(e);
                }
                eprintln!("OpenGL-Konfiguration (MSAA {msaa}, Tiefe {depth}) nicht verfügbar, versuche einfachere …");
                last_err = Some(e);
            }
        }
    }
    Err(last_err.expect("mindestens ein Versuch"))
}

struct LoadedSlot {
    path: PathBuf,
    gray: Arc<GrayF>,
    thumb: egui::TextureHandle,
    original_size: [u32; 2],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    View3d,
    Images,
}

struct Preview2d {
    cyl_bright: egui::TextureHandle,
    cyl_lit: egui::TextureHandle,
    cyl_size: [usize; 2],
    lid_bright: Option<egui::TextureHandle>,
    lid_lit: Option<egui::TextureHandle>,
}

struct PartStat {
    kind: PartKind,
    triangles: usize,
    size: [f32; 3],
}

#[derive(Clone, PartialEq)]
struct RequestKey {
    project: Project,
    cyl: usize,
    lid: usize,
}

pub struct App {
    project: Project,
    project_path: Option<PathBuf>,
    cyl_img: Option<LoadedSlot>,
    lid_img: Option<LoadedSlot>,
    worker: Worker,
    next_id: u64,
    requested: Option<RequestKey>,
    shown_id: u64,
    busy: bool,
    layout: Option<Layout>,
    gen_error: Option<String>,
    stats: Vec<PartStat>,
    gen_millis: u128,
    viewer: Option<Arc<Mutex<Viewer>>>,
    camera: Camera,
    camera_fitted: bool,
    lit: bool,
    section_view: bool,
    explode: f32,
    visible: [bool; KIND_COUNT],
    tab: Tab,
    preview2d: Option<Preview2d>,
    export_dir: String,
    export_busy: bool,
    export_log: Vec<String>,
    status: Option<(String, bool)>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, initial_project: Option<PathBuf>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let mut style = (*ctx.global_style()).clone();
        style.spacing.slider_width = 170.0;
        ctx.set_global_style(style);

        let viewer = cc.gl.as_ref().map(|gl| Arc::new(Mutex::new(Viewer::new(gl))));
        let mut app = Self {
            project: Project::default(),
            project_path: None,
            cyl_img: None,
            lid_img: None,
            worker: Worker::new(ctx),
            next_id: 1,
            requested: None,
            shown_id: 0,
            busy: false,
            layout: None,
            gen_error: None,
            stats: Vec::new(),
            gen_millis: 0,
            viewer,
            camera: Camera::default(),
            camera_fitted: false,
            lit: false,
            section_view: false,
            explode: 0.0,
            visible: [true; KIND_COUNT],
            tab: Tab::View3d,
            preview2d: None,
            export_dir: default_export_dir(),
            export_busy: false,
            export_log: Vec::new(),
            status: None,
        };
        if let Some(p) = initial_project {
            app.open_project(&p);
        }
        app
    }

    fn inputs(&self) -> ImageInputs {
        ImageInputs {
            cylinder: self.cyl_img.as_ref().map(|s| s.gray.clone()),
            lid: self.lid_img.as_ref().map(|s| s.gray.clone()),
        }
    }

    fn set_status(&mut self, text: impl Into<String>, error: bool) {
        self.status = Some((text.into(), error));
    }

    // ------------------------------------------------------------------
    // Projekt & Bilder
    // ------------------------------------------------------------------

    fn open_project(&mut self, path: &Path) {
        match Project::load(path) {
            Ok(p) => {
                let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
                self.cyl_img = None;
                self.lid_img = None;
                if let Some(img) = &p.cylinder_image {
                    self.worker.load_image(ImageSlot::Cylinder, resolve(&base, img));
                }
                if let Some(img) = &p.lid_image {
                    self.worker.load_image(ImageSlot::Lid, resolve(&base, img));
                }
                self.project = p;
                self.project_path = Some(path.to_path_buf());
                self.camera_fitted = false;
                self.set_status(format!("Projekt geladen: {}", path.display()), false);
            }
            Err(e) => self.set_status(e, true),
        }
    }

    fn save_project(&mut self, ask: bool) {
        let path = if ask || self.project_path.is_none() {
            rfd::FileDialog::new()
                .add_filter("lightUp-Projekt", &["json"])
                .set_file_name(format!("{}.json", self.project.file_stem()))
                .save_file()
        } else {
            self.project_path.clone()
        };
        if let Some(path) = path {
            match self.project.save(&path) {
                Ok(()) => {
                    self.set_status(format!("Projekt gespeichert: {}", path.display()), false);
                    self.project_path = Some(path);
                }
                Err(e) => self.set_status(e, true),
            }
        }
    }

    fn pick_image(&mut self, slot: ImageSlot) {
        if let Some(path) = rfd::FileDialog::new().add_filter("Bilder", IMAGE_EXTS).pick_file() {
            self.worker.load_image(slot, path);
        }
    }

    fn image_loaded(&mut self, ctx: &egui::Context, slot: ImageSlot, path: PathBuf, img: LoadedImage) {
        let thumb = ctx.load_texture(
            format!("thumb-{slot:?}"),
            egui::ColorImage::from_rgba_unmultiplied(img.thumb_size, &img.thumb_rgba),
            egui::TextureOptions::LINEAR,
        );
        let loaded = LoadedSlot {
            path: path.clone(),
            gray: Arc::new(img.gray),
            thumb,
            original_size: img.original_size,
        };
        match slot {
            ImageSlot::Cylinder => {
                self.project.cylinder_image = Some(path);
                self.cyl_img = Some(loaded);
            }
            ImageSlot::Lid => {
                self.project.lid_image = Some(path);
                self.lid_img = Some(loaded);
                self.project.lid.enabled = true;
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        let mut images = Vec::new();
        for path in dropped {
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext == "json" {
                self.open_project(&path);
            } else if IMAGE_EXTS.contains(&ext.as_str()) {
                images.push(path);
            }
        }
        let mut it = images.into_iter();
        if let Some(p) = it.next() {
            self.worker.load_image(ImageSlot::Cylinder, p);
        }
        if let Some(p) = it.next() {
            self.worker.load_image(ImageSlot::Lid, p);
        }
    }

    // ------------------------------------------------------------------
    // Hintergrund-Ergebnisse
    // ------------------------------------------------------------------

    fn poll_worker(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.worker.rx.try_recv() {
            match msg {
                WorkerMsg::Preview { id, result, millis } => {
                    if id < self.shown_id {
                        continue;
                    }
                    self.shown_id = id;
                    if id + 1 == self.next_id {
                        self.busy = false;
                    }
                    match result {
                        Ok(generated) => {
                            self.gen_error = None;
                            self.gen_millis = millis;
                            self.apply_generated(ctx, *generated);
                        }
                        Err(e) => {
                            self.gen_error = Some(e);
                            self.layout = None;
                        }
                    }
                }
                WorkerMsg::ExportProgress(s) => self.export_log.push(s),
                WorkerMsg::ExportDone(result) => {
                    self.export_busy = false;
                    match result {
                        Ok(report) => {
                            for n in &report.notes {
                                self.export_log.push(format!("Hinweis: {n}"));
                            }
                            self.export_log.push(format!("{} Dateien geschrieben:", report.files.len()));
                            for f in &report.files {
                                let name = f.file_name().unwrap_or_default().to_string_lossy();
                                self.export_log.push(format!("  {name}"));
                            }
                            self.set_status("Export fertig – alle Teile gespeichert.", false);
                        }
                        Err(e) => {
                            self.export_log.push(format!("Fehler: {e}"));
                            self.set_status(format!("Export fehlgeschlagen: {e}"), true);
                        }
                    }
                }
                WorkerMsg::ImageLoaded { slot, path, result } => match result {
                    Ok(img) => {
                        self.set_status(format!("Bild geladen: {}", path.display()), false);
                        self.image_loaded(ctx, slot, path, img);
                    }
                    Err(e) => self.set_status(format!("{}: {e}", path.display()), true),
                },
            }
        }
    }

    fn apply_generated(&mut self, ctx: &egui::Context, g: Generated) {
        self.stats = g
            .parts
            .iter()
            .filter(|p| !p.kind.is_dummy())
            .map(|p| PartStat { kind: p.kind, triangles: p.mesh.triangle_count(), size: p.mesh.size() })
            .collect();
        self.preview2d = Some(self.make_2d_previews(ctx, &g));
        if !self.camera_fitted {
            self.fit_camera(&g.layout, true);
            self.camera_fitted = true;
        }
        self.layout = Some(g.layout);
        if let Some(v) = &self.viewer {
            v.lock().unwrap().set_parts(g.parts);
        }
    }

    /// Kamera auf den (ggf. explodierten) Zusammenbau ausrichten.
    fn fit_camera(&mut self, layout: &Layout, reset_angles: bool) {
        let h = layout.z_top.max(10.0) * (1.0 + EXPLODE_SPREAD * 3.4 * self.explode);
        let extent = h.max(2.0 * layout.r_outer);
        self.camera.target = glam::Vec3::new(0.0, 0.0, h * 0.5);
        self.camera.dist = extent * 2.3;
        if reset_angles {
            self.camera.yaw = -1.25;
            self.camera.pitch = 0.32;
        }
    }

    fn make_2d_previews(&self, ctx: &egui::Context, g: &Generated) -> Preview2d {
        let p = &self.project;
        let k = p.relief.attenuation;
        let gain = (k * p.cylinder.t_min).exp();
        let lit_rgb = |b: f32, t_min: f32, t_max: f32, gain: f32| -> [u8; 3] {
            let t = brightness_to_thickness(b, t_min, t_max, &p.relief);
            let tr = ((-k * t).exp() * gain).clamp(0.0, 1.0).powf(1.0 / 2.2);
            [(255.0 * tr) as u8, (255.0 * tr * 0.86) as u8, (255.0 * tr * 0.66) as u8]
        };
        let (w, h) = g.cylinder_bright.dimensions();
        let raw = g.cylinder_bright.as_raw();
        let gray: Vec<u8> = raw.iter().map(|v| (v * 255.0) as u8).collect();
        let lit: Vec<u8> =
            raw.iter().flat_map(|&b| lit_rgb(b, p.cylinder.t_min, p.cylinder.t_max, gain)).collect();
        let size = [w as usize, h as usize];
        let opts = egui::TextureOptions::LINEAR;
        let cyl_bright = ctx.load_texture("cyl-bright", egui::ColorImage::from_gray(size, &gray), opts);
        let cyl_lit = ctx.load_texture("cyl-lit", egui::ColorImage::from_rgb(size, &lit), opts);

        let (mut lid_bright, mut lid_lit) = (None, None);
        if let Some(lb) = &g.lid_bright {
            let (n, _) = lb.dimensions();
            let lid_gain = (k * p.lid.t_min).exp();
            let c = n as f32 * 0.5;
            let mut gray = Vec::with_capacity((n * n * 3) as usize);
            let mut lit = Vec::with_capacity((n * n * 3) as usize);
            for (x, y, px) in lb.enumerate_pixels() {
                let dx = x as f32 + 0.5 - c;
                let dy = y as f32 + 0.5 - c;
                if dx * dx + dy * dy > c * c {
                    gray.extend_from_slice(&[40, 40, 44]);
                    lit.extend_from_slice(&[18, 18, 20]);
                } else {
                    let v = (px.0[0] * 255.0) as u8;
                    gray.extend_from_slice(&[v, v, v]);
                    lit.extend_from_slice(&lit_rgb(px.0[0], p.lid.t_min, p.lid.t_max, lid_gain));
                }
            }
            let s = [n as usize, n as usize];
            lid_bright = Some(ctx.load_texture("lid-bright", egui::ColorImage::from_rgb(s, &gray), opts));
            lid_lit = Some(ctx.load_texture("lid-lit", egui::ColorImage::from_rgb(s, &lit), opts));
        }
        Preview2d { cyl_bright, cyl_lit, cyl_size: size, lid_bright, lid_lit }
    }

    fn request_preview_if_changed(&mut self) {
        let key = RequestKey {
            project: self.project.clone(),
            cyl: self.cyl_img.as_ref().map_or(0, |s| Arc::as_ptr(&s.gray) as usize),
            lid: self.lid_img.as_ref().map_or(0, |s| Arc::as_ptr(&s.gray) as usize),
        };
        if self.requested.as_ref() != Some(&key) {
            let id = self.next_id;
            self.next_id += 1;
            self.worker.request_preview(id, self.project.clone(), self.inputs());
            self.requested = Some(key);
            self.busy = true;
        }
    }

    fn start_export(&mut self) {
        if self.export_dir.trim().is_empty() {
            self.pick_export_dir();
            if self.export_dir.trim().is_empty() {
                return;
            }
        }
        let dir = PathBuf::from(self.export_dir.trim());
        self.export_log.clear();
        self.export_log.push(format!("Export nach {} …", dir.display()));
        self.export_busy = true;
        self.worker.export(self.project.clone(), self.inputs(), dir);
    }

    fn pick_export_dir(&mut self) {
        let mut dlg = rfd::FileDialog::new();
        if !self.export_dir.is_empty() {
            dlg = dlg.set_directory(&self.export_dir);
        }
        if let Some(dir) = dlg.pick_folder() {
            self.export_dir = dir.display().to_string();
        }
    }

    // ------------------------------------------------------------------
    // Oberfläche
    // ------------------------------------------------------------------

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(RichText::new("lightUp").strong().color(Color32::from_rgb(255, 196, 110)));
            ui.label(RichText::new("Lithophan-Lampen-Generator").weak());
            ui.separator();
            if ui.button("Projekt öffnen …").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("lightUp-Projekt", &["json"]).pick_file() {
                    self.open_project(&p);
                }
            }
            if ui.button("Speichern").clicked() {
                self.save_project(false);
            }
            if ui.button("Speichern unter …").clicked() {
                self.save_project(true);
            }
            if ui.button("Neu").on_hover_text("Alle Einstellungen zurücksetzen").clicked() {
                self.project = Project::default();
                self.project_path = None;
                self.cyl_img = None;
                self.lid_img = None;
                self.camera_fitted = false;
            }
            ui.separator();
            let can_export = !self.export_busy && self.gen_error.is_none();
            let btn = egui::Button::new(RichText::new("Alle Teile exportieren").strong())
                .fill(Color32::from_rgb(170, 105, 30));
            if ui
                .add_enabled(can_export, btn)
                .on_hover_text("Erzeugt alle STL-Dateien in voller Auflösung, dazu Projektdatei und Anleitung")
                .clicked()
            {
                self.start_export();
            }
            if self.export_busy {
                ui.spinner();
            }
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if self.busy {
                ui.spinner();
                ui.label("Berechne Vorschau …");
            } else if self.gen_error.is_none() {
                ui.label(RichText::new(format!("Vorschau in {} ms", self.gen_millis)).weak());
            }
            if let Some(e) = &self.gen_error {
                ui.label(RichText::new(format!("Fehler: {e}")).color(Color32::from_rgb(255, 110, 100)));
            }
            if let Some((s, err)) = &self.status {
                ui.separator();
                let c = if *err { Color32::from_rgb(255, 110, 100) } else { Color32::from_gray(200) };
                ui.label(RichText::new(s).color(c));
            }
        });
        if let Some(l) = &self.layout {
            for w in &l.warnings {
                ui.label(RichText::new(format!("Hinweis: {w}")).color(Color32::from_rgb(240, 200, 90)));
            }
        }
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(4.0);
            self.ui_cylinder_image(ui);
            self.ui_cylinder(ui);
            self.ui_relief(ui);
            self.ui_lid(ui);
            self.ui_plate(ui);
            self.ui_fit(ui);
            self.ui_adapter(ui);
            self.ui_export(ui);
            ui.add_space(20.0);
        });
    }

    fn image_header(ui: &mut egui::Ui, slot: &Option<LoadedSlot>) -> (bool, bool) {
        let mut load = false;
        let mut remove = false;
        ui.horizontal(|ui| {
            if let Some(s) = slot {
                let max = egui::vec2(96.0, 64.0);
                let ts = s.thumb.size_vec2();
                let scale = (max.x / ts.x).min(max.y / ts.y);
                ui.add(egui::Image::new((s.thumb.id(), ts * scale)));
                ui.vertical(|ui| {
                    let name = s.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    ui.label(RichText::new(name).strong());
                    ui.label(
                        RichText::new(format!("{} x {} px", s.original_size[0], s.original_size[1])).weak(),
                    );
                    ui.horizontal(|ui| {
                        load = ui.button("Anderes Bild …").clicked();
                        remove = ui.button("Entfernen").clicked();
                    });
                });
            } else {
                load = ui.button("Bild laden …").clicked();
                ui.label(RichText::new("oder Bild ins Fenster ziehen").weak());
            }
        });
        (load, remove)
    }

    fn ui_cylinder_image(&mut self, ui: &mut egui::Ui) {
        section(ui, "1  Zylinder-Bild", true, |ui| {
            let (load, remove) = Self::image_header(ui, &self.cyl_img);
            if load {
                self.pick_image(ImageSlot::Cylinder);
            }
            if remove {
                self.cyl_img = None;
                self.project.cylinder_image = None;
            }
            if self.cyl_img.is_none() {
                ui.label(RichText::new("Ohne Bild wird ein Muster als Platzhalter verwendet.").weak().italics());
            }
            if let Some(s) = &self.cyl_img {
                if ui
                    .button("Höhe an Bild anpassen")
                    .on_hover_text("Zylinderhöhe so setzen, dass das Bild unverzerrt und ohne Beschnitt passt")
                    .clicked()
                {
                    let h = height_for_image(&self.project, &s.gray);
                    self.project.cylinder.height = (h * 10.0).round() / 10.0;
                    self.project.cylinder.height = self.project.cylinder.height.clamp(40.0, 400.0);
                }
            }
            image_adjust_ui(ui, &mut self.project.cylinder_adjust, "cyl-adj");
        });
    }

    fn ui_cylinder(&mut self, ui: &mut egui::Ui) {
        section(ui, "2  Zylinder (Lampenschirm)", true, |ui| {
            let c = &mut self.project.cylinder;
            grid(ui, "cyl-grid", |ui| {
                slider(ui, "Durchmesser", &mut c.diameter, 50.0..=250.0, " mm", 1, "Außendurchmesser im Randbereich – Passmaß für Sockelplatte und Deckelring");
                slider(ui, "Höhe", &mut c.height, 40.0..=400.0, " mm", 1, "Gesamthöhe inkl. Ränder");
                slider(ui, "Rand unten", &mut c.rim_bottom, 2.0..=30.0, " mm", 1, "Massiver Rand, der in der Nut der Sockelplatte steckt");
                slider(ui, "Rand oben", &mut c.rim_top, 2.0..=30.0, " mm", 1, "Massiver Rand, der im Deckelring steckt");
                slider(ui, "Randstärke", &mut c.rim_thickness, 1.0..=6.0, " mm", 2, "Wandstärke der Ränder (mind. = max. Bildstärke)");
                slider(ui, "Wandstärke min", &mut c.t_min, 0.3..=3.0, " mm", 2, "Dünnste Stelle = hellster Bildpunkt (typ. 0,6–0,8 mm)");
                slider(ui, "Wandstärke max", &mut c.t_max, 1.0..=6.0, " mm", 2, "Dickste Stelle = dunkelster Bildpunkt (typ. 2,5–3,2 mm)");
                ui.label("Relief");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut c.relief_inside, true, "innen (außen glatt)");
                    ui.selectable_value(&mut c.relief_inside, false, "außen");
                });
                ui.end_row();
                slider_u32(ui, "Wiederholungen", &mut c.repeats, 1..=8, "Wie oft das Bild rundherum wiederholt wird");
                slider(ui, "Auflösung Export", &mut c.resolution, 0.1..=1.0, " mm", 2, "Kantenlänge eines Bildpunkts im Export (kleiner = feiner, größere Datei)");
            });
            let (w, h) = (c.image_width(), c.image_height());
            ui.label(RichText::new(format!("Bildfläche je Wiederholung: {w:.1} x {h:.1} mm (Seitenverhältnis {:.2})", w / h)).weak());
        });
    }

    fn ui_relief(&mut self, ui: &mut egui::Ui) {
        section(ui, "3  Material & Relief", false, |ui| {
            let r = &mut self.project.relief;
            grid(ui, "relief-grid", |ui| {
                ui.label("Kennlinie");
                egui::ComboBox::from_id_salt("curve")
                    .selected_text(r.curve.label())
                    .show_ui(ui, |ui| {
                        for c in ThicknessCurve::ALL {
                            ui.selectable_value(&mut r.curve, c, c.label());
                        }
                    });
                ui.end_row();
                slider(ui, "Lichtdämpfung", &mut r.attenuation, 0.3..=3.0, " /mm", 2, "Wie stark das Filament Licht schluckt (weißes PLA ca. 0,8–1,5). Wirkt auf die physikalische Kennlinie und die Lichtsimulation.");
                slider(ui, "Vorschau-Auflösung", &mut self.project.preview_resolution, 0.3..=1.5, " mm", 2, "Nur für die Live-Vorschau; der Export nutzt die Export-Auflösung");
            });
        });
    }

    fn ui_lid(&mut self, ui: &mut egui::Ui) {
        section(ui, "4  Deckel-Lithophan (oben)", true, |ui| {
            ui.checkbox(&mut self.project.lid.enabled, "Deckel mit eigenem Bild erzeugen");
            if !self.project.lid.enabled {
                ui.label(RichText::new("Ohne Deckel bleibt der Deckelring oben offen.").weak());
                return;
            }
            let (load, remove) = Self::image_header(ui, &self.lid_img);
            if load {
                self.pick_image(ImageSlot::Lid);
            }
            if remove {
                self.lid_img = None;
                self.project.lid_image = None;
            }
            if self.lid_img.is_none() {
                ui.label(RichText::new("Ohne Bild wird eine gleichmäßige Streuscheibe erzeugt.").weak().italics());
            }
            let l = &mut self.project.lid;
            grid(ui, "lid-grid", |ui| {
                slider(ui, "Wandstärke min", &mut l.t_min, 0.3..=3.0, " mm", 2, "Hellste Stelle");
                slider(ui, "Wandstärke max", &mut l.t_max, 1.0..=6.0, " mm", 2, "Dunkelste Stelle");
                slider(ui, "Randstärke", &mut l.rim_thickness, 1.0..=6.0, " mm", 2, "Auflagerand, liegt im Deckelring");
                slider(ui, "Auflösung Export", &mut l.resolution, 0.1..=1.0, " mm", 2, "");
            });
            if let Some(lay) = &self.layout {
                ui.label(RichText::new(format!("Deckel Ø{:.1} mm, sichtbares Bild Ø{:.1} mm", 2.0 * lay.r_lid, 2.0 * lay.r_lid_image)).weak());
            }
            ui.collapsing("Bildbearbeitung Deckel", |ui| {
                image_adjust_ui(ui, &mut self.project.lid_adjust, "lid-adj");
            });
        });
    }

    fn ui_plate(&mut self, ui: &mut egui::Ui) {
        section(ui, "5  Sockelplatte & Fassung", true, |ui| {
            let p = &mut self.project.plate;
            grid(ui, "plate-grid", |ui| {
                ui.label("Fassung");
                let before = p.socket;
                egui::ComboBox::from_id_salt("socket").selected_text(p.socket.label()).show_ui(ui, |ui| {
                    for s in SocketPreset::ALL {
                        ui.selectable_value(&mut p.socket, s, s.label());
                    }
                });
                if p.socket != before {
                    p.apply_preset();
                }
                ui.end_row();
                let custom = |v: &mut f32, before: f32, socket: &mut SocketPreset| {
                    if *v != before {
                        *socket = SocketPreset::Custom;
                    }
                };
                let h0 = p.hole_diameter;
                slider(ui, "Loch Ø", &mut p.hole_diameter, 10.0..=80.0, " mm", 1, "Durchmesser für das Außengewinde der Fassung – unbedingt nachmessen!");
                custom(&mut p.hole_diameter, h0, &mut p.socket);
                let c0 = p.clamp_diameter;
                slider(ui, "Schraubring Ø", &mut p.clamp_diameter, 15.0..=100.0, " mm", 1, "Außendurchmesser des Schraubrings – diese Fläche bleibt geschlossen");
                custom(&mut p.clamp_diameter, c0, &mut p.socket);
                slider(ui, "Plattenstärke", &mut p.thickness, 1.5..=8.0, " mm", 1, "Muss auf das Fassungsgewinde passen (meist 2–4 mm)");
                checkbox(ui, "Lüftung", &mut p.vents, "Lüftungsschlitze", "Schlitze zwischen Schraubring und Zylinder für die Wärmeabfuhr");
                if p.vents {
                    slider_u32(ui, "Anzahl Schlitze", &mut p.vent_count, 2..=24, "");
                    slider(ui, "Öffnungsanteil", &mut p.vent_fraction, 0.2..=0.8, "", 2, "Anteil der Öffnungen am Umfang");
                }
                slider(ui, "Leuchtmittel Ø", &mut p.bulb_diameter, 20.0..=130.0, " mm", 0, "Nur für Vorschau und Passprüfung");
                slider(ui, "Leuchtmittel Länge", &mut p.bulb_length, 20.0..=200.0, " mm", 0, "Länge über der Fassung – nur für Vorschau und Passprüfung");
            });
        });
    }

    fn ui_fit(&mut self, ui: &mut egui::Ui) {
        section(ui, "6  Passung & Deckelring", false, |ui| {
            let f = &mut self.project.fit;
            grid(ui, "fit-grid", |ui| {
                slider(ui, "Spiel je Seite", &mut f.clearance, 0.0..=0.8, " mm", 2, "Radiales Spiel zwischen Zylinderrand und Nut (0,15–0,3 mm je nach Drucker)");
                slider(ui, "Wandstärke Ringe", &mut f.wall, 1.2..=5.0, " mm", 1, "Wandstärke der Nutwände");
                slider(ui, "Nuttiefe unten", &mut f.groove_depth_bottom, 2.0..=20.0, " mm", 1, "Wie tief der Zylinder in der Sockelplatte steckt");
                slider(ui, "Nuttiefe oben", &mut f.groove_depth_top, 2.0..=20.0, " mm", 1, "Wie tief der Zylinder im Deckelring steckt");
                slider(ui, "Steg Deckelring", &mut f.flange, 1.0..=5.0, " mm", 1, "Stärke des Stegs, auf dem der Deckel liegt");
            });
            if let Some(l) = &self.layout {
                ui.label(RichText::new(format!(
                    "Nut {:.2} mm breit · Ringe Ø{:.1} mm · Lichtöffnung Ø{:.1} mm",
                    l.r_groove_out - l.r_groove_in,
                    2.0 * l.r_outer,
                    2.0 * l.r_inner_wall
                )).weak());
            }
        });
    }

    fn ui_adapter(&mut self, ui: &mut egui::Ui) {
        section(ui, "7  Fassungs-Adapterring (optional)", false, |ui| {
            let a = &mut self.project.adapter;
            ui.checkbox(&mut a.enabled, "Adapterring erzeugen")
                .on_hover_text("Reduzierring für das Plattenloch, z. B. Platte für E27 mit E14-Fassung verwenden");
            if a.enabled {
                grid(ui, "adapter-grid", |ui| {
                    slider(ui, "Innenloch Ø", &mut a.inner_diameter, 8.0..=70.0, " mm", 1, "Loch für die kleinere Fassung");
                    ui.label("");
                    ui.horizontal(|ui| {
                        if ui.small_button("E14").clicked() {
                            a.inner_diameter = 29.0;
                        }
                        if ui.small_button("E27").clicked() {
                            a.inner_diameter = 40.5;
                        }
                        if ui.small_button("M10 Nippel").clicked() {
                            a.inner_diameter = 10.5;
                        }
                    });
                    ui.end_row();
                    slider(ui, "Bundbreite", &mut a.collar_width, 2.0..=15.0, " mm", 1, "Überstand des Bunds über das Plattenloch");
                    slider(ui, "Bundstärke", &mut a.collar_thickness, 1.0..=5.0, " mm", 1, "");
                });
            }
        });
    }

    fn ui_export(&mut self, ui: &mut egui::Ui) {
        section(ui, "8  Export", true, |ui| {
            grid(ui, "export-grid", |ui| {
                ui.label("Projektname");
                ui.text_edit_singleline(&mut self.project.name);
                ui.end_row();
                ui.label("Zielordner");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.export_dir).desired_width(170.0));
                    if ui.button("…").on_hover_text("Ordner wählen").clicked() {
                        self.pick_export_dir();
                    }
                });
                ui.end_row();
            });
            let stem = self.project.file_stem();
            let mut names = vec!["zylinder", "sockelplatte", "deckelring"];
            if self.project.lid.enabled {
                names.push("deckel_lithophan");
            }
            if self.project.adapter.enabled {
                names.push("fassungsadapter");
            }
            ui.label(RichText::new("Es werden erzeugt:").weak());
            for n in names {
                ui.label(RichText::new(format!("  {stem}_{n}.stl")).monospace().weak());
            }
            ui.label(RichText::new(format!("  {stem}_projekt.json, {stem}_anleitung.txt")).monospace().weak());
            ui.add_space(4.0);
            let btn = egui::Button::new(RichText::new("Alle Teile exportieren").strong().size(16.0))
                .fill(Color32::from_rgb(170, 105, 30))
                .min_size(egui::vec2(220.0, 32.0));
            if ui.add_enabled(!self.export_busy && self.gen_error.is_none(), btn).clicked() {
                self.start_export();
            }
            if !self.export_log.is_empty() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    for l in &self.export_log {
                        ui.label(RichText::new(l).small().monospace());
                    }
                });
            }
        });
    }

    fn view_3d(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.lit, false, "Geometrie");
            ui.selectable_value(&mut self.lit, true, "Licht an");
            ui.separator();
            ui.checkbox(&mut self.section_view, "Schnitt");
            ui.separator();
            ui.label("Explosion");
            if ui.add(egui::Slider::new(&mut self.explode, 0.0..=1.0).show_value(false)).changed() {
                if let Some(l) = self.layout.clone() {
                    self.fit_camera(&l, false);
                }
            }
            ui.separator();
            ui.menu_button("Teile", |ui| {
                for k in ALL_KINDS {
                    let i = kind_index(k);
                    ui.checkbox(&mut self.visible[i], k.label());
                }
            });
            if ui.button("Ansicht zurücksetzen").clicked() {
                if let Some(l) = self.layout.clone() {
                    self.fit_camera(&l, true);
                }
            }
        });

        let size = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        let bg = if self.lit { Color32::from_rgb(10, 10, 14) } else { Color32::from_rgb(36, 39, 46) };
        ui.painter().rect_filled(rect, 6.0, bg);

        if response.dragged_by(egui::PointerButton::Primary) {
            let d = response.drag_delta();
            self.camera.yaw -= d.x * 0.008;
            self.camera.pitch = (self.camera.pitch + d.y * 0.008).clamp(-1.5, 1.5);
        }
        if response.dragged_by(egui::PointerButton::Secondary) || response.dragged_by(egui::PointerButton::Middle) {
            let d = response.drag_delta();
            self.camera.pan(d.x, d.y);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.camera.dist = (self.camera.dist * (-scroll * 0.0025).exp()).clamp(20.0, 5000.0);
            }
        }
        if response.double_clicked() {
            if let Some(l) = self.layout.clone() {
                self.fit_camera(&l, true);
            }
        }

        let Some(viewer) = self.viewer.clone() else {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "OpenGL nicht verfügbar", egui::FontId::proportional(18.0), Color32::LIGHT_RED);
            return;
        };
        if let Some(e) = viewer.lock().unwrap().error.clone() {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, e, egui::FontId::proportional(14.0), Color32::LIGHT_RED);
            return;
        }

        let h = self.layout.as_ref().map_or(150.0, |l| l.z_top);
        let s = h * EXPLODE_SPREAD * self.explode;
        let mut explode = [0.0; KIND_COUNT];
        explode[kind_index(PartKind::Adapter)] = 0.6 * s;
        explode[kind_index(PartKind::Cylinder)] = 1.4 * s;
        explode[kind_index(PartKind::TopRing)] = 2.6 * s;
        explode[kind_index(PartKind::Lid)] = 3.4 * s;
        let k = self.project.relief.attenuation;
        let params = DrawParams {
            view_proj: self.camera.view_proj(rect.width() / rect.height().max(1.0)),
            eye: self.camera.eye(),
            lit: self.lit,
            section: self.section_view,
            visible: self.visible,
            explode,
            attenuation: k,
            gain: (k * self.project.cylinder.t_min).exp() * 0.95,
        };
        let callback = egui::PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |_info, painter| {
                viewer.lock().unwrap().paint(painter.gl(), &params);
            })),
        };
        ui.painter().add(callback);

        // Hilfetext
        ui.painter().text(
            rect.left_bottom() + egui::vec2(10.0, -10.0),
            egui::Align2::LEFT_BOTTOM,
            "Linke Maustaste: drehen · Rechte: verschieben · Mausrad: zoomen · Doppelklick: zurücksetzen",
            egui::FontId::proportional(12.0),
            Color32::from_gray(150),
        );
        // Maße
        if let Some(l) = &self.layout {
            let text = format!(
                "Zylinder Ø{:.0} x {:.0} mm · Gesamthöhe {:.0} mm · Ringe Ø{:.0} mm",
                self.project.cylinder.diameter, self.project.cylinder.height, l.z_top, 2.0 * l.r_outer
            );
            ui.painter().text(
                rect.left_top() + egui::vec2(10.0, 10.0),
                egui::Align2::LEFT_TOP,
                text,
                egui::FontId::proportional(13.0),
                Color32::from_gray(190),
            );
        }
    }

    fn view_images(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let Some(p2) = &self.preview2d else {
                ui.label("Noch keine Vorschau.");
                return;
            };
            let avail = ui.available_width() - 16.0;
            ui.heading("Zylinder – abgewickelt");
            if let Some(s) = &self.cyl_img {
                ui.label(RichText::new("Original").weak());
                let ts = s.thumb.size_vec2();
                let sc = (avail * 0.5 / ts.x).min(220.0 / ts.y);
                ui.add(egui::Image::new((s.thumb.id(), ts * sc)));
            }
            let [w, h] = p2.cyl_size;
            let size = egui::vec2(avail, avail * h as f32 / w as f32);
            ui.label(RichText::new("Bearbeitetes Bild (hell = dünn)").weak());
            ui.add(egui::Image::new((p2.cyl_bright.id(), size)));
            ui.label(RichText::new("Lichtsimulation (so leuchtet es mit Lampe)").weak());
            ui.add(egui::Image::new((p2.cyl_lit.id(), size)));
            if let (Some(lb), Some(ll)) = (&p2.lid_bright, &p2.lid_lit) {
                ui.add_space(12.0);
                ui.heading("Deckel");
                let d = (avail * 0.5 - 8.0).min(360.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Bearbeitet").weak());
                        ui.add(egui::Image::new((lb.id(), egui::vec2(d, d))));
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Lichtsimulation").weak());
                        ui.add(egui::Image::new((ll.id(), egui::vec2(d, d))));
                    });
                });
            }
        });
    }

    fn central(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::View3d, RichText::new("3D-Vorschau").size(15.0));
            ui.selectable_value(&mut self.tab, Tab::Images, RichText::new("Bilder & Lichtsimulation").size(15.0));
            if !self.stats.is_empty() {
                ui.separator();
                let tris: usize = self.stats.iter().map(|s| s.triangles).sum();
                ui.label(RichText::new(format!("{} Teile · {} Dreiecke (Vorschau)", self.stats.len(), tris)).weak())
                    .on_hover_ui(|ui| {
                        for s in &self.stats {
                            ui.label(format!(
                                "{}: {:.1} x {:.1} x {:.1} mm, {} Dreiecke",
                                s.kind.label(), s.size[0], s.size[1], s.size[2], s.triangles
                            ));
                        }
                    });
            }
        });
        ui.add_space(4.0);
        match self.tab {
            Tab::View3d => self.view_3d(ui),
            Tab::Images => self.view_images(ui),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_worker(&ctx);
        self.handle_dropped_files(&ctx);

        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.add_space(2.0);
            self.status_bar(ui);
            ui.add_space(2.0);
        });
        egui::Panel::left("params").resizable(true).default_size(430.0).min_size(340.0).show(ui, |ui| {
            self.side_panel(ui);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            self.central(ui);
        });

        self.request_preview_if_changed();
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let (Some(gl), Some(v)) = (gl, &self.viewer) {
            v.lock().unwrap().destroy(gl);
        }
    }
}

/// Bildbearbeitungs-Regler (für Zylinder und Deckel).
fn image_adjust_ui(ui: &mut egui::Ui, adj: &mut ImageAdjust, id: &str) {
    grid(ui, id, |ui| {
        ui.label("Drehen");
        ui.horizontal(|ui| {
            for r in Rotation::ALL {
                ui.selectable_value(&mut adj.rotation, r, r.label());
            }
        });
        ui.end_row();
        ui.label("Spiegeln");
        ui.horizontal(|ui| {
            ui.checkbox(&mut adj.mirror_h, "horizontal");
            ui.checkbox(&mut adj.mirror_v, "vertikal");
        });
        ui.end_row();
        ui.label("Einpassen");
        egui::ComboBox::from_id_salt(format!("{id}-fit")).selected_text(adj.fit.label()).show_ui(ui, |ui| {
            for f in FitMode::ALL {
                ui.selectable_value(&mut adj.fit, f, f.label());
            }
        });
        ui.end_row();
        if adj.fit == FitMode::Contain {
            checkbox(ui, "Hintergrund", &mut adj.pad_light, "hell (dünn)", "Farbe der Ränder beim Einpassen");
        }
        slider_log(ui, "Zoom", &mut adj.zoom, 0.25..=6.0, 2, "Bildausschnitt vergrößern");
        slider(ui, "Versatz X", &mut adj.offset_x, -1.0..=1.0, "", 2, "Bildausschnitt horizontal verschieben");
        slider(ui, "Versatz Y", &mut adj.offset_y, -1.0..=1.0, "", 2, "Bildausschnitt vertikal verschieben");
    });
    ui.separator();
    grid(ui, &format!("{id}-tone"), |ui| {
        slider(ui, "Helligkeit", &mut adj.brightness, -1.0..=1.0, "", 2, "");
        slider(ui, "Kontrast", &mut adj.contrast, -1.0..=1.0, "", 2, "");
        slider_log(ui, "Gamma", &mut adj.gamma, 0.2..=5.0, 2, "> 1 hellt Mitteltöne auf, < 1 dunkelt ab");
        slider(ui, "Schwarzpunkt", &mut adj.black_point, 0.0..=0.9, "", 2, "Tonwertkorrektur: alles darunter wird schwarz (max. Wandstärke)");
        slider(ui, "Weißpunkt", &mut adj.white_point, 0.1..=1.0, "", 2, "Tonwertkorrektur: alles darüber wird weiß (min. Wandstärke)");
        checkbox(ui, "Auto-Tonwert", &mut adj.auto_levels, "Tonwerte spreizen", "Nutzt den vollen Bereich zwischen min. und max. Wandstärke");
        slider(ui, "Histogrammausgleich", &mut adj.equalize, 0.0..=1.0, "", 2, "Verteilt die Tonwerte gleichmäßig – mehr Zeichnung bei flauen Bildern");
        slider(ui, "Weichzeichnen", &mut adj.blur_mm, 0.0..=2.0, " mm", 2, "Entrauschen, glättet die Oberfläche");
        slider(ui, "Schärfen", &mut adj.sharpen, 0.0..=3.0, "", 2, "Unscharf maskieren – Lithophane wirken durch die Lichtstreuung weicher");
        if adj.sharpen > 0.0 {
            slider(ui, "Schärferadius", &mut adj.sharpen_radius_mm, 0.2..=3.0, " mm", 2, "");
        }
        checkbox(ui, "Negativ", &mut adj.invert, "invertieren", "Hell und dunkel tauschen");
    });
    if ui.small_button("Bildbearbeitung zurücksetzen").clicked() {
        *adj = ImageAdjust::default();
    }
}

fn resolve(base: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() || p.exists() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

fn default_export_dir() -> String {
    let base = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("lightUp-Export").display().to_string()
}
