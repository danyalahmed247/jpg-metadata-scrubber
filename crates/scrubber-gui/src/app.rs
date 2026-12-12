use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;

use eframe::egui;
use egui::{Color32, RichText, Ui};
use rayon::prelude::*;
use scrubber_core::{
    clean_jpeg, discover_jpegs, inspect_jpeg, verify_pixels, CleanReport, InspectionReport,
    SafeOutputWriter,
};

use crate::inspector_ui::{format_bytes, render_inspector_panel};

#[derive(Debug, Clone)]
enum ItemStatus {
    Ready,
    Cleaning,
    Cleaned {
        report: CleanReport,
        output_path: PathBuf,
        pixel_verified: Option<bool>,
    },
    Failed(String),
}

struct QueueItem {
    path: PathBuf,
    base_root: Option<PathBuf>,
    file_name: String,
    inspection: Option<InspectionReport>,
    inspect_error: Option<String>,
    status: ItemStatus,
}

enum WorkerEvent {
    ItemFinished { idx: usize, status: ItemStatus },
    AllDone,
}

pub struct ScrubberApp {
    items: Vec<QueueItem>,
    seen_paths: HashSet<PathBuf>,
    selected_index: Option<usize>,
    output_dir: Option<PathBuf>,
    custom_output_dir: bool,
    verify_pixels: bool,
    is_cleaning: bool,
    progress_done: usize,
    progress_total: usize,
    rx: Option<mpsc::Receiver<WorkerEvent>>,
    last_banner: Option<String>,
}

impl ScrubberApp {
    pub fn new(initial_paths: Vec<PathBuf>) -> Self {
        let mut app = Self {
            items: Vec::new(),
            seen_paths: HashSet::new(),
            selected_index: None,
            output_dir: None,
            custom_output_dir: false,
            verify_pixels: true,
            is_cleaning: false,
            progress_done: 0,
            progress_total: 0,
            rx: None,
            last_banner: None,
        };
        if !initial_paths.is_empty() {
            app.enqueue_paths(&initial_paths);
        }
        app
    }

    fn enqueue_paths(&mut self, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }

        if !self.custom_output_dir && self.output_dir.is_none() {
            if let Some(first) = paths.first() {
                self.output_dir = Some(SafeOutputWriter::default_output_dir(first));
            }
        }

        let excluded = self.output_dir.as_deref();
        let Ok(discovered) = discover_jpegs(paths, excluded) else {
            return;
        };

        for entry in discovered {
            let canon = fs::canonicalize(&entry.path).unwrap_or_else(|_| entry.path.clone());
            if !self.seen_paths.insert(canon) {
                continue;
            }

            let file_name = entry
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("unknown.jpg")
                .to_string();

            let (inspection, inspect_error) = match fs::read(&entry.path) {
                Ok(bytes) => match inspect_jpeg(&bytes) {
                    Ok(report) => (Some(report), None),
                    Err(err) => (None, Some(err.to_string())),
                },
                Err(err) => (None, Some(err.to_string())),
            };

            self.items.push(QueueItem {
                path: entry.path,
                base_root: entry.base_root,
                file_name,
                inspection,
                inspect_error,
                status: ItemStatus::Ready,
            });
        }

        if self.selected_index.is_none() && !self.items.is_empty() {
            self.selected_index = Some(0);
        }
    }

    fn start_cleaning(&mut self, ctx: &egui::Context) {
        if self.is_cleaning || self.items.is_empty() {
            return;
        }

        let out_dir = self.output_dir.clone().unwrap_or_else(|| {
            let first = &self.items[0].path;
            SafeOutputWriter::default_output_dir(first)
        });
        self.output_dir = Some(out_dir.clone());

        for item in &mut self.items {
            item.status = ItemStatus::Cleaning;
        }

        self.is_cleaning = true;
        self.progress_done = 0;
        self.progress_total = self.items.len();
        self.last_banner = None;

        let jobs: Vec<(usize, PathBuf, Option<PathBuf>)> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| (i, item.path.clone(), item.base_root.clone()))
            .collect();

        let verify = self.verify_pixels;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx_clone = ctx.clone();

        std::thread::spawn(move || {
            jobs.into_par_iter().for_each(|(idx, path, base_root)| {
                let status = process_clean_job(&path, base_root.as_deref(), &out_dir, verify);
                let _ = tx.send(WorkerEvent::ItemFinished { idx, status });
                ctx_clone.request_repaint();
            });
            let _ = tx.send(WorkerEvent::AllDone);
            ctx_clone.request_repaint();
        });
    }

    fn poll_worker(&mut self) {
        let mut finished_all = false;
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    WorkerEvent::ItemFinished { idx, status } => {
                        if let Some(item) = self.items.get_mut(idx) {
                            item.status = status;
                        }
                        self.progress_done += 1;
                    }
                    WorkerEvent::AllDone => {
                        finished_all = true;
                    }
                }
            }
        }

        if finished_all {
            self.is_cleaning = false;
            self.rx = None;

            let cleaned_count = self
                .items
                .iter()
                .filter(|i| matches!(i.status, ItemStatus::Cleaned { .. }))
                .count();
            let failed_count = self
                .items
                .iter()
                .filter(|i| matches!(i.status, ItemStatus::Failed(_)))
                .count();
            let total_removed: usize = self
                .items
                .iter()
                .filter_map(|i| match &i.status {
                    ItemStatus::Cleaned { report, .. } => Some(report.bytes_removed),
                    _ => None,
                })
                .sum();

            let out_label = self
                .output_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();

            self.last_banner = Some(if failed_count == 0 {
                format!(
                    "Cleaned {cleaned_count} file(s) to {out_label} — Stripped {} of metadata — 0 originals modified.",
                    format_bytes(total_removed)
                )
            } else {
                format!(
                    "Cleaned {cleaned_count} file(s), {failed_count} failed — Stripped {} — 0 originals modified.",
                    format_bytes(total_removed)
                )
            });
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = dropped.into_iter().filter_map(|f| f.path).collect();
        self.enqueue_paths(&paths);
    }
}

fn process_clean_job(
    input_path: &PathBuf,
    base_root: Option<&std::path::Path>,
    out_dir: &std::path::Path,
    verify: bool,
) -> ItemStatus {
    let original = match fs::read(input_path) {
        Ok(b) => b,
        Err(err) => return ItemStatus::Failed(format!("Read error: {err}")),
    };

    let cleaned = match clean_jpeg(&original) {
        Ok(res) => res,
        Err(err) => return ItemStatus::Failed(err.to_string()),
    };

    let pixel_verified = if verify {
        match verify_pixels(&original, &cleaned.cleaned_bytes) {
            Ok(pv) if pv.identical => Some(true),
            Ok(_) => {
                return ItemStatus::Failed("Pixel verification mismatch (SHA-256)".to_string());
            }
            Err(err) => return ItemStatus::Failed(format!("Verify error: {err}")),
        }
    } else {
        None
    };

    match SafeOutputWriter::write_cleaned(input_path, base_root, out_dir, &cleaned.cleaned_bytes) {
        Ok(output_path) => ItemStatus::Cleaned {
            report: cleaned.report,
            output_path,
            pixel_verified,
        },
        Err(err) => ItemStatus::Failed(err.to_string()),
    }
}

impl eframe::App for ScrubberApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
        self.handle_dropped_files(ctx);

        self.render_top_toolbar(ctx);
        self.render_bottom_bar(ctx);
        self.render_inspector_drawer(ctx);
        self.render_central_queue(ctx);
    }
}

impl ScrubberApp {
    fn render_top_toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_toolbar")
            .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(10.0))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(!self.is_cleaning, |ui| {
                        if ui.button("➕ Add JPEGs...").clicked() {
                            if let Some(files) = rfd::FileDialog::new()
                                .add_filter("JPEG Images", &["jpg", "jpeg", "JPG", "JPEG"])
                                .pick_files()
                            {
                                self.enqueue_paths(&files);
                            }
                        }

                        if ui.button("📁 Add Folder...").clicked() {
                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                self.enqueue_paths(&[folder]);
                            }
                        }
                    });

                    ui.separator();
                    ui.checkbox(&mut self.verify_pixels, "Verify Bit-Exact Pixels (SHA-256)");

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(
                                "🔒 Non-Destructive Mode: Originals are never overwritten",
                            )
                            .color(Color32::from_rgb(74, 222, 128))
                            .strong(),
                        );
                    });
                });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Output Folder:").strong());
                    let out_text = self
                        .output_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "<Auto: first_input_folder/cleaned>".to_string());
                    ui.label(RichText::new(out_text).monospace());

                    ui.add_enabled_ui(!self.is_cleaning, |ui| {
                        if ui.button("Choose Output Folder...").clicked() {
                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                self.output_dir = Some(folder);
                                self.custom_output_dir = true;
                            }
                        }
                    });

                    let can_open = self.output_dir.as_ref().is_some_and(|p| p.exists());
                    if ui
                        .add_enabled(can_open, egui::Button::new("Open Output Folder"))
                        .clicked()
                    {
                        if let Some(dir) = &self.output_dir {
                            let _ = open::that(dir);
                        }
                    }
                });
            });
    }

    fn render_bottom_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("bottom_bar")
            .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(10.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let can_clean = !self.items.is_empty() && !self.is_cleaning;
                    let clean_btn =
                        egui::Button::new(RichText::new("Clean All to Output Folder").strong())
                            .fill(Color32::from_rgb(15, 118, 110));

                    if ui.add_enabled(can_clean, clean_btn).clicked() {
                        self.start_cleaning(ctx);
                    }

                    if ui
                        .add_enabled(
                            !self.is_cleaning && !self.items.is_empty(),
                            egui::Button::new("Clear Queue"),
                        )
                        .clicked()
                    {
                        self.items.clear();
                        self.seen_paths.clear();
                        self.selected_index = None;
                        self.last_banner = None;
                        self.progress_done = 0;
                        self.progress_total = 0;
                        if !self.custom_output_dir {
                            self.output_dir = None;
                        }
                    }

                    ui.add_space(12.0);
                    if self.is_cleaning && self.progress_total > 0 {
                        let frac = self.progress_done as f32 / self.progress_total as f32;
                        ui.add(
                            egui::ProgressBar::new(frac)
                                .text(format!(
                                    "Cleaning {}/{}...",
                                    self.progress_done, self.progress_total
                                ))
                                .desired_width(240.0),
                        );
                    } else if let Some(banner) = &self.last_banner {
                        ui.label(
                            RichText::new(banner)
                                .color(Color32::from_rgb(134, 239, 172))
                                .strong(),
                        );
                    } else if !self.items.is_empty() {
                        ui.label(format!(
                            "{} file(s) queued — click any row to inspect segments",
                            self.items.len()
                        ));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                .weak()
                                .small(),
                        );
                    });
                });
            });
    }

    fn render_inspector_drawer(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.selected_index else {
            return;
        };
        let Some(item) = self.items.get(idx) else {
            self.selected_index = None;
            return;
        };

        let mut close_requested = false;
        let file_name = item.file_name.clone();
        let path_str = item.path.display().to_string();
        let inspection = item.inspection.clone();
        let inspect_error = item.inspect_error.clone();

        egui::SidePanel::right("inspector_drawer")
            .resizable(true)
            .default_width(380.0)
            .min_width(300.0)
            .show(ctx, |ui| {
                render_inspector_panel(
                    ui,
                    &file_name,
                    &path_str,
                    inspection.as_ref(),
                    inspect_error.as_deref(),
                    &mut close_requested,
                );
            });

        if close_requested {
            self.selected_index = None;
        }
    }

    fn render_central_queue(&mut self, ctx: &egui::Context) {
        let is_hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.items.is_empty() {
                ui.centered_and_justified(|ui| {
                    let stroke_color = if is_hovering_files {
                        Color32::from_rgb(16, 185, 129)
                    } else {
                        Color32::from_gray(90)
                    };
                    egui::Frame::none()
                        .stroke(egui::Stroke::new(2.0_f32, stroke_color))
                        .rounding(12.0)
                        .inner_margin(40.0)
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.heading("Drag & Drop Photoshop JPEGs or Folders Here");
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Losslessly removes C2PA Content Credentials (APP11), AI DigitalSourceType, Photoshop 8BIM, EXIF, and XMP while preserving ICC profiles, DPI, and exact pixels.")
                                        .color(Color32::from_gray(170)),
                                );
                            });
                        });
                });
                return;
            }

            egui::ScrollArea::both()
                .id_salt("queue_table_scroll")
                .show(ui, |ui| {
                    egui::Grid::new("queue_grid")
                        .num_columns(5)
                        .striped(true)
                        .spacing([14.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new("File & Dimensions").strong());
                            ui.label(RichText::new("Detected Metadata").strong());
                            ui.label(RichText::new("Preserved").strong());
                            ui.label(RichText::new("Removable").strong());
                            ui.label(RichText::new("Status / Output").strong());
                            ui.end_row();

                            for idx in 0..self.items.len() {
                                let is_selected = self.selected_index == Some(idx);
                                let item = &self.items[idx];

                                let dims = item
                                    .inspection
                                    .as_ref()
                                    .and_then(|r| match (r.width, r.height) {
                                        (Some(w), Some(h)) => Some(format!("{w}×{h}")),
                                        _ => None,
                                    })
                                    .unwrap_or_else(|| "?".to_string());

                                let label_text = format!("{}  ({dims})", item.file_name);
                                if ui.selectable_label(is_selected, label_text).clicked() {
                                    self.selected_index = Some(idx);
                                }

                                ui.horizontal_wrapped(|ui| {
                                    if let Some(r) = &item.inspection {
                                        if r.has_c2pa {
                                            badge(ui, "C2PA", Color32::from_rgb(185, 28, 28));
                                        }
                                        if r.has_ai_source_tag {
                                            badge(ui, "AI Tag", Color32::from_rgb(185, 28, 28));
                                        }
                                        if r.has_photoshop_irb {
                                            badge(ui, "Photoshop 8BIM", Color32::from_rgb(194, 65, 12));
                                        }
                                        if r.has_ducky {
                                            badge(ui, "Ducky", Color32::from_rgb(194, 65, 12));
                                        }
                                        if r.has_exif || r.has_xmp {
                                            badge(ui, "EXIF/XMP", Color32::from_rgb(161, 98, 7));
                                        }
                                        if r.trailing_bytes_after_eoi > 0 {
                                            badge(ui, "Trailing", Color32::from_rgb(161, 98, 7));
                                        }
                                        if !r.has_c2pa
                                            && !r.has_ai_source_tag
                                            && !r.has_photoshop_irb
                                            && !r.has_ducky
                                            && !r.has_exif
                                            && !r.has_xmp
                                            && r.trailing_bytes_after_eoi == 0
                                        {
                                            ui.label(RichText::new("Clean").color(Color32::from_gray(140)));
                                        }
                                    } else if item.inspect_error.is_some() {
                                        badge(ui, "Invalid JPEG", Color32::from_rgb(185, 28, 28));
                                    }
                                });

                                ui.horizontal_wrapped(|ui| {
                                    if let Some(r) = &item.inspection {
                                        if r.has_icc_profile {
                                            badge(ui, "ICC Color", Color32::from_rgb(21, 128, 61));
                                        }
                                        if r.has_adobe_app14 {
                                            badge(ui, "CMYK/Adobe", Color32::from_rgb(21, 128, 61));
                                        }
                                        if let Some((xd, yd)) = r.jfif_dpi {
                                            if xd > 0 && yd > 0 {
                                                badge(ui, &format!("{xd} DPI"), Color32::from_rgb(21, 128, 61));
                                            }
                                        }
                                    }
                                });

                                let removable = item
                                    .inspection
                                    .as_ref()
                                    .map(|r| format_bytes(r.estimated_removable_bytes))
                                    .unwrap_or_else(|| "-".to_string());
                                ui.label(removable);

                                match &item.status {
                                    ItemStatus::Ready => {
                                        ui.label("Ready");
                                    }
                                    ItemStatus::Cleaning => {
                                        ui.colored_label(Color32::from_rgb(251, 191, 36), "Cleaning...");
                                    }
                                    ItemStatus::Cleaned {
                                        report,
                                        output_path,
                                        pixel_verified,
                                    } => {
                                        let v_str = match pixel_verified {
                                            Some(true) => ", Pixels Verified ✓",
                                            Some(false) => ", Pixel Mismatch!",
                                            None => "",
                                        };
                                        let out_name = output_path
                                            .file_name()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("");
                                        ui.colored_label(
                                            Color32::from_rgb(74, 222, 128),
                                            format!(
                                                "Cleaned (-{}{v_str}) -> {out_name}",
                                                format_bytes(report.bytes_removed)
                                            ),
                                        );
                                    }
                                    ItemStatus::Failed(err) => {
                                        ui.colored_label(Color32::from_rgb(248, 113, 113), format!("Error: {err}"));
                                    }
                                }

                                ui.end_row();
                            }
                        });
                });

            if is_hovering_files {
                let rect = ui.max_rect();
                ui.painter().rect_filled(
                    rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(15, 118, 110, 45),
                );
                ui.painter().rect_stroke(
                    rect.shrink(4.0),
                    8.0,
                    egui::Stroke::new(2.5_f32, Color32::from_rgb(16, 185, 129)),
                );
            }
        });
    }
}

fn badge(ui: &mut Ui, text: &str, bg: Color32) {
    egui::Frame::none()
        .fill(bg)
        .rounding(4.0)
        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(Color32::WHITE).small().strong());
        });
}
