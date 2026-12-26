// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/* @refresh reload */
import { render } from "solid-js/web";
import { AppRouter } from "./app/AppRouter";
import "./index.css";
import { VerifiedExportDialog } from "./features/evidence/components/EvidenceTree/VerifiedExport";

render(() => <><AppRouter /><VerifiedExportDialog /></>, document.getElementById("root") as HTMLElement);
