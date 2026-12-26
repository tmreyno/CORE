import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { expect, it, vi } from "vitest";
import { groupEvidenceFiles } from "../../utils/evidenceUtils";
import { EvidenceCard } from "./EvidenceCard";

const { wizard } = vi.hoisted(() => ({ wizard: vi.fn() }));
vi.mock("../../WizardContext", () => ({ useWizard: wizard }));

it("shows the missing part and withholds a previous match until the current report can include it", () => {
  const file = { path: "/case/encrypted.ad1", filename: "encrypted.ad1", container_type: "AD1", size: 1024 };
  const [missing, setMissing] = createSignal([".ad10"]);
  const [error, setError] = createSignal("");
  const [verified, setVerified] = createSignal(true);
  wizard.mockReturnValue({
    selectedEvidence: () => new Set([file.path]),
    props: {
      get fileInfoMap() {
        return new Map([[file.path, { ad1: { segment: { segment_number: 13 }, missing_segments: missing() } }]]);
      },
      get fileStatusMap() {
        return error() ? new Map([[file.path, { status: "error", error: error() }]]) : new Map();
      },
      get fileHashMap() {
        return new Map([[file.path, { algorithm: "MD5", hash: "c".repeat(32), verified: verified() }]]);
      },
    },
  });
  const host = document.createElement("div");
  const dispose = render(() => <EvidenceCard group={groupEvidenceFiles([file])[0]}
    isExpanded={false} onToggleExpand={() => {}} notes="" onNotesChange={() => {}} onTypeChange={() => {}} />, host);
  try {
    expect(host.textContent).not.toContain("✓ Verified");
    expect(host.textContent).toContain(".ad10");
    expect(host.textContent).toContain("(available parts)");
    expect(host.textContent).not.toContain("(total)");
    setError("Damaged block");
    setMissing([]);
    expect(host.textContent).toContain("Damaged block");
    expect(host.textContent).not.toContain("✓ Verified");
    setVerified(false);
    setError("Hash mismatch");
    expect(host.textContent).toContain("✗ Mismatch");
    setError("");
    setVerified(true);
    expect(host.textContent).toContain("✓ Verified");
  } finally {
    dispose();
  }
});
