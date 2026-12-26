import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { expect, it, vi } from "vitest";
import { mockInvoke } from "../../../../__tests__/setup";
import type { COCItem } from "../../types";
import { COCFormSection } from "../steps/reportdata/COCFormSection";

const wizard = vi.hoisted(() => vi.fn());
vi.mock("../WizardContext", () => ({ useWizard: wizard }));
vi.mock("../../../../utils/platform", async original => ({
  ...(await original<typeof import("../../../../utils/platform")>()), isTauri: true,
}));

it("uses database acknowledgements when locking, amending and voiding a custody item", async () => {
  const [cocItems, setCocItems] = createSignal<COCItem[]>([{
    id: "coc-3", evidence_id: "Ev-4", case_number: "Case-9", coc_number: "C-3",
    description: "Drive", item_type: "ForensicImage", condition: "", serial_number: "123",
    acquisition_date: "", entered_custody_date: "", submitted_by: "", received_by: "",
    transfers: [], intake_hashes: [], status: "draft",
  }]);
  const reportScope = { projectId: "A", projectPath: "/case/a.cffx", sessionId: "a1", user: "Analyst" };
  let active = true;
  const requireReportScope = () => {
    if (!active) throw new Error("Original session ended");
    return reportScope;
  };
  wizard.mockReturnValue({ requireReportScope, cocItems, setCocItems, selectedEvidence: () => new Set(), caseInfo: () => ({ case_number: "Case-9" }) });
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(() => <COCFormSection />, host);
  const lockedAt = "2026-07-19T10:00:00Z";
  let rejected = "project_db_lock_coc_item";
  mockInvoke.mockImplementation(async (command: string) => {
    if (rejected === command) throw new Error("Transaction rejected");
    if (command === "project_db_lock_coc_item") return lockedAt;
    if (command === "project_db_amend_coc_item") return {
      cocItemId: "coc-3", fieldName: "serial_number", newValue: "124", amendedAt: "2026-07-20T01:23:00Z",
    };
  });
  const click = (selector: string) => host.querySelector<HTMLElement>(selector)!.click();
  const input = (selector: string, value: string) => {
    const field = host.querySelector<HTMLInputElement>(selector)!;
    field.value = value;
    field.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const confirm = () => click(".modal-footer .btn-primary");
  const initials = () => input('.modal-body input[placeholder="e.g., JD"]', "ab");
  const failed = () => vi.waitFor(() => expect(host.querySelector(".modal-content [role=alert]")?.textContent).toContain("Transaction rejected"));
  try {
    click('[title^="Lock this record"]');
    initials();
    mockInvoke.mockImplementationOnce(async () => { active = false; });
    confirm();
    await vi.waitFor(() => expect(host.querySelector(".modal-content [role=alert]")?.textContent).toContain("Original session ended"));
    expect(mockInvoke).toHaveBeenCalledWith("project_db_sync_coc_items", expect.objectContaining({ reportScope }));
    expect(mockInvoke.mock.calls.some(([cmd]) => cmd === "project_db_lock_coc_item")).toBe(false);
    active = true;
    confirm();
    await failed();
    expect(cocItems()[0].status).toBe("draft");
    rejected = "";
    confirm();
    await vi.waitFor(() => expect(cocItems()[0].status).toBe("locked"));
    expect(cocItems()[0]).toMatchObject({ locked_at: lockedAt, locked_by: "AB" });
    expect(mockInvoke).toHaveBeenCalledWith("project_db_lock_coc_item", { id: "coc-3", lockedBy: "AB", reportScope });
    click(".cursor-pointer");
    const fields = host.querySelector<HTMLSelectElement>('[aria-label="Amend locked field"]')!;
    fields.value = "serial_number";
    fields.dispatchEvent(new Event("change", { bubbles: true }));
    input(".modal-body input", "124");
    initials();
    input('.modal-body input[placeholder*="Corrected"]', "Checked label");
    rejected = "project_db_amend_coc_item";
    confirm();
    await failed();
    expect(cocItems()[0].serial_number).toBe("123");
    rejected = "";
    confirm();
    await vi.waitFor(() => expect(cocItems()[0].serial_number).toBe("124"));
    expect(mockInvoke).toHaveBeenCalledWith("project_db_amend_coc_item", {
      cocItemId: "coc-3", fieldName: "serial_number", oldValue: "123", newValue: "124",
      amendedByInitials: "AB", reason: "Checked label", reportScope,
    });
    click('[title="Void this record"]');
    initials();
    input('.modal-body input[placeholder*="Duplicate"]', "Duplicate");
    rejected = "project_db_delete_coc_item";
    confirm();
    await failed();
    expect(cocItems()[0].status).toBe("locked");
    rejected = "";
    confirm();
    await vi.waitFor(() => expect(cocItems()[0].status).toBe("voided"));
    expect(mockInvoke).toHaveBeenCalledWith("project_db_delete_coc_item", {
      id: "coc-3", voidedBy: "AB", reason: "Duplicate", reportScope,
    });
  } finally {
    dispose();
    host.remove();
  }
});
