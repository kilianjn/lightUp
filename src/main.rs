//! lightUp – Lithophan-Lampen-Generator.
//!
//! Ohne Argumente startet die grafische Oberfläche. Mit `export` werden alle
//! Teile ohne Oberfläche erzeugt (z. B. für Skripte).

#[cfg(feature = "gui")]
mod gui;

use lightup::export::export_all;
use lightup::geometry::ImageInputs;
use lightup::imaging::load_image;
use lightup::params::Project;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const HELP: &str = "\
lightUp – Lithophan-Lampen-Generator

AUFRUF
  lightup [projekt.json]              Oberfläche starten (optional mit Projekt)
  lightup export [OPTIONEN]           Alle Teile ohne Oberfläche erzeugen

OPTIONEN FÜR export
  --projekt <datei.json>   Projektdatei mit allen Parametern
  --bild <datei>           Bild für den Zylinder
  --deckel <datei>         Bild für das Deckel-Lithophan
  --aus <ordner>           Zielordner (Standard: ./export)
  --name <name>            Projektname / Dateipräfix
  --durchmesser <mm>       Zylinder-Außendurchmesser
  --hoehe <mm>             Zylinderhöhe
  --aufloesung <mm>        Export-Auflösung (Zylinder und Deckel)
  --fassung <E27|E14>      Fassungstyp
  --ohne-deckel            Kein Deckel-Lithophan
  --adapter <mm>           Fassungs-Adapterring mit diesem Innenloch erzeugen
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help" || a == "hilfe") {
        print!("{HELP}");
        return;
    }
    if args.first().is_some_and(|a| a == "export") {
        if let Err(e) = cli_export(&args[1..]) {
            eprintln!("Fehler: {e}");
            std::process::exit(1);
        }
        return;
    }
    run_gui(args.first().map(PathBuf::from));
}

#[cfg(feature = "gui")]
fn run_gui(project: Option<PathBuf>) {
    if let Err(e) = gui::run(project) {
        eprintln!("Oberfläche konnte nicht gestartet werden: {e}");
        eprintln!("Tipp: 'lightup export --help' erzeugt die Teile ohne Oberfläche.");
        std::process::exit(1);
    }
}

#[cfg(not(feature = "gui"))]
fn run_gui(_project: Option<PathBuf>) {
    eprintln!("Ohne GUI-Feature gebaut. Nutze 'lightup export --help'.");
    std::process::exit(1);
}

fn cli_export(args: &[String]) -> Result<(), String> {
    let mut project = Project::default();
    let mut project_dir = PathBuf::from(".");
    let mut out = PathBuf::from("export");
    let mut cyl_img: Option<PathBuf> = None;
    let mut lid_img: Option<PathBuf> = None;

    // Projektdatei zuerst, damit Einzeloptionen sie überschreiben
    if let Some(i) = args.iter().position(|a| a == "--projekt") {
        let path = PathBuf::from(args.get(i + 1).ok_or("--projekt braucht eine Datei")?);
        project = Project::load(&path)?;
        project_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    }

    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("{a} braucht einen Wert"));
        let num = |s: String| s.replace(',', ".").parse::<f32>().map_err(|_| format!("Zahl erwartet: {s}"));
        match a.as_str() {
            "--projekt" => {
                val()?;
            }
            "--bild" => cyl_img = Some(PathBuf::from(val()?)),
            "--deckel" => lid_img = Some(PathBuf::from(val()?)),
            "--aus" => out = PathBuf::from(val()?),
            "--name" => project.name = val()?,
            "--durchmesser" => project.cylinder.diameter = num(val()?)?,
            "--hoehe" => project.cylinder.height = num(val()?)?,
            "--aufloesung" => {
                let r = num(val()?)?;
                project.cylinder.resolution = r;
                project.lid.resolution = r;
            }
            "--fassung" => {
                project.plate.socket = match val()?.to_uppercase().as_str() {
                    "E27" => lightup::params::SocketPreset::E27,
                    "E14" => lightup::params::SocketPreset::E14,
                    s => return Err(format!("Unbekannte Fassung: {s}")),
                };
                project.plate.apply_preset();
            }
            "--ohne-deckel" => project.lid.enabled = false,
            "--adapter" => {
                project.adapter.enabled = true;
                project.adapter.inner_diameter = num(val()?)?;
            }
            other => return Err(format!("Unbekannte Option: {other} (siehe --help)")),
        }
    }

    let resolve = |p: &Path| if p.is_absolute() || p.exists() { p.to_path_buf() } else { project_dir.join(p) };
    let cyl_path = cyl_img.or_else(|| project.cylinder_image.as_deref().map(resolve));
    let lid_path = lid_img.or_else(|| project.lid_image.as_deref().map(resolve));
    let mut inputs = ImageInputs::default();
    if let Some(p) = &cyl_path {
        println!("Lade Zylinder-Bild {}", p.display());
        inputs.cylinder = Some(Arc::new(load_image(p)?.gray));
        project.cylinder_image = Some(p.clone());
    }
    if let Some(p) = &lid_path {
        println!("Lade Deckel-Bild {}", p.display());
        inputs.lid = Some(Arc::new(load_image(p)?.gray));
        project.lid_image = Some(p.clone());
    }

    let t0 = std::time::Instant::now();
    let report = export_all(&project, &inputs, &out, &|s| println!("{s}"))?;
    for n in &report.notes {
        println!("Hinweis: {n}");
    }
    for f in &report.files {
        println!("  {}", f.display());
    }
    println!("Fertig in {:.1} s.", t0.elapsed().as_secs_f32());
    Ok(())
}
