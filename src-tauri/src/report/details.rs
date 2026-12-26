//! Source details shared by the human-readable report formats.
//! Present recorded claims separately from any checks on the exported package.
use super::types::*;
use chrono::{DateTime, SecondsFormat, Utc};

pub(super) struct Fact {
    pub title: String,
    pub lines: Vec<String>,
}
impl Fact {
    fn new(title: String) -> Self {
        Self {
            title,
            lines: Vec::new(),
        }
    }
    fn add(&mut self, label: &str, value: &str) {
        if !value.trim().is_empty() {
            self.lines.push(format!("{label}: {value}"));
        }
    }
    fn opt(&mut self, label: &str, value: &Option<String>) {
        if let Some(s) = value {
            self.add(label, s);
        }
    }
    fn hash(&mut self, role: &str, h: &HashRecord) {
        self.add(
            role,
            &format!("{} | {} | {}", h.item, h.algorithm.as_str(), h.value),
        );
        self.add("Recorded comparison", status(h.verified));
        if let Some(t) = h.computed_at {
            self.add("Computed", &utc(&t));
        }
        self.opt("Source ID", &h.source_id);
        if let Some(v) = &h.source_ref {
            self.add("Source reference", &v.to_string());
        }
    }
    fn extra(&mut self, extra: &std::collections::BTreeMap<String, serde_json::Value>) {
        for (key, value) in extra {
            if !value.is_null() {
                let label = key.replace('_', " ");
                if let Some(text) = value.as_str() {
                    self.add(&label, text);
                } else {
                    self.add(&label, &value.to_string());
                }
            }
        }
    }
}
fn status(verified: Option<bool>) -> &'static str {
    match verified {
        Some(true) => "Match",
        Some(false) => "Mismatch",
        None => "Not recorded",
    }
}
pub(super) fn utc(t: &DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

/// The case narrative is independent of an image's description and the
/// examiner's executive summary. Preserve qualifications supplied here.
pub(super) fn case_description(r: &ForensicReport) -> Option<&str> {
    r.case_info
        .description
        .as_deref()
        .filter(|text| !text.trim().is_empty())
}

pub(super) fn evidence(r: &ForensicReport) -> Vec<Fact> {
    r.evidence_items
        .iter()
        .map(|item| {
            let mut f = Fact::new(format!("{} | {}", item.evidence_id, item.description));
            f.add("Type", item.evidence_type.as_str());
            f.opt("Make", &item.make);
            f.opt("Model", &item.model);
            f.opt("Serial number", &item.serial_number);
            f.opt("Capacity", &item.capacity);
            f.opt("Condition", &item.condition);
            f.opt("Acquisition time as recorded", &item.acquisition_date);
            if let Some(t) = item.received_date {
                f.add("Received", &utc(&t));
            }
            f.opt("Submitted by", &item.submitted_by);
            f.opt("Acquisition method", &item.acquisition_method);
            f.opt("Acquisition tool", &item.acquisition_tool);
            if let Some(i) = &item.image_info {
                f.add("Image", &format!("{} | {} bytes", i.format, i.total_size));
                if let Some(n) = i.segments {
                    f.add("Segments", &n.to_string());
                }
                for name in &i.file_names {
                    f.add("Image file", name);
                }
                f.opt("Compression", &i.compression);
                f.opt("Imaging tool", &i.acquisition_tool);
                if let Some(t) = i.acquisition_date {
                    f.add("Acquired", &utc(&t));
                }
            }
            for h in &item.acquisition_hashes {
                f.hash("Acquisition or stored hash", h);
            }
            for h in &item.verification_hashes {
                f.hash("Computed hash", h);
            }
            f.opt("Notes", &item.notes);
            f
        })
        .collect()
}
pub(super) fn hashes(r: &ForensicReport) -> Vec<Fact> {
    r.hash_records
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let mut f = Fact::new(format!("Hash record {}", i + 1));
            f.hash("Digest", h);
            f
        })
        .collect()
}
pub(super) fn timeline(r: &ForensicReport) -> Vec<Fact> {
    r.timeline
        .iter()
        .map(|e| {
            let mut f = Fact::new(format!(
                "{} | {} | {}",
                utc(&e.timestamp),
                e.timestamp_type,
                e.evidence_id.as_deref().unwrap_or("No evidence ID")
            ));
            f.add("Event", &e.description);
            f.add("Source", &e.source);
            f.opt("Artifact", &e.artifact);
            f.opt("Significance", &e.significance);
            f
        })
        .collect()
}
pub(super) fn has_custody(r: &ForensicReport) -> bool {
    !r.chain_of_custody.is_empty() || r.coc_items.as_ref().is_some_and(|items| !items.is_empty())
}
pub(super) fn custody(r: &ForensicReport) -> Vec<Fact> {
    let mut out = Vec::new();
    for c in &r.chain_of_custody {
        let mut f = Fact::new(format!("{} | {}", c.evidence_id, utc(&c.timestamp)));
        f.add("Released by", &c.released_by);
        f.add("Received by", &c.received_by);
        f.opt("Purpose", &c.purpose);
        f.opt("Location", &c.location);
        f.opt("Notes", &c.notes);
        out.push(f);
    }
    for item in r.coc_items.iter().flatten() {
        out.push(custody_item(item));
        for t in &item.transfers {
            out.push(transfer(item, t));
        }
    }
    out
}
pub(super) fn custody_item(item: &CocItem) -> Fact {
    let mut f = Fact::new(format!(
        "{} | {} | {}",
        item.evidence_id, item.coc_number, item.id
    ));
    f.add("Case", &item.case_number);
    f.add("Description", &item.description);
    f.add("Type", &item.item_type);
    f.opt("Make", &item.make);
    f.opt("Model", &item.model);
    f.opt("Serial number", &item.serial_number);
    f.opt("Capacity", &item.capacity);
    f.add("Condition", &item.condition);
    f.add("Acquisition as recorded", &item.acquisition_date);
    f.add("Entered custody as recorded", &item.entered_custody_date);
    f.add("Submitted by", &item.submitted_by);
    f.add("Received by", &item.received_by);
    f.opt("Received at", &item.received_location);
    f.opt("Storage", &item.storage_location);
    f.opt("Reason", &item.reason_submitted);
    for h in &item.intake_hashes {
        f.add(
            "Intake hash",
            &format!("{} | {} | {}", h.algorithm, h.value, status(h.verified)),
        );
        f.opt("Item reference", &h.item_reference);
        f.opt("Time as recorded", &h.timestamp);
        f.extra(&h.extra);
    }
    f.opt("Notes", &item.notes);
    f.opt("Disposition", &item.disposition);
    f.opt("Disposition date", &item.disposition_date);
    f.opt("Disposition notes", &item.disposition_notes);
    f.extra(&item.extra);
    f
}
pub(super) fn transfer(item: &CocItem, t: &CocTransfer) -> Fact {
    let mut f = Fact::new(format!(
        "{} | {} | {} | {}",
        item.evidence_id, item.coc_number, t.id, t.timestamp
    ));
    f.add("Released by", &t.released_by);
    f.add("Received by", &t.received_by);
    f.add("Purpose", &t.purpose);
    f.opt("Location", &t.location);
    f.opt("Method", &t.method);
    f.opt("Notes", &t.notes);
    f.extra(&t.extra);
    f
}

pub(super) fn signature_status(s: &SignatureRecord) -> &'static str {
    if !s.signature.as_deref().is_some_and(|v| !v.trim().is_empty()) {
        "Pending signature"
    } else if s.certified == Some(true) {
        "Certification recorded, unverified"
    } else {
        "Signature captured, unverified"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::{MarkdownGenerator, OutputFormat, ReportGenerator};
    use std::io::Read;

    #[test]
    fn pending_case_description_and_stored_references_survive_preview_and_exports() {
        let stored = "ab".repeat(16);
        let mut report: ForensicReport = serde_json::from_value(serde_json::json!({
            "case_info": {"case_number": "CASE-312", "description": "CASEQUAL312 <pending>\nNo handoff recorded."},
            "evidence_items": [{
                "evidence_id": "EV001", "description": "test.E01",
                "acquisition_hashes": [{
                    "algorithm": "MD5", "item": "test.E01", "value": stored,
                    "source_id": "EV001", "source_ref": {"evidence_id": "EV001", "origin": "EWF stored reference"}
                }]
            }]
        })).unwrap();
        let writer = ReportGenerator::new().unwrap();
        let preview = writer.render_preview_html(&report);
        assert!(preview.contains("&lt;pending&gt;"));
        assert!(!has_custody(&report));
        let dir = tempfile::tempdir().unwrap();
        let output = |format, name: &str| {
            let path = dir.path().join(name);
            writer.generate(&report, format, &path).unwrap();
            path
        };
        let html = std::fs::read_to_string(output(OutputFormat::Html, "case.html")).unwrap();
        let md = std::fs::read_to_string(output(OutputFormat::Markdown, "case.md")).unwrap();
        let text = MarkdownGenerator::new()
            .gfm_tables(false)
            .render_markdown(&report);
        let pdf = pdf_extract::extract_text(output(OutputFormat::Pdf, "case.pdf")).unwrap();
        let docx = std::fs::File::open(output(OutputFormat::Docx, "case.docx")).unwrap();
        let mut xml = String::new();
        zip::ZipArchive::new(docx)
            .unwrap()
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        for rendered in [preview, html, md, text, pdf, xml] {
            assert_eq!(rendered.matches("CASEQUAL312").count(), 1);
            assert!(rendered.contains("handoff"));
            assert!(rendered.contains(&stored));
            assert!(!rendered.contains("Computed hash"));
            assert!(!rendered.contains("Recorded comparison: Match"));
        }
        report.case_info.description = Some("  \n".into());
        assert!(!writer
            .render_preview_html(&report)
            .contains("Case Description"));
    }
}
