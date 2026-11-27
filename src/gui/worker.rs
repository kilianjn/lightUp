//! Hintergrund-Threads: Vorschau-Generierung, Export und Bildladen.

use eframe::egui;
use lightup::export::{export_all, ExportReport};
use lightup::geometry::{generate, Generated, ImageCache, ImageInputs, Quality};
use lightup::imaging::{load_image, LoadedImage};
use lightup::params::Project;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImageSlot {
    Cylinder,
    Lid,
}

pub enum WorkerMsg {
    Preview { id: u64, result: Result<Box<Generated>, String>, millis: u128 },
    ExportProgress(String),
    ExportDone(Result<ExportReport, String>),
    ImageLoaded { slot: ImageSlot, path: PathBuf, result: Result<LoadedImage, String> },
}

struct PreviewJob {
    id: u64,
    project: Project,
    inputs: ImageInputs,
}

pub struct Worker {
    job_tx: Sender<PreviewJob>,
    msg_tx: Sender<WorkerMsg>,
    pub rx: Receiver<WorkerMsg>,
    ctx: egui::Context,
}

impl Worker {
    pub fn new(ctx: egui::Context) -> Self {
        let (job_tx, job_rx) = channel::<PreviewJob>();
        let (msg_tx, rx) = channel();
        let tx = msg_tx.clone();
        let rctx = ctx.clone();
        std::thread::Builder::new()
            .name("vorschau".into())
            .spawn(move || {
                let mut cache = ImageCache::default();
                while let Ok(mut job) = job_rx.recv() {
                    // nur den neuesten Auftrag bearbeiten
                    while let Ok(newer) = job_rx.try_recv() {
                        job = newer;
                    }
                    let t0 = Instant::now();
                    let result = generate(&job.project, &job.inputs, &mut cache, Quality::Preview).map(Box::new);
                    let millis = t0.elapsed().as_millis();
                    if tx.send(WorkerMsg::Preview { id: job.id, result, millis }).is_err() {
                        break;
                    }
                    rctx.request_repaint();
                }
            })
            .expect("Thread starten");
        Self { job_tx, msg_tx, rx, ctx }
    }

    pub fn request_preview(&self, id: u64, project: Project, inputs: ImageInputs) {
        let _ = self.job_tx.send(PreviewJob { id, project, inputs });
    }

    pub fn export(&self, project: Project, inputs: ImageInputs, dir: PathBuf) {
        let tx = self.msg_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let ptx = tx.clone();
            let pctx = ctx.clone();
            let progress = move |s: &str| {
                let _ = ptx.send(WorkerMsg::ExportProgress(s.to_string()));
                pctx.request_repaint();
            };
            let result = export_all(&project, &inputs, &dir, &progress);
            let _ = tx.send(WorkerMsg::ExportDone(result));
            ctx.request_repaint();
        });
    }

    pub fn load_image(&self, slot: ImageSlot, path: PathBuf) {
        let tx = self.msg_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = load_image(&path);
            let _ = tx.send(WorkerMsg::ImageLoaded { slot, path, result });
            ctx.request_repaint();
        });
    }
}
