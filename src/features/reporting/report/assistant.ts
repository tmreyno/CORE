// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { EvidenceItem } from "./contracts";
import { invoke } from "@/infrastructure/tauri/invoke";
import { formatBytes } from "@/utils";
import { isTauri } from "@/utils/platform";

/**
 * Check if AI assistant is available
 */
export async function isAiAvailable(): Promise<boolean> {
  if (!isTauri) {
    return false;
  }

  return invoke<boolean>("is_ai_available");
}

// =============================================================================
// AI Assistant Types
// =============================================================================

export interface AiProviderInfo {
  id: string;
  name: string;
  description: string;
  requires_api_key: boolean;
  default_model: string;
  available_models: string[];
}

export type NarrativeType =
  | "executive_summary"
  | "finding"
  | "timeline"
  | "evidence"
  | "methodology"
  | "conclusion";

// =============================================================================
// AI Assistant Commands
// =============================================================================

/**
 * Get available AI providers
 */
export async function getAiProviders(): Promise<AiProviderInfo[]> {
  if (!isTauri) {
    return [];
  }

  return invoke<AiProviderInfo[]>("get_ai_providers");
}

/**
 * Check if Ollama is running locally
 */
export async function checkOllamaConnection(): Promise<boolean> {
  if (!isTauri) {
    return false;
  }

  return invoke<boolean>("check_ollama_connection");
}

/**
 * Generate AI narrative for a report section
 */
export async function generateAiNarrative(
  context: string,
  narrativeType: NarrativeType,
  provider: string,
  model: string,
  apiKey?: string,
): Promise<string> {
  if (!isTauri) {
    void context;
    void narrativeType;
    void provider;
    void model;
    void apiKey;
    throw new Error("AI report narrative generation is available in the desktop app.");
  }

  return invoke<string>("generate_ai_narrative", {
    context,
    narrativeType,
    provider,
    model,
    apiKey: apiKey ?? null,
  });
}

/**
 * Build context string from evidence items for AI
 */
export function buildEvidenceContext(evidenceItems: EvidenceItem[]): string {
  const lines: string[] = [];

  lines.push("=== EVIDENCE ITEMS ===\n");

  for (const item of evidenceItems) {
    lines.push(`Evidence ID: ${item.evidence_id}`);
    lines.push(`Description: ${item.description}`);
    lines.push(`Type: ${item.evidence_type}`);

    if (item.model) lines.push(`Model: ${item.model}`);
    if (item.serial_number) lines.push(`Serial Number: ${item.serial_number}`);
    if (item.capacity) lines.push(`Capacity: ${item.capacity}`);

    if (item.image_info) {
      lines.push(`Image Format: ${item.image_info.format}`);
      lines.push(`Total Size: ${formatBytes(item.image_info.total_size)}`);
      if (item.image_info.acquisition_tool) {
        lines.push(`Acquisition Tool: ${item.image_info.acquisition_tool}`);
      }
    }

    if (item.acquisition_hashes.length > 0) {
      lines.push("Hash Values:");
      for (const hash of item.acquisition_hashes) {
        const verified = hash.verified ? " (verified)" : "";
        lines.push(`  ${hash.algorithm}: ${hash.value}${verified}`);
      }
    }

    if (item.notes) lines.push(`Notes: ${item.notes}`);

    lines.push(""); // Blank line between items
  }

  return lines.join("\n");
}
