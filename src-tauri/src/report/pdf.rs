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

/// Keep a section or finding title with its opening lines. The remainder
/// can flow freely across page boundaries.
struct FindingStart(u8);

impl Element for FindingStart {
    fn render(
        &mut self,
        context: &genpdf::Context,
        area: genpdf::render::Area<'_>,
        style: style::Style,
    ) -> Result<genpdf::RenderResult, genpdf::error::Error> {
        if area.size().height < genpdf::Mm::from(self.0 as u32) {
            genpdf::elements::PageBreak::new().render(context, area, style)
        } else {
            Ok(genpdf::RenderResult::default())
        }
    }
}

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

        if super::details::has_custody(report) {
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

        if let Some(text) = super::details::case_description(report) {
            doc.push(FindingStart(12));
            doc.push(
                Paragraph::new("Case Description")
                    .styled(style::Style::new().bold().with_font_size(10)),
            );
            for line in text.lines() {
                doc.push(wrappable(line, 46).styled(style::Style::new().with_font_size(10)));
            }
        }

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

    pub(super) fn push_fact(doc: &mut Document, fact: super::details::Fact) {
        doc.push(FindingStart(14));
        doc.push(wrappable(&fact.title, 52).styled(style::Style::new().bold().with_font_size(9)));
        for line in fact.lines {
            for part in line.lines() {
                doc.push(wrappable(part, 52).styled(style::Style::new().with_font_size(9)));
            }
        }
        doc.push(Break::new(0.4));
    }

    fn add_evidence_section(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        doc.push(FindingStart(25));
        self.add_section_header(doc, "Evidence Examined");
        for fact in super::details::evidence(report) {
            Self::push_fact(doc, fact);
        }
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
                    .element(wrappable(&item.description, 12))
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
        doc.push(FindingStart(25));
        self.add_section_header(doc, "Chain of Custody");
        for fact in super::details::custody(report) {
            Self::push_fact(doc, fact);
        }
        Ok(())
    }

    fn add_findings_section(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        // A short record with one path and a source ID needs more than
        // the title and description. Keep that provenance with the finding
        // when possible, while allowing a long narrative to flow normally.
        let reserve = |finding: &Finding| {
            24 + if finding.related_files.is_empty() {
                0
            } else {
                14
            } + if finding.supporting_evidence.is_empty() {
                0
            } else {
                10
            }
        };
        doc.push(FindingStart(
            14 + report.findings.first().map_or(24, reserve),
        ));
        self.add_section_header(doc, "Findings");

        for finding in &report.findings {
            doc.push(FindingStart(reserve(finding)));
            // Finding header
            let header = format!("{}: {}", finding.finding_id, finding.title);
            doc.push(wrappable(&header, 44).styled(style::Style::new().bold().with_font_size(11)));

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
            for time in &finding.timestamps {
                doc.push(
                    Paragraph::new(super::details::utc(time))
                        .styled(style::Style::new().with_font_size(9)),
                );
            }
            if !finding.related_files.is_empty() {
                doc.push(FindingStart(11));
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
                doc.push(FindingStart(11));
                doc.push(Break::new(0.25));
                doc.push(
                    Paragraph::new("Supporting Evidence:")
                        .styled(style::Style::new().bold().with_font_size(9)),
                );
                for evidence in &finding.supporting_evidence {
                    doc.push(
                        wrappable(&format!("  • {evidence}"), 52)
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
        doc.push(FindingStart(25));
        self.add_section_header(doc, "Timeline of Events");
        for fact in super::details::timeline(report) {
            Self::push_fact(doc, fact);
        }
        Ok(())
    }

    fn add_hash_section(&self, doc: &mut Document, report: &ForensicReport) -> ReportResult<()> {
        doc.push(HashTableSpace {
            rows: report.hash_records.len(),
            checked: false,
        });
        self.add_section_header(doc, "Hash Verification");
        for fact in super::details::hashes(report) {
            Self::push_fact(doc, fact);
        }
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
            // Spacing belongs between entries. A second trailing break
            // after a full page can otherwise create a footer-only page.
            if index > 0 {
                doc.push(Break::new(0.75));
            }
            doc.push(
                Paragraph::new(format!(
                    "Appendix {}: {}",
                    appendix_label(index),
                    appendix.title
                ))
                .styled(style::Style::new().bold().with_font_size(11)),
            );
            self.push_rich_text(doc, &appendix.content, 9);
        }

        if !report.signatures.is_empty() {
            doc.push(Break::new(1.0));
        }
        Ok(())
    }

    fn add_signatures_section(
        &self,
        doc: &mut Document,
        report: &ForensicReport,
    ) -> ReportResult<()> {
        self.add_section_header(doc, "Approvals and Signatures");

        for signature in &report.signatures {
            let status = super::details::signature_status(signature);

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
        // Reserve the 14 pt title, half-line gap and two lines of body text.
        // Tables and findings may already have requested more room.
        doc.push(FindingStart(20));
        doc.push(Paragraph::new(title).styled(style::Style::new().bold().with_font_size(14)));
        doc.push(Break::new(0.5));
    }

    fn info_row(&self, label: &str, value: &str) -> Paragraph {
        wrappable(&format!("{label} {value}"), 40)
    }

    fn push_rich_text(&self, doc: &mut Document, text: &str, font_size: u8) {
        for block in text_blocks(text) {
            match block {
                TextBlock::Paragraph(paragraph) => {
                    doc.push(
                        wrappable(&paragraph, 46)
                            .styled(style::Style::new().with_font_size(font_size)),
                    );
                }
                TextBlock::BulletList(items) => {
                    for item in items {
                        doc.push(
                            wrappable(&format!("  • {item}"), 46)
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

// genpdf treats consecutive styled strings as separate wrapping opportunities.
// Push contiguous fragments, never literal separators. An identifier that fits
// on the current line must be printed byte-for-byte, even in a narrow column.
pub(super) fn wrappable(text: &str, limit: usize) -> Paragraph {
    let mut paragraph = Paragraph::default();
    let mut start = 0;
    let mut run = 0;
    for (index, ch) in text.char_indices() {
        if ch == ' ' {
            run = 0;
        } else {
            if run == limit {
                paragraph.push(&text[start..index]);
                start = index;
                run = 0;
            }
            run += 1;
        }
    }
    if start < text.len() {
        paragraph.push(&text[start..]);
    }
    paragraph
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
    fn section_headers_stay_with_the_first_body_line() {
        let generator = PdfGenerator::new();
        let mut doc = Document::new(PdfGenerator::load_fonts().unwrap());
        for n in 0..60 {
            doc.push(Break::new((n % 7) as f64));
            generator.add_section_header(&mut doc, &format!("Section{n:03}"));
            doc.push(Paragraph::new(format!("Opening{n:03}")));
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sections.pdf");
        doc.render_to_file(&path).unwrap();
        let pages = pdf_extract::extract_text_by_pages(&path).unwrap();
        assert!(pages.len() > 1);
        for n in 0..60 {
            let page = pages
                .iter()
                .find(|s| s.contains(&format!("Section{n:03}")))
                .unwrap();
            assert!(page.contains(&format!("Opening{n:03}")));
        }
    }

    #[test]
    fn finding_titles_stay_with_the_start_of_the_description() {
        let mut report = sample_report();
        for n in 0..36 {
            report.findings.push(Finding::new(
                format!("F{n:03}"),
                format!("Heading{n:03}"),
                format!("Lead{n:03} followed by text from a saved finding."),
            ));
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("findings.pdf");
        PdfGenerator::new().generate(&report, &path).unwrap();
        let pages = pdf_extract::extract_text_by_pages(&path).unwrap();
        assert!(pages.len() > 1);
        for n in 0..36 {
            let page = pages
                .iter()
                .find(|s| s.contains(&format!("Heading{n:03}")))
                .unwrap();
            assert!(page.contains(&format!("Lead{n:03}")));
        }
    }

    #[test]
    fn bookmark_ids_and_long_tokens_do_not_gain_spaces() {
        let mut report = sample_report();
        let id = "finding-bm-12345678-9012-4321-8456-123456789abc";
        let digest = "ab".repeat(32);
        report
            .findings
            .push(Finding::new(id, "Sample.jpg", &digest));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identifiers.pdf");
        PdfGenerator::new().generate(&report, &path).unwrap();
        let text = pdf_extract::extract_text(&path).unwrap();
        assert!(text.contains(id), "{text}");
        assert!(text.contains(&digest), "{text}");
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
