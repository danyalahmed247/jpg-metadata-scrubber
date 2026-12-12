use egui::{Color32, RichText, Ui};
use scrubber_core::{InspectionReport, PlannedAction};

pub fn render_inspector_panel(
    ui: &mut Ui,
    file_name: &str,
    path_str: &str,
    inspection: Option<&InspectionReport>,
    inspect_error: Option<&str>,
    close_requested: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.heading("Metadata Inspector");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("✕").on_hover_text("Close Inspector").clicked() {
                *close_requested = true;
            }
        });
    });
    ui.label(RichText::new(file_name).strong());
    ui.label(
        RichText::new(path_str)
            .small()
            .color(Color32::from_gray(150)),
    );
    ui.separator();

    if let Some(err) = inspect_error {
        ui.colored_label(
            Color32::from_rgb(239, 68, 68),
            format!("Parse error: {err}"),
        );
        return;
    }

    let Some(r) = inspection else {
        ui.label("No inspection data available.");
        return;
    };

    let dims = match (r.width, r.height) {
        (Some(w), Some(h)) => format!("{w} × {h}"),
        _ => "Unknown".to_string(),
    };
    let mode = if r.is_progressive {
        "Progressive"
    } else {
        "Baseline"
    };
    let dpi = match r.jfif_dpi {
        Some((x, y)) => format!("{x} × {y} DPI"),
        None => "None".to_string(),
    };

    egui::Grid::new("inspector_summary_grid")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            ui.label("Dimensions:");
            ui.label(format!("{dims} ({mode})"));
            ui.end_row();

            ui.label("File Size:");
            ui.label(format_bytes(r.total_bytes));
            ui.end_row();

            ui.label("Removable:");
            ui.colored_label(
                if r.estimated_removable_bytes > 0 {
                    Color32::from_rgb(248, 113, 113)
                } else {
                    Color32::from_rgb(74, 222, 128)
                },
                format_bytes(r.estimated_removable_bytes),
            );
            ui.end_row();

            ui.label("Print DPI:");
            ui.label(dpi);
            ui.end_row();

            ui.label("Components:");
            ui.label(
                r.components
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "?".to_string()),
            );
            ui.end_row();
        });

    ui.add_space(8.0);
    ui.label(RichText::new("Detected Provenance & Metadata").strong());
    ui.add_space(4.0);

    egui::Frame::group(ui.style()).show(ui, |ui| {
        indicator_row(
            ui,
            "C2PA (APP11 JUMBF)",
            r.has_c2pa,
            &format!("{} segs, {}", r.c2pa_segments, format_bytes(r.c2pa_bytes)),
        );
        if !r.c2pa_indicators.is_empty() {
            ui.label(
                RichText::new(format!("  Indicators: {}", r.c2pa_indicators.join(", ")))
                    .small()
                    .color(Color32::from_rgb(252, 165, 165)),
            );
        }

        indicator_row(
            ui,
            "AI DigitalSourceType",
            r.has_ai_source_tag,
            r.digital_source_type.as_deref().unwrap_or("Not found"),
        );
        indicator_row(
            ui,
            "Photoshop 8BIM (APP13)",
            r.has_photoshop_irb,
            if r.has_photoshop_irb {
                "Present"
            } else {
                "None"
            },
        );
        indicator_row(
            ui,
            "Photoshop Ducky (APP12)",
            r.has_ducky,
            if r.has_ducky { "Present" } else { "None" },
        );
        indicator_row(
            ui,
            "XMP / ExtendedXMP",
            r.has_xmp,
            if r.has_xmp { "Present" } else { "None" },
        );
        indicator_row(
            ui,
            "EXIF (APP1)",
            r.has_exif,
            &match r.exif_orientation {
                Some(o) if (2..=8).contains(&o) => format!("Orientation={o} (preserved)"),
                Some(o) => format!("Orientation={o} (stripped)"),
                None => "None".to_string(),
            },
        );
        indicator_row(
            ui,
            "Trailing Post-EOI",
            r.trailing_bytes_after_eoi > 0,
            &format!("{} bytes", r.trailing_bytes_after_eoi),
        );
    });

    ui.add_space(8.0);
    ui.label(RichText::new("Preserved Functionality").strong());
    ui.add_space(4.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("ICC Color Profile:");
            if r.has_icc_profile {
                ui.colored_label(
                    Color32::from_rgb(74, 222, 128),
                    format!("Kept ({})", format_bytes(r.icc_bytes)),
                );
            } else {
                ui.label("None");
            }
        });
        ui.horizontal(|ui| {
            ui.label("Adobe APP14 Transform:");
            if r.has_adobe_app14 {
                ui.colored_label(
                    Color32::from_rgb(74, 222, 128),
                    format!(
                        "Kept (transform={})",
                        r.adobe_color_transform
                            .map(|t| t.to_string())
                            .unwrap_or_else(|| "?".to_string())
                    ),
                );
            } else {
                ui.label("None");
            }
        });
    });

    ui.add_space(8.0);
    ui.label(RichText::new(format!("JPEG Marker Segments ({})", r.segments.len())).strong());
    ui.add_space(4.0);

    egui::ScrollArea::vertical()
        .id_salt("inspector_segments_scroll")
        .max_height(320.0)
        .show(ui, |ui| {
            egui::Grid::new("inspector_segments_grid")
                .num_columns(4)
                .striped(true)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Marker").strong().small());
                    ui.label(RichText::new("Size").strong().small());
                    ui.label(RichText::new("Action").strong().small());
                    ui.label(RichText::new("Category").strong().small());
                    ui.end_row();

                    for seg in &r.segments {
                        ui.label(
                            RichText::new(format!("{} {}", seg.marker_hex, seg.name))
                                .monospace()
                                .small(),
                        );
                        ui.label(RichText::new(format_bytes(seg.raw_bytes)).small());

                        let (label, color) = match seg.planned_action {
                            PlannedAction::Keep => ("KEEP", Color32::from_rgb(74, 222, 128)),
                            PlannedAction::Sanitize => {
                                ("SANITIZE", Color32::from_rgb(251, 191, 36))
                            }
                            PlannedAction::Strip => ("STRIP", Color32::from_rgb(248, 113, 113)),
                        };
                        ui.colored_label(color, RichText::new(label).strong().small());
                        ui.label(RichText::new(&seg.category).small());
                        ui.end_row();
                    }
                });
        });
}

fn indicator_row(ui: &mut Ui, label: &str, active: bool, detail: &str) {
    ui.horizontal(|ui| {
        let dot_color = if active {
            Color32::from_rgb(248, 113, 113)
        } else {
            Color32::from_gray(110)
        };
        ui.colored_label(dot_color, if active { "●" } else { "○" });
        ui.label(RichText::new(label).small());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(detail).small().color(Color32::from_gray(180)));
        });
    });
}

pub fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}
