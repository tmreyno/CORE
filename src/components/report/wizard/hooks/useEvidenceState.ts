// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal, createMemo, type Accessor, type Setter } from "solid-js";
import type { EvidenceType } from "../../types";
import type { EvidenceGroup } from "../types";
import type { DiscoveredFile } from "../../../../types";
import { groupEvidenceFiles } from "../utils/evidenceUtils";

export type EvidenceAnnotation = { notes?: string; type?: EvidenceType };
export interface EvidenceState {
  evidenceAnnotations: Accessor<Map<string, EvidenceAnnotation>>;
  setEvidenceAnnotations: Setter<Map<string, EvidenceAnnotation>>;
  selectedEvidence: Accessor<Set<string>>;
  setSelectedEvidence: Setter<Set<string>>;
  groupedEvidence: Accessor<EvidenceGroup[]>;
  toggleEvidence: (path: string) => void;
}

export function useEvidenceState(files: DiscoveredFile[]): EvidenceState {
  const [selectedEvidence, setSelectedEvidence] = createSignal<Set<string>>(new Set());

  const [evidenceAnnotations, setEvidenceAnnotations] = createSignal(new Map<string, EvidenceAnnotation>());
  const groupedEvidence = createMemo(() => groupEvidenceFiles(files));

  const toggleEvidence = (path: string) => {
    const current = selectedEvidence();
    const next = new Set(current);
    if (next.has(path)) {
      next.delete(path);
    } else {
      next.add(path);
    }
    setSelectedEvidence(next);
  };

  return {
    selectedEvidence,
    setSelectedEvidence,
    groupedEvidence,
    evidenceAnnotations, setEvidenceAnnotations,
    toggleEvidence,
  };
}
