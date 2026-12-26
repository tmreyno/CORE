// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal } from "solid-js";

/** A native menu accelerator and WebView event can request the same save. */
export function createManualSave() {
  const [pending, setPending] = createSignal(false);

  async function run(save: () => Promise<unknown>) {
    if (pending()) return;
    setPending(true);
    try {
      await save();
    } finally {
      setPending(false);
    }
  }

  return { pending, run };
}
