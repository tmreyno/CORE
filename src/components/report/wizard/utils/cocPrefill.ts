// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * COC prefill utility — maps evidence container metadata and evidence
 * collection form data to COCItem fields.
 *
 * Data sources (priority order):
 * 1. Evidence collection forms (CollectedItem, EvidenceCollectionData)
 * 2. Container metadata (ContainerInfo — E01/AD1/UFED headers)
 * 3. Discovered file metadata (filename, size, type)
 */

import type { ContainerInfo } from "../../../../types";
import type { COCItem, EvidenceCollectionData, CollectedItem } from "../../types";
import type { EvidenceGroup } from "../types";

// =============================================================================
// Container Type → Evidence Type Mapping (for COCItem.item_type)
// =============================================================================

const DEVICE_TYPE_TO_EVIDENCE_TYPE: Record<string, COCItem["item_type"]> = {
  desktop_computer: "Computer",
  laptop: "Laptop",
  mobile_phone: "MobilePhone",
  tablet: "Tablet",
  server: "Computer",
  nas: "Other",
  external_hdd: "ExternalDrive",
  external_ssd: "ExternalDrive",
  usb_flash: "UsbDrive",
  sd_card: "MemoryCard",
  optical_disc: "OpticalDisc",
  flash_media: "MemoryCard",
  network_device: "Other",
  printer: "Other",
  camera: "Other",
  drone: "Other",
  wearable: "Other",
  gaming_console: "Other",
  iot_device: "Other",
  vehicle_infotainment: "Other",
  virtual_machine: "Other",
  cloud: "CloudStorage",
};

const CONTAINER_TO_EVIDENCE_TYPE: Record<string, COCItem["item_type"]> = {
  ad1: "ForensicImage",
  e01: "ForensicImage",
  l01: "ForensicImage",
  ex01: "ForensicImage",
  raw: "ForensicImage",
  ufed: "MobilePhone",
  ufd: "MobilePhone",
  ufdr: "MobilePhone",
  mem: "Other",
};

// =============================================================================
// Core: Build COCItem from Evidence Group + Container Info
// =============================================================================

/**
 * Build a pre-filled COCItem from an evidence group and its container info.
 *
 * Pulls data from:
 * - ContainerInfo (E01/AD1/UFED headers: serial, model, dates, examiner, hashes)
 * - DiscoveredFile (filename, size, container type)
 * - Examiner/case info from wizard context
 */
export function prefillCocFromContainer(
  group: EvidenceGroup,
  info: ContainerInfo | undefined,
  caseNumber: string,
  _examiner: string,
  caseTitle?: string,
): Partial<COCItem> {
  const file = group.primaryFile;
  const fields: Partial<COCItem> = {
    case_number: caseNumber,
    case_title: caseTitle,
    evidence_id: "",
    description: file.filename,
    source: file.path,
    item_type: /\.(?:[el]x?0*1|ad1)$/i.test(file.filename) ? "ForensicImage"
      : CONTAINER_TO_EVIDENCE_TYPE[file.container_type.toLowerCase()] || "Other",
    condition: "",
    submitted_by: "",
    received_by: "",
    acquisition_date: "",
    entered_custody_date: "",
    intake_hashes: [],
    transfers: [],
  };

  if (!info) return fields;

  // --- E01 / L01 (EWF) ---
  const ewf = info.e01 || info.l01;
  if (ewf) {
    if (ewf.serial_number) fields.serial_number = ewf.serial_number;
    if (ewf.model) fields.model = ewf.model;
    if (ewf.evidence_number) fields.evidence_id = ewf.evidence_number;
    if (ewf.case_number && !fields.case_number) fields.case_number = ewf.case_number;
    if (ewf.acquiry_date) {
      fields.acquisition_date = ewf.acquiry_date;
    }
    if (ewf.description) fields.description = ewf.description;
    if (ewf.notes) fields.notes = ewf.notes;

    // E01 capacity from total_size
    if (ewf.total_size > 0) {
      fields.capacity = formatSize(ewf.total_size);
    }
  }

  // --- AD1 ---
  if (info.ad1) {
    if (info.ad1.logical?.data_source_name) {
      fields.description = info.ad1.logical.data_source_name;
    }
    const cl = info.ad1.companion_log;
    if (cl) {
      if (cl.evidence_number && !fields.evidence_id) fields.evidence_id = cl.evidence_number;
      if (cl.case_number && !fields.case_number) fields.case_number = cl.case_number;
      if (cl.acquisition_date) {
        fields.acquisition_date = cl.acquisition_date;
      }
      if (cl.source_device) fields.make = cl.source_device;
      if (cl.notes) fields.notes = cl.notes;
    }
  }

  // --- UFED (Cellebrite) ---
  if (info.ufed) {
    const di = info.ufed.device_info;
    if (di) {
      if (di.vendor) fields.make = di.vendor;
      if (di.model) fields.model = di.model;
      if (di.full_name && !di.model) fields.model = di.full_name;
      if (di.serial_number) fields.serial_number = di.serial_number;
    }
    fields.item_type = "MobilePhone";

    if (info.ufed.case_info?.case_identifier && !fields.case_number) {
      fields.case_number = info.ufed.case_info.case_identifier;
    }
    if (info.ufed.extraction_info?.start_time) {
      fields.acquisition_date = info.ufed.extraction_info.start_time;
    }
    if (info.ufed.evidence_number) fields.evidence_id = info.ufed.evidence_number;
  }

  // --- Companion log (E01 companion .txt) ---
  if (info.companion_log && !info.ad1) {
    const cl = info.companion_log;
    if (cl.case_number && !fields.case_number) fields.case_number = cl.case_number;
    if (cl.evidence_number && !fields.evidence_id) fields.evidence_id = cl.evidence_number;
    if (cl.acquisition_started && !fields.acquisition_date) {
      fields.acquisition_date = cl.acquisition_started;
    }
  }

  // Header and companion digests describe acquisition, not an intake check.
  // Keep attribution explicit even when the two records disagree.
  const metadata = [fields.notes];
  const sourceCase = ewf?.case_number ?? info.ad1?.companion_log?.case_number ?? info.companion_log?.case_number;
  if (sourceCase && sourceCase !== fields.case_number) metadata.push(`Source case number: ${sourceCase}`);
  const addExaminer = (origin: string, name?: string | null) => {
    if (name) metadata.push(`${origin} examiner: ${name}`);
  };
  addExaminer("Container", ewf?.examiner_name ?? info.ufed?.case_info?.examiner_name);
  addExaminer("Companion log", info.ad1?.companion_log?.examiner ?? info.companion_log?.examiner);
  for (const hash of ewf?.stored_hashes ?? []) {
    if (hash.hash) metadata.push(`Container ${hash.algorithm} (as recorded): ${hash.hash}`);
  }
  for (const hash of info.companion_log?.stored_hashes ?? []) {
    if (hash.hash) metadata.push(`Companion log ${hash.algorithm} (as recorded): ${hash.hash}`);
  }
  const ad1 = info.ad1?.companion_log;
  for (const [name, value] of [["MD5", ad1?.md5_hash], ["SHA1", ad1?.sha1_hash], ["SHA256", ad1?.sha256_hash]]) {
    if (value) metadata.push(`AD1 companion log ${name} (as recorded): ${value}`);
  }
  fields.notes = metadata.filter(Boolean).join("\n") || undefined;
  return fields;
}

// =============================================================================
// Overlay: Enrich COCItem with Evidence Collection Data
// =============================================================================

/**
 * Overlay evidence collection form data onto a partially-populated COCItem.
 * Evidence collection data has higher priority for device details since it
 * represents the examiner's collected information.
 *
 * Matches by evidence_file_id (CollectedItem.evidence_file_id → evidence path).
 */
export function overlayCocFromCollection(
  item: Partial<COCItem>,
  collection: EvidenceCollectionData,
  collectedItem?: CollectedItem,
): Partial<COCItem> {
  // Header-level fields from collection
  const collector = collectedItem?.item_collecting_officer || collection.collecting_officer;
  if (collector) item.notes = [item.notes, `Collecting officer: ${collector}`].filter(Boolean).join("\n");
  if (collection.collection_date) {
    if (!item.collected_date) item.collected_date = collection.collection_date;
  }
  if (collection.authorization) {
    // Map authorization type to collection method
    const auth = collection.authorization.toLowerCase();
    if (auth.includes("warrant")) item.collection_method = "search_warrant";
    else if (auth.includes("subpoena") || auth.includes("grand jury")) item.collection_method = "grand_jury_subpoena";
    else if (auth.includes("consent")) item.collection_method = "consent_seizure";
    else if (auth.includes("voluntary")) item.collection_method = "voluntary_submission";
    else if (auth.includes("digital") || auth.includes("electronic")) item.collection_method = "digital_electronic_capture";
    else if (auth.includes("abandon")) item.collection_method = "abandoned";
  }

  // Item-level fields from matched CollectedItem
  if (collectedItem) {
    // Device details (collection form overrides container defaults)
    if (collectedItem.make) item.make = collectedItem.make;
    if (collectedItem.model) item.model = collectedItem.model;
    if (collectedItem.serial_number) item.serial_number = collectedItem.serial_number;
    if (collectedItem.brand) item.make = collectedItem.brand; // brand is make alias
    if (collectedItem.description) item.description = collectedItem.description;
    if (collectedItem.condition) item.condition = collectedItem.condition;
    if (collectedItem.item_number) item.evidence_id = collectedItem.item_number;

    // Device type → evidence type mapping
    if (collectedItem.device_type) {
      const evidenceType = DEVICE_TYPE_TO_EVIDENCE_TYPE[collectedItem.device_type];
      if (evidenceType) item.item_type = evidenceType;
    }

    // Collection details
    if (collectedItem.item_collection_datetime) {
      item.collected_date = collectedItem.item_collection_datetime;
    }

    // Location
    const locationParts: string[] = [];
    if (collectedItem.building) locationParts.push(collectedItem.building);
    if (collectedItem.room) locationParts.push(collectedItem.room);
    if (collectedItem.location_other) locationParts.push(collectedItem.location_other);
    if (locationParts.length > 0) item.source = locationParts.join(", ");

    // Storage
    if (collectedItem.storage_notes) {
      item.storage_location = collectedItem.storage_notes;
    }
    if (collectedItem.notes) {
      item.notes = item.notes
        ? `${item.notes}\n${collectedItem.notes}`
        : collectedItem.notes;
    }
  }

  return item;
}

// =============================================================================
// Helpers
// =============================================================================

function formatSize(bytes: number): string {
  if (bytes === 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
  const i = Math.floor(Math.log(bytes) / Math.log(1024));
  return `${(bytes / Math.pow(1024, i)).toFixed(1)} ${units[i]}`;
}
