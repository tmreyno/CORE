// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! PDF renderer for Chain of Custody Form
//!
//! Generates a PDF Chain of Custody form.
//!
//! Each item has its own custody sheet. Continuation sheets carry that
//! item's identity and never borrow another item's people or chronology.

use genpdf::{
    elements::{Break, LinearLayout, Paragraph, TableLayout},
    fonts, style, Alignment, Document, Element,
};
use std::path::Path;

use super::error::{ReportError, ReportResult};
use super::types::{CocItem, ForensicReport};

/// Generate the Chain of Custody PDF
pub fn generate_coc_form7(
    report: &ForensicReport,
    font_family: fonts::FontFamily<fonts::FontData>,
    output_path: impl AsRef<Path>,
) -> ReportResult<()> {
    let coc_items = report.coc_items.as_deref().unwrap_or(&[]);
    if coc_items.is_empty() {
        return Err(ReportError::Pdf(
            "No Chain of Custody items found in report data".to_string(),
        ));
    }

    let mut doc = Document::new(font_family);
    doc.set_title("Chain of Custody");
    doc.set_minimal_conformance();
    let mut pages = genpdf::SimplePageDecorator::new();
    pages.set_margins(15);
    pages.set_header(|page| {
        Paragraph::new(format!("Chain of custody | Page {page}"))
            .aligned(Alignment::Right)
            .styled(style::Style::new().with_font_size(8))
    });
    doc.set_page_decorator(pages);

    for (index, item) in coc_items.iter().enumerate() {
        if index > 0 {
            doc.push(genpdf::elements::PageBreak::new());
        }
        add_form_header(&mut doc, report)?;
        add_case_header(&mut doc, report, item)?;
        add_owner_section(&mut doc, item)?;
        add_source_section(&mut doc, item)?;
        add_collected_by_section(&mut doc, item)?;
        add_disposition_section(&mut doc, item)?;
        doc.push(
            Paragraph::new("ITEM / BOX NUMBER AND DESCRIPTION")
                .styled(style::Style::new().bold().with_font_size(10)),
        );
        super::pdf::PdfGenerator::push_fact(&mut doc, super::details::custody_item(item));
        // Leave blank signature lines for a paper handoff. Never infer storage
        // dates, authorization or signatures from an intake or transfer.
        if item.transfers.is_empty() {
            for _ in 0..6 {
                add_signature_line(&mut doc)?;
            }
        }
        for transfers in item.transfers.chunks(5) {
            doc.push(genpdf::elements::PageBreak::new());
            add_continuation_header(&mut doc, report, item, "Transfers")?;
            for transfer in transfers {
                super::pdf::PdfGenerator::push_fact(
                    &mut doc,
                    super::details::transfer(item, transfer),
                );
                add_signature_line(&mut doc)?;
            }
        }
    }

    // Render
    doc.render_to_file(output_path)
        .map_err(|e| ReportError::Pdf(e.to_string()))?;

    Ok(())
}

// =============================================================================
// Form sections
// =============================================================================

fn add_form_header(doc: &mut Document, report: &ForensicReport) -> ReportResult<()> {
    if let Some(agency) = &report.case_info.agency {
        doc.push(
            Paragraph::new(agency)
                .aligned(Alignment::Center)
                .styled(style::Style::new().bold().with_font_size(11)),
        );
    }
    doc.push(Break::new(0.3));
    doc.push(
        Paragraph::new("CHAIN OF CUSTODY")
            .aligned(Alignment::Center)
            .styled(style::Style::new().bold().with_font_size(14)),
    );
    doc.push(Break::new(0.5));
    Ok(())
}

fn add_case_header(
    doc: &mut Document,
    report: &ForensicReport,
    primary: &CocItem,
) -> ReportResult<()> {
    // Case Title | Office
    let mut row1 = TableLayout::new(vec![3, 1]);
    row1.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));

    let case_name = report.case_info.case_name.as_deref().unwrap_or("");
    row1.row()
        .element(label_value("Case Title:", case_name))
        .element(label_value(
            "Office:",
            report.case_info.agency.as_deref().unwrap_or(""),
        ))
        .push()
        .map_err(|e| ReportError::Pdf(e.to_string()))?;
    doc.push(row1);

    // Case Number | COC#
    let mut row2 = TableLayout::new(vec![3, 1]);
    row2.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));
    row2.row()
        .element(label_value("Case Number:", &report.case_info.case_number))
        .element(label_value("COC#:", &primary.coc_number))
        .push()
        .map_err(|e| ReportError::Pdf(e.to_string()))?;
    doc.push(row2);

    doc.push(Break::new(0.3));
    Ok(())
}

fn add_owner_section(doc: &mut Document, primary: &CocItem) -> ReportResult<()> {
    let mut table = TableLayout::new(vec![1, 1, 1]);
    table.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));

    table
        .row()
        .element(label_value("Submitted by:", &primary.submitted_by))
        .element(label_value(
            "Received at:",
            primary.received_location.as_deref().unwrap_or(""),
        ))
        .element(label_value("Phone:", ""))
        .push()
        .map_err(|e| ReportError::Pdf(e.to_string()))?;
    doc.push(table);

    doc.push(Break::new(0.3));
    Ok(())
}

fn add_source_section(doc: &mut Document, primary: &CocItem) -> ReportResult<()> {
    doc.push(
        Paragraph::new("Source (Check applicable):")
            .styled(style::Style::new().bold().with_font_size(9)),
    );

    let reason = primary.reason_submitted.as_deref().unwrap_or("");
    let source_options = [
        "Search Warrant",
        "Grand Jury Subpoena",
        "Consent Seizure",
        "Abandoned",
        "Digital/Electronic Capture",
        "Voluntary Submission",
        "Other",
    ];

    let mut layout = LinearLayout::vertical();
    // Render checkboxes in two rows of options
    let mut line1 = String::new();
    let mut line2 = String::new();
    for (i, opt) in source_options.iter().enumerate() {
        let checked = reason.trim().eq_ignore_ascii_case(opt);
        let mark = if checked { "[X]" } else { "[ ]" };
        let entry = format!("{} {}   ", mark, opt);
        if i < 4 {
            line1.push_str(&entry);
        } else {
            line2.push_str(&entry);
        }
    }

    layout.push(Paragraph::new(line1).styled(style::Style::new().with_font_size(9)));
    layout.push(Paragraph::new(line2).styled(style::Style::new().with_font_size(9)));
    doc.push(layout);

    // Other Contact
    doc.push(Break::new(0.2));
    let mut contact_table = TableLayout::new(vec![1, 1, 1]);
    contact_table.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));
    contact_table
        .row()
        .element(label_value("Other Contact Name:", ""))
        .element(label_value("Relationship:", ""))
        .element(label_value("Phone:", ""))
        .push()
        .map_err(|e| ReportError::Pdf(e.to_string()))?;
    doc.push(contact_table);

    doc.push(Break::new(0.3));
    Ok(())
}

fn add_collected_by_section(doc: &mut Document, primary: &CocItem) -> ReportResult<()> {
    let mut table = TableLayout::new(vec![2, 2, 1]);
    table.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));

    table
        .row()
        .element(label_value("Received by:", &primary.received_by))
        .element(label_value("Sign:", ""))
        .element(label_value("Date:", &primary.entered_custody_date))
        .push()
        .map_err(|e| ReportError::Pdf(e.to_string()))?;
    doc.push(table);

    // Storage location + date + remarks
    let mut storage = TableLayout::new(vec![2, 2]);
    storage.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));
    storage
        .row()
        .element(label_value(
            "Storage Location:",
            primary.storage_location.as_deref().unwrap_or(""),
        ))
        .element(label_value("Date Entered:", ""))
        .push()
        .map_err(|e| ReportError::Pdf(e.to_string()))?;
    doc.push(storage);

    // Remarks
    let mut remarks = TableLayout::new(vec![1]);
    remarks.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));
    remarks
        .row()
        .element(label_value(
            "Remarks:",
            primary.notes.as_deref().unwrap_or(""),
        ))
        .push()
        .map_err(|e| ReportError::Pdf(e.to_string()))?;
    doc.push(remarks);

    doc.push(Break::new(0.3));
    Ok(())
}

fn add_signature_line(doc: &mut Document) -> ReportResult<()> {
    let mut row = TableLayout::new(vec![2, 2, 1]);
    row.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));
    row.row()
        .element(label_value("Released (sign):", ""))
        .element(label_value("Received (sign):", ""))
        .element(label_value("Date:", ""))
        .push()
        .map_err(|e| ReportError::Pdf(e.to_string()))?;
    doc.push(row);
    doc.push(Break::new(0.5));
    Ok(())
}

fn add_disposition_section(doc: &mut Document, primary: &CocItem) -> ReportResult<()> {
    doc.push(
        Paragraph::new("FINAL DISPOSITION").styled(style::Style::new().bold().with_font_size(10)),
    );

    let mut table = TableLayout::new(vec![1, 1, 1, 1]);
    table.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));

    let disp = primary.disposition.as_deref().unwrap_or("");
    let disp_date = primary.disposition_date.as_deref().unwrap_or("");
    let disp_notes = primary.disposition_notes.as_deref().unwrap_or("");

    table
        .row()
        .element(label_value("Final Disposition By (Print/Sign):", ""))
        .element(label_value("Returned to (Sign/Date):", ""))
        .element(label_value(
            "Destruction Date:",
            if disp == "destroyed" { disp_date } else { "" },
        ))
        .element(label_value(
            "Other Disposition:",
            if disp == "released" || disp == "returned" {
                disp_notes
            } else {
                ""
            },
        ))
        .push()
        .map_err(|e| ReportError::Pdf(e.to_string()))?;
    doc.push(table);

    doc.push(Break::new(0.3));
    Ok(())
}

fn add_continuation_header(
    doc: &mut Document,
    report: &ForensicReport,
    primary: &CocItem,
    section: &str,
) -> ReportResult<()> {
    if let Some(agency) = &report.case_info.agency {
        doc.push(
            Paragraph::new(agency)
                .aligned(Alignment::Center)
                .styled(style::Style::new().bold().with_font_size(10)),
        );
    }
    doc.push(
        Paragraph::new(format!("CHAIN OF CUSTODY — Continuation ({})", section))
            .aligned(Alignment::Center)
            .styled(style::Style::new().bold().with_font_size(12)),
    );
    doc.push(Break::new(0.3));

    // Condensed case header
    let mut header = TableLayout::new(vec![2, 1, 1]);
    header.set_cell_decorator(genpdf::elements::FrameCellDecorator::new(true, true, false));
    header
        .row()
        .element(label_value(
            "Case Title:",
            report.case_info.case_name.as_deref().unwrap_or(""),
        ))
        .element(label_value("Case Number:", &report.case_info.case_number))
        .element(label_value("COC#:", &primary.coc_number))
        .push()
        .map_err(|e| ReportError::Pdf(e.to_string()))?;
    doc.push(header);

    doc.push(Break::new(0.3));
    Ok(())
}

/// Keep values clear of the borders and leave room for handwritten signatures.
fn label_value(label: &str, value: &str) -> impl Element {
    let bottom = if label.to_ascii_lowercase().contains("sign") {
        4.0
    } else {
        1.1
    };
    Paragraph::new(format!(
        "{} {}",
        label,
        super::pdf::wrap_long_tokens(value, 18)
    ))
    .styled(style::Style::new().with_font_size(9))
    .padded(genpdf::Margins::trbl(1.2, 1.5, bottom, 1.5))
}
