// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! PDF report generator using genpdf
//!
//! Generates professional PDF reports from forensic report data.

use genpdf::{
    elements::{Break, LinearLayout, Paragraph, TableLayout},
    fonts, style, Alignment, Document, Element,
};
use std::path::Path;

use super::error::{ReportError, ReportResult};
use super::format_helpers::{appendix_label, has_text, text_blocks, TextBlock};
use super::types::*;

/// Keep provenance and page numbers in the margin, including on continued pages.
/// A trailing paragraph can otherwise produce a page containing only the footer.
struct ReportPages {
    provenance: String,
    page: usize,
}

impl genpdf::PageDecorator for ReportPages {
    fn decorate_page<'a>(
        &mut self,
        context: &genpdf::Context,
        mut area: genpdf::render::Area<'a>,
        style: style::Style,
    ) -> Result<genpdf::render::Area<'a>, genpdf::error::Error> {
        self.page += 1;
        area.add_margins(genpdf::Margins::all(15));
        let mut footer = area.clone();
        footer.add_offset(genpdf::Position::new(
            0,
            area.size().height + genpdf::Mm::from(3),
        ));
        footer.set_height(genpdf::Mm::from(10));
        Paragraph::new(format!("{} | Page {}", self.provenance, self.page))
            .aligned(Alignment::Center)
            .styled(style::Style::new().with_font_size(8))
            .render(context, footer, style)?;
        Ok(area)
    }
}

/// Move the heading and first few digest rows together when the page is
/// nearly full. The next render must always progress, even on small pages.
struct HashTableSpace {
    rows: usize,
    checked: bool,
}

impl Element for HashTableSpace {
    fn render(
        &mut self,
        _context: &genpdf::Context,
        area: genpdf::render::Area<'_>,
        _style: style::Style,
    ) -> Result<genpdf::RenderResult, genpdf::error::Error> {
        let minimum = genpdf::Mm::from(20.0 + 9.0 * self.rows.min(5) as f64);
        if !self.checked && area.size().height < minimum {
            self.checked = true;
            return Ok(genpdf::RenderResult {
                size: genpdf::Size::new(1, 0),
                has_more: true,
            });
        }
        Ok(genpdf::RenderResult::default())
    }
}

/// PDF generator for forensic reports
pub struct PdfGenerator {
    /// Font family for the document
    #[allow(dead_code)]
    font_family: Option<fonts::FontFamily<fonts::FontData>>,
}

impl PdfGenerator {
    /// Create a new PDF generator
    pub fn new() -> Self {
        Self { font_family: None }
    }

    /// Create a PDF generator with a custom font
    pub fn with_font(font_path: impl AsRef<Path>) -> ReportResult<Self> {
        let font_path = font_path.as_ref();
        let dir = font_path.parent().ok_or_else(|| {
            ReportError::Pdf(format!("Invalid font path: {}", font_path.display()))
        })?;
        let stem = font_path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| {
                ReportError::Pdf(format!("Invalid font filename: {}", font_path.display()))
            })?;

        let font_family =
            fonts::from_files(dir.to_str().unwrap_or("."), stem, None).map_err(|e| {
                ReportError::Pdf(format!(
                    "Failed to load font '{}': {}",
                    font_path.display(),
                    e
                ))
            })?;

        Ok(Self {
            font_family: Some(font_family),
        })
    }

    // Desktop bundles may start in any working directory. Keep the four
    // matching faces together, independent of system font names and paths.
    fn load_fonts() -> ReportResult<fonts::FontFamily<fonts::FontData>> {
        let face = |bytes: &[u8]| {
            fonts::FontData::new(bytes.to_vec(), None)
                .map_err(|err| ReportError::Pdf(format!("Invalid bundled font: {err}")))
        };
        Ok(fonts::FontFamily {
            regular: face(include_bytes!("../../fonts/LiberationSans-Regular.ttf"))?,
            bold: face(include_bytes!("../../fonts/LiberationSans-Bold.ttf"))?,
            italic: face(include_bytes!("../../fonts/LiberationSans-Italic.ttf"))?,
            bold_italic: face(include_bytes!("../../fonts/LiberationSans-BoldItalic.ttf"))?,
        })
    }

    /// Generate a PDF report
    ///
    /// If the report has a `report_type` of `"chain_of_custody"` or `"evidence_collection"`,
    /// the output is rendered using the corresponding government form layout.
    /// Otherwise, the standard forensic examination report layout is used.
    pub fn generate(
        &self,
        report: &ForensicReport,
        output_path: impl AsRef<Path>,
    ) -> ReportResult<()> {
        // Use pre-loaded custom font if available, otherwise use the bundled family
        let font_family = match &self.font_family {
            Some(f) => f.clone(),
            None => Self::load_fonts()?,
        };

        // Dispatch to form-specific renderers based on report_type
        match report.report_type.as_deref() {
            Some("chain_of_custody") => {
                return super::pdf_coc_form7::generate_coc_form7(report, font_family, output_path);
            }
            Some("evidence_collection") => {
                return super::pdf_evidence_collection::generate_evidence_collection(
                    report,
                    font_family,
                    output_path,
                );
            }
            _ => {}
        }

        let mut doc = Document::new(font_family);

        // Configure document
        doc.set_title(&report.metadata.title);
        doc.set_minimal_conformance();
        doc.set_page_decorator(ReportPages {
            provenance: format!(
                "{} | Generated by {} on {}",
                report.metadata.classification.as_str(),
                report.metadata.generated_by,
                report.metadata.generated_at.format("%Y-%m-%d %H:%M:%S UTC")
            ),
            page: 0,
        });
        doc.set_font_size(9);
        doc.set_line_spacing(1.18);

        // Build document content
        self.add_header(&mut doc, report)?;
        self.add_case_info(&mut doc, report)?;

        if report.executive_summary.is_some() {
            self.add_executive_summary(&mut doc, report)?;
        }

        if report.scope.is_some() {
            self.add_scope(&mut doc, report)?;
        }

        if report.methodology.is_some() {
            self.add_methodology(&mut doc, report)?;
        }

        if !report.evidence_items.is_empty() {
            self.add_evidence_section(&mut doc, report)?;
        }

        if report.evidence_collection.is_some() {
            self.add_evidence_collection_section(&mut doc, report)?;
        }

        if !report.chain_of_custody.is_empty() {
            self.add_chain_of_custody_section(&mut doc, report)?;
        }

        if !report.findings.is_empty() {
            self.add_findings_section(&mut doc, report)?;
        }

        if !report.timeline.is_empty() {
            self.add_timeline_section(&mut doc, report)?;
        }

        if !report.hash_records.is_empty() {
            self.add_hash_section(&mut doc, report)?;
        }

        if !report.tools.is_empty() {
            self.add_tools_section(&mut doc, report)?;
        }

        if report.conclusions.is_some() {
            self.add_conclusions(&mut doc, report)?;
        }

        if has_text(report.notes.as_deref()) {
            self.add_notes_section(&mut doc, report)?;
        }

        if !report.appendices.is_empty() {
            self.add_appendices_section(&mut doc, report)?;
        }

        if !report.signatures.is_empty() {
            self.add_signatures_section(&mut doc, report)?;
        }

        // Render to file
        doc.render_to_file(output_path)
            .map_err(|e| ReportError::Pdf(e.to_string()))?;

        Ok(())
    }

    fn add_header(&self, doc: &mut Document, report: &ForensicReport) -> ReportResult<()> {
        // Classification banner
        let classification = report.metadata.classification.as_str();
        doc.push(
            Paragraph::new(classification)
                .aligned(Alignment::Center)
                .styled(style::Style::new().bold().with_font_size(12)),
        );

        doc.push(Break::new(0.5));

        // Title
        doc.push(
            Paragraph::new(&report.metadata.title)
                .aligned(Alignment::Center)
                .styled(style::Style::new().bold().with_font_size(18)),
        );

        // Subtitle
        let subtitle = format!(
            "Report #{} | Version {}",
            report.metadata.report_number, report.metadata.version
        );
        doc.push(
            Paragraph::new(subtitle)
                .aligned(Alignment::Center)
                .styled(style::Style::new().with_font_size(10)),
        );

        doc.push(Break::new(1.0));

        Ok(())
    }

    fn add_case_info(&self, doc: &mut Document, report: &ForensicReport) -> ReportResult<()> {
        self.add_section_header(doc, "Case Information");

        let mut layout = LinearLayout::vertical();

        layout.push(self.info_row("Case Number:", &report.case_info.case_number));

        if let Some(ref name) = report.case_info.case_name {
            layout.push(self.info_row("Case Name:", name));
        }

        if let Some(ref agency) = report.case_info.agency {
            layout.push(self.info_row("Agency:", agency));
        }

        if let Some(ref requestor) = report.case_info.requestor {
            layout.push(self.info_row("Requestor:", requestor));
        }

        doc.push(layout);

        // Examiner info
        doc.push(Break::new(0.5));
        doc.push(Paragraph::new("Examiner").styled(style::Style::new().bold().with_font_size(12)));

        let mut examiner_layout = LinearLayout::vertical();
        examiner_layout.push(self.info_row("Name:", &report.examiner.name));

        if let Some(ref title) = report.examiner.title {
            examiner_layout.push(self.info_row("Title:", title));
        }

        if let Some(ref org) = report.examiner.organization {
            examiner_layout.push(self.info_row("Organization:", org));
        }

        if !report.examiner.certifications.is_empty() {
            let certs = report.examiner.certifications.join(", ");
            examiner_layout.push(self.info_row("Certifications:", &certs));
        }

        doc.push(examiner_layout);
        doc.push(Break::new(1.0));

        Ok(())
    }

    fn add_executive_summary(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        self.add_section_header(doc, "Executive Summary");

        if let Some(ref summary) = report.executive_summary {
            self.push_rich_text(doc, summary, 10);
        }

        doc.push(Break::new(1.0));
        Ok(())
    }

    fn add_scope(&self, doc: &mut Document, report: &ForensicReport) -> ReportResult<()> {
        self.add_section_header(doc, "Scope of Examination");

        if let Some(ref scope) = report.scope {
            self.push_rich_text(doc, scope, 10);
        }

        doc.push(Break::new(1.0));
        Ok(())
    }

    fn add_methodology(&self, doc: &mut Document, report: &ForensicReport) -> ReportResult<()> {
        self.add_section_header(doc, "Methodology");

        if let Some(ref methodology) = report.methodology {
            self.push_rich_text(doc, methodology, 10);
        }

        doc.push(Break::new(1.0));
        Ok(())
    }

    fn add_evidence_section(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        self.add_section_header(doc, "Evidence Examined");

        // Create table
        let mut table = TableLayout::new(vec![1, 3, 2, 2]);
        table.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));

        // Header row
        table
            .row()
            .element(Paragraph::new("ID").styled(style::Style::new().bold()))
            .element(Paragraph::new("Description").styled(style::Style::new().bold()))
            .element(Paragraph::new("Type").styled(style::Style::new().bold()))
            .element(Paragraph::new("Serial").styled(style::Style::new().bold()))
            .push()
            .map_err(|e| ReportError::Pdf(e.to_string()))?;

        // Data rows
        for item in &report.evidence_items {
            table
                .row()
                .element(Paragraph::new(&item.evidence_id))
                .element(Paragraph::new(wrap_long_tokens(&item.description, 27)))
                .element(Paragraph::new(item.evidence_type.as_str()))
                .element(Paragraph::new(item.serial_number.as_deref().unwrap_or("-")))
                .push()
                .map_err(|e| ReportError::Pdf(e.to_string()))?;
        }

        doc.push(table);
        for item in &report.evidence_items {
            if let Some(notes) = item.notes.as_deref().filter(|notes| !notes.is_empty()) {
                doc.push(Paragraph::new(wrap_long_tokens(
                    &format!("{} — {}", item.evidence_id, notes),
                    65,
                )));
            }
        }
        doc.push(Break::new(1.0));

        Ok(())
    }

    fn add_evidence_collection_section(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        let Some(ev) = &report.evidence_collection else {
            return Ok(());
        };

        self.add_section_header(doc, "Evidence Collection");
        doc.push(self.info_row("Collection Date:", &ev.collection_date));
        doc.push(self.info_row("Collecting Officer:", &ev.collecting_officer));
        doc.push(self.info_row("Authorization:", &ev.authorization));

        if let Some(ref authority) = ev.authorizing_authority {
            doc.push(self.info_row("Authorizing Authority:", authority));
        }
        if !ev.witnesses.is_empty() {
            doc.push(self.info_row("Witnesses:", &ev.witnesses.join(", ")));
        }

        doc.push(Break::new(0.5));

        if !ev.collected_items.is_empty() {
            let mut table = TableLayout::new(vec![1, 3, 2, 2, 2]);
            table.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));

            table
                .row()
                .element(Paragraph::new("Item").styled(style::Style::new().bold()))
                .element(Paragraph::new("Description").styled(style::Style::new().bold()))
                .element(Paragraph::new("Device Type").styled(style::Style::new().bold()))
                .element(Paragraph::new("Serial").styled(style::Style::new().bold()))
                .element(Paragraph::new("Condition").styled(style::Style::new().bold()))
                .push()
                .map_err(|e| ReportError::Pdf(e.to_string()))?;

            for item in &ev.collected_items {
                let device_type = if item.device_type.trim().is_empty() {
                    item.item_type.as_str()
                } else {
                    item.device_type.as_str()
                };

                table
                    .row()
                    .element(Paragraph::new(&item.item_number))
                    .element(Paragraph::new(wrap_long_tokens(&item.description, 27)))
                    .element(Paragraph::new(device_type))
                    .element(Paragraph::new(item.serial_number.as_deref().unwrap_or("-")))
                    .element(Paragraph::new(&item.condition))
                    .push()
                    .map_err(|e| ReportError::Pdf(e.to_string()))?;
            }

            doc.push(table);
        }

        if let Some(ref notes) = ev.documentation_notes {
            if !notes.trim().is_empty() {
                doc.push(Break::new(0.5));
                doc.push(
                    Paragraph::new("Documentation Notes")
                        .styled(style::Style::new().bold().with_font_size(10)),
                );
                self.push_rich_text(doc, notes, 9);
            }
        }

        doc.push(Break::new(1.0));
        Ok(())
    }

    fn add_chain_of_custody_section(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        self.add_section_header(doc, "Chain of Custody");

        let mut table = TableLayout::new(vec![2, 1, 2, 2, 3]);
        table.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));

        table
            .row()
            .element(Paragraph::new("Date/Time").styled(style::Style::new().bold()))
            .element(Paragraph::new("Evidence").styled(style::Style::new().bold()))
            .element(Paragraph::new("Released By").styled(style::Style::new().bold()))
            .element(Paragraph::new("Received By").styled(style::Style::new().bold()))
            .element(Paragraph::new("Purpose / Location").styled(style::Style::new().bold()))
            .push()
            .map_err(|e| ReportError::Pdf(e.to_string()))?;

        for record in &report.chain_of_custody {
            let details = match (&record.purpose, &record.location) {
                (Some(purpose), Some(location)) if !purpose.is_empty() && !location.is_empty() => {
                    format!("{} | {}", purpose, location)
                }
                (Some(purpose), _) if !purpose.is_empty() => purpose.clone(),
                (_, Some(location)) if !location.is_empty() => location.clone(),
                _ => "-".to_string(),
            };

            table
                .row()
                .element(Paragraph::new(
                    record.timestamp.format("%Y-%m-%d %H:%M").to_string(),
                ))
                .element(Paragraph::new(&record.evidence_id))
                .element(Paragraph::new(&record.released_by))
                .element(Paragraph::new(&record.received_by))
                .element(Paragraph::new(wrap_long_tokens(&details, 24)))
                .push()
                .map_err(|e| ReportError::Pdf(e.to_string()))?;
        }

        doc.push(table);
        doc.push(Break::new(1.0));
        Ok(())
    }

    fn add_findings_section(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        self.add_section_header(doc, "Findings");

        for finding in &report.findings {
            // Finding header
            let header = format!("{}: {}", finding.finding_id, finding.title);
            doc.push(
                Paragraph::new(wrap_long_tokens(&header, 46))
                    .styled(style::Style::new().bold().with_font_size(11)),
            );

            // Severity and category
            let meta = format!(
                "Severity: {} | Category: {}",
                finding.severity.as_str(),
                finding.category.as_str()
            );
            doc.push(Paragraph::new(meta).styled(style::Style::new().italic().with_font_size(9)));

            doc.push(Break::new(0.25));

            // Description
            self.push_rich_text(doc, &finding.description, 10);

            // Related files
            if !finding.related_files.is_empty() {
                doc.push(Break::new(0.25));
                doc.push(
                    Paragraph::new("Related Files:")
                        .styled(style::Style::new().bold().with_font_size(9)),
                );
                for file in &finding.related_files {
                    for (i, line) in evidence_path_lines(file).into_iter().enumerate() {
                        let prefix = if i == 0 { "  • " } else { "    " };
                        doc.push(
                            Paragraph::new(format!("{prefix}{line}"))
                                .styled(style::Style::new().with_font_size(9)),
                        );
                    }
                }
            }

            if !finding.supporting_evidence.is_empty() {
                doc.push(Break::new(0.25));
                doc.push(
                    Paragraph::new("Supporting Evidence:")
                        .styled(style::Style::new().bold().with_font_size(9)),
                );
                for evidence in &finding.supporting_evidence {
                    doc.push(
                        Paragraph::new(format!("  • {}", wrap_long_tokens(evidence, 54)))
                            .styled(style::Style::new().with_font_size(9)),
                    );
                }
            }

            if let Some(ref notes) = finding.notes {
                doc.push(Break::new(0.25));
                doc.push(
                    Paragraph::new("Analyst Notes:")
                        .styled(style::Style::new().bold().with_font_size(9)),
                );
                self.push_rich_text(doc, notes, 9);
            }

            doc.push(Break::new(0.75));
        }

        Ok(())
    }

    fn add_timeline_section(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        self.add_section_header(doc, "Timeline of Events");

        let mut table = TableLayout::new(vec![2, 2, 5, 2]);
        table.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));

        // Header
        table
            .row()
            .element(Paragraph::new("Timestamp").styled(style::Style::new().bold()))
            .element(Paragraph::new("Type").styled(style::Style::new().bold()))
            .element(Paragraph::new("Description").styled(style::Style::new().bold()))
            .element(Paragraph::new("Source").styled(style::Style::new().bold()))
            .push()
            .map_err(|e| ReportError::Pdf(e.to_string()))?;

        for event in &report.timeline {
            let ts = event.timestamp.format("%Y-%m-%d %H:%M:%S").to_string();
            table
                .row()
                .element(Paragraph::new(ts))
                .element(Paragraph::new(&event.timestamp_type))
                .element(Paragraph::new(wrap_long_tokens(&event.description, 28)))
                .element(Paragraph::new(wrap_long_tokens(&event.source, 18)))
                .push()
                .map_err(|e| ReportError::Pdf(e.to_string()))?;
        }

        doc.push(table);
        doc.push(Break::new(1.0));

        Ok(())
    }

    fn add_hash_section(&self, doc: &mut Document, report: &ForensicReport) -> ReportResult<()> {
        doc.push(HashTableSpace {
            rows: report.hash_records.len(),
            checked: false,
        });
        self.add_section_header(doc, "Hash Verification");

        let mut table = TableLayout::new(vec![2, 1, 4, 2]);
        table.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));

        table
            .row()
            .element(Paragraph::new("Item").styled(style::Style::new().bold()))
            .element(Paragraph::new("Algorithm").styled(style::Style::new().bold()))
            .element(Paragraph::new("Hash Value").styled(style::Style::new().bold()))
            .element(Paragraph::new("Status").styled(style::Style::new().bold()))
            .push()
            .map_err(|e| ReportError::Pdf(e.to_string()))?;

        for record in &report.hash_records {
            let status = match record.verified {
                Some(true) => "Verified",
                Some(false) => "Mismatch",
                None => "Not recorded",
            };

            table
                .row()
                .element(Paragraph::new(&record.item))
                .element(Paragraph::new(record.algorithm.as_str()))
                .element(
                    Paragraph::new(wrap_long_tokens(
                        &record.value,
                        if record.value.len() == 40 { 40 } else { 32 },
                    ))
                    .styled(style::Style::new().with_font_size(8)),
                )
                .element(Paragraph::new(status))
                .push()
                .map_err(|e| ReportError::Pdf(e.to_string()))?;
        }

        doc.push(table);
        doc.push(Break::new(1.0));
        Ok(())
    }

    fn add_tools_section(&self, doc: &mut Document, report: &ForensicReport) -> ReportResult<()> {
        self.add_section_header(doc, "Tools Used");

        let mut table = TableLayout::new(vec![2, 1, 2, 3]);
        table.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));

        // Header
        table
            .row()
            .element(Paragraph::new("Tool").styled(style::Style::new().bold()))
            .element(Paragraph::new("Version").styled(style::Style::new().bold()))
            .element(Paragraph::new("Vendor").styled(style::Style::new().bold()))
            .element(Paragraph::new("Purpose").styled(style::Style::new().bold()))
            .push()
            .map_err(|e| ReportError::Pdf(e.to_string()))?;

        for tool in &report.tools {
            table
                .row()
                .element(Paragraph::new(&tool.name))
                .element(Paragraph::new(&tool.version))
                .element(Paragraph::new(tool.vendor.as_deref().unwrap_or("-")))
                .element(Paragraph::new(tool.purpose.as_deref().unwrap_or("-")))
                .push()
                .map_err(|e| ReportError::Pdf(e.to_string()))?;
        }

        doc.push(table);
        doc.push(Break::new(1.0));

        Ok(())
    }

    fn add_conclusions(&self, doc: &mut Document, report: &ForensicReport) -> ReportResult<()> {
        self.add_section_header(doc, "Conclusions");

        if let Some(ref conclusions) = report.conclusions {
            self.push_rich_text(doc, conclusions, 10);
        }

        doc.push(Break::new(1.0));
        Ok(())
    }

    fn add_notes_section(&self, doc: &mut Document, report: &ForensicReport) -> ReportResult<()> {
        self.add_section_header(doc, "Additional Notes");

        if let Some(ref notes) = report.notes {
            self.push_rich_text(doc, notes, 10);
        }

        doc.push(Break::new(1.0));
        Ok(())
    }

    fn add_appendices_section(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        self.add_section_header(doc, "Appendices");

        for (index, appendix) in report.appendices.iter().enumerate() {
            doc.push(
                Paragraph::new(format!(
                    "Appendix {}: {}",
                    appendix_label(index),
                    appendix.title
                ))
                .styled(style::Style::new().bold().with_font_size(11)),
            );
            self.push_rich_text(doc, &appendix.content, 9);
            doc.push(Break::new(0.75));
        }

        doc.push(Break::new(0.25));
        Ok(())
    }

    fn add_signatures_section(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        self.add_section_header(doc, "Approvals and Signatures");

        for signature in &report.signatures {
            let status = match (signature.certified, signature.signature.is_some()) {
                (Some(true), _) => "Digitally certified",
                (_, true) => "Signature captured",
                _ => "Pending signature",
            };

            doc.push(
                Paragraph::new(&signature.role)
                    .styled(style::Style::new().bold().with_font_size(11)),
            );
            doc.push(self.info_row("Name:", &signature.name));
            doc.push(self.info_row("Status:", status));

            if let Some(ref signed_date) = signature.signed_date {
                if !signed_date.trim().is_empty() {
                    doc.push(self.info_row("Signed:", signed_date));
                }
            }

            if let Some(ref notes) = signature.notes {
                if !notes.trim().is_empty() {
                    doc.push(
                        Paragraph::new("Notes:")
                            .styled(style::Style::new().bold().with_font_size(9)),
                    );
                    self.push_rich_text(doc, notes, 9);
                }
            }

            doc.push(Break::new(0.75));
        }

        Ok(())
    }

    fn add_section_header(&self, doc: &mut Document, title: &str) {
        doc.push(Paragraph::new(title).styled(style::Style::new().bold().with_font_size(14)));
        doc.push(Break::new(0.5));
    }

    fn info_row(&self, label: &str, value: &str) -> Paragraph {
        Paragraph::new(format!("{} {}", label, value))
    }

    fn push_rich_text(&self, doc: &mut Document, text: &str, font_size: u8) {
        for block in text_blocks(text) {
            match block {
                TextBlock::Paragraph(paragraph) => {
                    doc.push(
                        Paragraph::new(wrap_long_tokens(&paragraph, 68))
                            .styled(style::Style::new().with_font_size(font_size)),
                    );
                }
                TextBlock::BulletList(items) => {
                    for item in items {
                        doc.push(
                            Paragraph::new(format!("  • {}", wrap_long_tokens(&item, 46)))
                                .styled(style::Style::new().with_font_size(font_size)),
                        );
                    }
                }
            }
        }
    }
}

// Put path components on separate lines when necessary. Adding spaces
// inside a component can change a filename copied out of a finding.
fn evidence_path_lines(mut path: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    // Leave room for the bullet and wide glyphs at 9 pt.
    while let Some((limit, _)) = path.char_indices().nth(52) {
        let head = &path[..limit];
        let end = head
            .rfind(['/', '\\'])
            .filter(|i| *i > 0)
            .or_else(|| head.rfind(['_', '-']).filter(|i| *i > 0))
            .map_or(limit, |i| i + 1);
        lines.push(&path[..end]);
        path = &path[end..];
    }
    lines.push(path);
    lines
}

// genpdf wraps at spaces. Give uninterrupted identifiers and paths in
// narrow columns a break point, without modifying the underlying report.
fn wrap_long_tokens(text: &str, limit: usize) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = 0;
    for ch in text.chars() {
        if ch.is_whitespace() {
            run = 0;
        } else {
            if run == limit {
                out.push(' ');
                run = 0;
            }
            run += 1;
        }
        out.push(ch);
    }
    out
}

impl Default for PdfGenerator {
    fn default() -> Self {
        Self::new()
    }
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_report() -> ForensicReport {
        ForensicReport::builder()
            .case_number("2026-PDF")
            .examiner_name("PDF Examiner")
            .build()
            .unwrap()
    }

    #[test]
    fn test_pdf_generator_new() {
        let gen = PdfGenerator::new();
        assert!(gen.font_family.is_none());
    }

    #[test]
    fn test_pdf_generator_default() {
        let gen = PdfGenerator::default();
        assert!(gen.font_family.is_none());
    }

    #[test]
    fn test_pdf_generator_with_font_nonexistent() {
        let result = PdfGenerator::with_font("/nonexistent/font.ttf");
        // with_font now attempts to load the font and returns an error for invalid paths
        assert!(result.is_err());
    }

    #[test]
    fn test_bundled_fonts_load() {
        PdfGenerator::load_fonts().expect("bundled Liberation Sans family");
    }

    #[test]
    fn test_pdf_generate_minimal_report() {
        let gen = PdfGenerator::new();
        let report = sample_report();

        let dir = tempfile::tempdir().unwrap();
        let out_path = dir.path().join("test_report.pdf");

        let result = gen.generate(&report, &out_path);
        assert!(result.is_ok(), "PDF generate failed: {:?}", result.err());
        assert!(out_path.exists());

        // PDF files start with %PDF
        let data = std::fs::read(&out_path).unwrap();
        assert!(data.len() >= 5);
        assert_eq!(&data[0..5], b"%PDF-", "Expected PDF magic header");
    }

    #[test]
    fn long_evidence_paths_survive_pdf_layout() {
        let mut report = sample_report();
        let path = format!(
            "/cases/Large 56/1.Evidence/pc.E01::/Partition2_NTFS/{}/Report.wer",
            "LongDirectoryName/".repeat(12)
        );
        let mut finding = Finding::new("F001", "Report.wer", "Verified text");
        let lines = evidence_path_lines(&path);
        assert_eq!(lines.concat(), path);
        assert!(lines.last().unwrap().ends_with("Report.wer"));
        let component = "測".repeat(140);
        assert_eq!(evidence_path_lines(&component).concat(), component);
        finding.related_files.push(path.clone());
        report.findings.push(finding);
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("long-path.pdf");
        PdfGenerator::new().generate(&report, &output).unwrap();
        let rendered = pdf_extract::extract_text(&output).unwrap();
        assert!(rendered.contains("Report.wer"));
        assert!(rendered.contains("LongDirectoryName/LongDirectoryName/"));
        let compact = |s: &str| s.split_whitespace().collect::<String>();
        assert!(compact(&rendered).contains(&compact(&path)));
    }

    #[test]
    fn test_pdf_generate_invalid_path_returns_error() {
        let gen = PdfGenerator::new();
        let report = sample_report();

        let result = gen.generate(&report, "/nonexistent/dir/report.pdf");
        assert!(result.is_err());
    }
}
