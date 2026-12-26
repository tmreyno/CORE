// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * COCFormSection - Chain of Custody Form 7 data entry.
 * Generates one COCItem per evidence item with transfer tracking.
 *
 * Immutability model (schema v5):
 *  - Items start as "draft" — freely editable.
 *  - Locking makes an item immutable (requires initials).
 *  - Locked items show read-only fields with a 🔒 indicator.
 *  - Amendments on locked items require initials + reason (inline modal).
 *  - Voided (soft-deleted) items show strikethrough + reduced opacity.
 *  - All actions are logged to the COC audit trail.
 */

import { invoke } from "@tauri-apps/api/core";
import type { DbCocAmendment } from "../../../../../types/projectDb";
import { validateCustodyItem } from "../../utils/reportValidation";
import { persistCocItemsToDb } from "../../cocPersistence";
import { For, Show, createSignal } from "solid-js";
import {
  HiOutlinePlus,
  HiOutlineDocumentDuplicate,
} from "../../../../icons";
import {
  CORE_BASELINE_EVIDENCE_POLICY_PACK,
  buildStructuredOptionFieldState,
  composeStructuredOptionLegacyValue,
} from "@core-suite/types/evidence-policy";
import { useWizard } from "../../WizardContext";
import type { COCItem, COCTransfer } from "../../../types";
import { generateCocNumber } from "../../utils/reportNumbering";
import { prefillCocFromContainer } from "../../utils/cocPrefill";
import { AmendmentModal, LockConfirmationModal, VoidConfirmationModal } from "./COCModals";
import type { AmendFieldInfo } from "./COCModals";
import { COCItemRow } from "./COCItemRow";

const STORAGE_OPTIONS = CORE_BASELINE_EVIDENCE_POLICY_PACK.storageClasses;

export function COCFormSection() {
  const ctx = useWizard();
  const [expandedItems, setExpandedItems] = createSignal<Set<string>>(new Set());

  // --- Amendment prompt state ---
  const [amendingField, setAmendingField] = createSignal<AmendFieldInfo | null>(null);
  const [amendInitials, setAmendInitials] = createSignal("");
  const [amendNewValue, setAmendNewValue] = createSignal("");
  const [amendReason, setAmendReason] = createSignal("");

  // --- Void prompt state ---
  const [voidingItemId, setVoidingItemId] = createSignal<string | null>(null);
  const [voidInitials, setVoidInitials] = createSignal("");
  const [voidReason, setVoidReason] = createSignal("");

  // --- Lock prompt state ---
  const [lockingItemId, setLockingItemId] = createSignal<string | null>(null);
  const [lockInitials, setLockInitials] = createSignal("");

  const [saving, setSaving] = createSignal(false);
  const [saveError, setSaveError] = createSignal("");
  const pendingTransfers = new Set<string>();
  const writeCustody = async (write: () => Promise<void>) => {
    if (saving()) return;
    setSaving(true);
    setSaveError("");
    try {
      await write();
    } catch (error) {
      setSaveError(`Custody operation failed. ${String(error)}`);
    } finally {
      setSaving(false);
    }
  };

  const toggleExpanded = (id: string) => {
    setExpandedItems((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const addCocItem = () => {
    const caseNum = ctx.caseInfo().case_number || undefined;
    const caseTitle = ctx.caseInfo().case_name || ctx.props.projectName || "";
    const newItem: COCItem = {
      id: crypto.randomUUID(),
      coc_number: generateCocNumber(caseNum),
      evidence_id: "",
      case_number: ctx.caseInfo().case_number || "",
      case_title: caseTitle,
      description: "",
      item_type: "Other",
      condition: "",
      acquisition_date: "",
      entered_custody_date: "",
      submitted_by: "",
      collected_date: "",
      received_by: "",
      storage_location: "",
      storage_class: undefined,
      storage_location_detail: undefined,
      transfers: [],
      intake_hashes: [],
      notes: "",
      status: "draft",
    };
    ctx.setCocItems([...ctx.cocItems(), newItem]);
    setExpandedItems((prev) => new Set(prev).add(newItem.id));
  };

  /** Update a COCItem field. If the item is locked, opens the amendment modal. */
  const updateItem = (id: string, field: keyof COCItem, value: unknown) => {
    const item = ctx.cocItems().find((i) => i.id === id);
    if (!item) return;

    // Locked items require amendment workflow
    if (item.status === "locked") {
      setSaveError("");
      setAmendingField({
        itemId: id,
        field,
        label: field.replace(/_/g, " "),
        oldValue: String((item as unknown as Record<string, unknown>)[field] ?? ""),
      });
      setAmendNewValue(String(value));
      setAmendInitials("");
      setAmendReason("");
      return;
    }

    // Draft items: apply directly
    ctx.setCocItems(
      ctx.cocItems().map((i) =>
        i.id === id ? { ...i, [field]: value } : i
      )
    );
  };

  /** Apply an amendment to a locked item after initials are provided */
  const applyAmendment = () => writeCustody(async () => {
    const info = amendingField();
    const initials = amendInitials().trim();
    const reason = amendReason().trim();
    if (!info || !initials || !reason) return;
    const result = await invoke<DbCocAmendment>("project_db_amend_coc_item", {
      cocItemId: info.itemId, fieldName: info.field, oldValue: info.oldValue,
      newValue: amendNewValue(), amendedByInitials: initials, reason, reportScope: ctx.requireReportScope(),
    });
    ctx.requireReportScope();
    if (result.cocItemId !== info.itemId || result.fieldName !== info.field) {
      throw new Error("Unexpected amendment acknowledgement. Reload the record.");
    }
    ctx.setCocItems(items => items.map(item => item.id === info.itemId
      ? { ...item, [info.field]: result.newValue, modified_at: result.amendedAt } : item));
    setAmendingField(null);
  });

  const confirmLock = () => writeCustody(async () => {
    const id = lockingItemId();
    const initials = lockInitials().trim();
    const item = ctx.cocItems().find(row => row.id === id);
    if (!item || !initials) return;
    validateCustodyItem(item, ctx.caseInfo().case_number);
    await persistCocItemsToDb([item], initials, ctx.requireReportScope());
    const reportScope = ctx.requireReportScope();
    // A failed lock still leaves a saved draft. It now requires an audited void.
    ctx.setCocItems(items => items.map(row => row.id === id ? { ...row, saved: true } : row));
    const lockedAt = await invoke<string>("project_db_lock_coc_item", { id, lockedBy: initials, reportScope });
    ctx.requireReportScope();
    if (!lockedAt) throw new Error("Missing lock acknowledgement. Reload the record.");
    for (const transfer of item.transfers) pendingTransfers.delete(transfer.id);
    ctx.setCocItems(items => items.map(row => row.id === id
      ? { ...row, status: "locked" as const, locked_at: lockedAt, locked_by: initials, modified_at: lockedAt }
      : row));
    setLockingItemId(null);
    setLockInitials("");
  });

  const confirmVoid = () => writeCustody(async () => {
    const id = voidingItemId();
    const initials = voidInitials().trim();
    const reason = voidReason().trim();
    if (!id || !initials || !reason) return;
    await invoke("project_db_delete_coc_item", { id, voidedBy: initials, reason, reportScope: ctx.requireReportScope() });
    ctx.requireReportScope();
    ctx.setCocItems(items => items.map(row => row.id === id ? { ...row, status: "voided" as const } : row));
    setVoidingItemId(null);
    setVoidInitials("");
    setVoidReason("");
  });

  /** Remove (draft) or void (locked) a COC item */
  const removeItem = (id: string) => {
    const item = ctx.cocItems().find((i) => i.id === id);
    if (!item) return;
    if (item.status === "locked" || "created_at" in item || "saved" in item) {
      // Stored records must go through the audited void workflow.
      setSaveError("");
      setVoidingItemId(id);
      return;
    }
    // Draft items can be removed directly
    ctx.setCocItems(ctx.cocItems().filter((i) => i.id !== id));
  };

  const addTransfer = (cocId: string) => {
    const transfer: COCTransfer = {
      id: crypto.randomUUID(),
      timestamp: "",
      released_by: "",
      received_by: "",
      purpose: "",
      storage_location: "",
      storage_class: undefined,
      storage_location_detail: undefined,
    };
    pendingTransfers.add(transfer.id);
    ctx.setCocItems(
      ctx.cocItems().map((item) =>
        item.id === cocId
          ? { ...item, transfers: [...item.transfers, transfer] }
          : item
      )
    );
  };

  const updateTransfer = (
    cocId: string,
    transferId: string,
    field: keyof COCTransfer,
    value: string
  ) => {
    ctx.setCocItems(
      ctx.cocItems().map((item) =>
        item.id === cocId
          ? {
              ...item,
              transfers: item.transfers.map((t) =>
                t.id === transferId ? { ...t, [field]: value } : t
              ),
            }
          : item
      )
    );
  };

  const removeTransfer = (cocId: string, transferId: string) => {
    ctx.setCocItems(
      ctx.cocItems().map((item) =>
        item.id === cocId
          ? {
              ...item,
              transfers: item.transfers.filter((t) => t.id !== transferId),
            }
          : item
      )
    );
  };

  /** Auto-populate COC items from selected evidence groups with container metadata */
  const autoPopulate = () => {
    const selected = ctx.selectedEvidence();
    if (selected.size === 0) return;

    const groups = ctx.groupedEvidence().filter((g) =>
      selected.has(g.primaryFile.path)
    );
    const existingPaths = new Set(ctx.cocItems().flatMap(c => [c.source, c.evidence_id]));
    const newItems: COCItem[] = [];
    const caseNum = ctx.caseInfo().case_number || "";
    const caseTitle = ctx.caseInfo().case_name || ctx.props.projectName || "";
    const examiner = ctx.examiner().name || "";


    for (const group of groups) {
      const evId = group.primaryFile.path;
      if (existingPaths.has(evId)) continue;

      // Pull container metadata if available
      const info = ctx.props.fileInfoMap.get(group.primaryFile.path);

      // Get prefilled fields from container metadata
      const prefilled = prefillCocFromContainer(
        group,
        info,
        caseNum,
        examiner,
        caseTitle,
      );
      const storage = buildStructuredOptionFieldState(STORAGE_OPTIONS, {
        legacyValue: prefilled.storage_location,
        selectedValue: prefilled.storage_class,
        detail: prefilled.storage_location_detail,
        unknownDefaultsToOther: false,
      });

      newItems.push({
        id: crypto.randomUUID(),
        coc_number: generateCocNumber(caseNum || undefined),
        evidence_id: prefilled.evidence_id || evId,
        case_number: prefilled.case_number || caseNum,
        case_title: prefilled.case_title || caseTitle,
        description: prefilled.description || group.baseName,
        item_type: prefilled.item_type || "Other",
        make: prefilled.make,
        model: prefilled.model,
        serial_number: prefilled.serial_number,
        capacity: prefilled.capacity,
        condition: prefilled.condition || "",
        source: prefilled.source,
        collection_method: prefilled.collection_method,
        acquisition_date: prefilled.acquisition_date || "",
        entered_custody_date: prefilled.entered_custody_date || "",
        collected_date: prefilled.collected_date,
        submitted_by: prefilled.submitted_by || "",
        received_by: prefilled.received_by || "",
        storage_location:
          composeStructuredOptionLegacyValue(STORAGE_OPTIONS, storage) ||
          prefilled.storage_location,
        storage_class: storage.selectedValue || undefined,
        storage_location_detail: storage.detail || undefined,
        transfers: [],
        intake_hashes: prefilled.intake_hashes ?? [],
        notes: prefilled.notes || "",
        status: "draft",
      });
    }

    if (newItems.length > 0) {
      ctx.setCocItems([...ctx.cocItems(), ...newItems]);
      const newExpanded = new Set(expandedItems());
      newItems.forEach((i) => newExpanded.add(i.id));
      setExpandedItems(newExpanded);
    }
  };

  return (
    <fieldset class="space-y-3" disabled={saving()}>
      <Show when={saveError()}><p role="alert" class="text-error text-sm">{saveError()}</p></Show>
      {/* Header */}
      <div class="flex items-center justify-between">
        <div class="flex items-center gap-2">
          <span class="text-base">🔗</span>
          <div>
            <h3 class="text-sm font-semibold">Chain of Custody Records</h3>
            <p class="text-xs text-txt/50">
              Chain of custody per evidence item. Auto-populates from container metadata.
            </p>
          </div>
        </div>
        <div class="flex items-center gap-2">
          <Show when={ctx.selectedEvidence().size > 0}>
            <button
              type="button"
              class="btn-sm flex items-center gap-1.5 text-accent"
              onClick={autoPopulate}
            >
              <HiOutlineDocumentDuplicate class="w-3.5 h-3.5" />
              Auto-populate
            </button>
          </Show>
          <button type="button" class="btn-sm" onClick={addCocItem}>
            <HiOutlinePlus class="w-3.5 h-3.5" />
            Add COC Item
          </button>
        </div>
      </div>

      {/* ── Modals ── */}
      <AmendmentModal
        error={saveError()}
        info={amendingField()}
        newValue={amendNewValue()}
        onNewValueChange={(v) => setAmendNewValue(v)}
        initials={amendInitials()}
        onInitialsChange={(v) => setAmendInitials(v)}
        reason={amendReason()}
        onReasonChange={(v) => setAmendReason(v)}
        onApply={applyAmendment}
        onClose={() => setAmendingField(null)}
      />
      <LockConfirmationModal
        error={saveError()}
        itemId={lockingItemId()}
        initials={lockInitials()}
        onInitialsChange={(v) => setLockInitials(v)}
        onConfirm={confirmLock}
        onClose={() => setLockingItemId(null)}
      />
      <VoidConfirmationModal
        error={saveError()}
        itemId={voidingItemId()}
        initials={voidInitials()}
        onInitialsChange={(v) => setVoidInitials(v)}
        reason={voidReason()}
        onReasonChange={(v) => setVoidReason(v)}
        onConfirm={confirmVoid}
        onClose={() => setVoidingItemId(null)}
      />

      {/* ── COC Items List ── */}
      <Show
        when={ctx.cocItems().length > 0}
        fallback={
          <div class="text-center py-6 text-txt/50 border border-dashed border-border rounded-lg">
            <p class="text-sm mb-0.5">No COC records yet</p>
            <p class="text-xs">Add items or auto-populate from evidence.</p>
          </div>
        }
      >
        <div class="space-y-3">
          <For each={ctx.cocItems()}>
            {(item) => (
              <COCItemRow
                item={item}
                isPendingTransfer={id => pendingTransfers.has(id)}
                isExpanded={expandedItems().has(item.id)}
                onToggle={() => toggleExpanded(item.id)}
                onUpdate={(field, value) => updateItem(item.id, field, value)}
                onRemove={() => removeItem(item.id)}
                onLock={() => {
                  setSaveError("");
                  setLockingItemId(item.id);
                  setLockInitials("");
                }}
                onAddTransfer={() => addTransfer(item.id)}
                onUpdateTransfer={(tid, field, value) => updateTransfer(item.id, tid, field, value)}
                onRemoveTransfer={(tid) => removeTransfer(item.id, tid)}
              />
            )}
          </For>
        </div>
      </Show>
    </fieldset>
  );
}
