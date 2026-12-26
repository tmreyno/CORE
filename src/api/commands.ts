// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Tauri Commands API
 *
 * Type-safe wrappers for Tauri invoke calls. Use these instead of raw invoke()
 * calls for better type safety and centralized command management.
 *
 * @example
 * ```tsx
 * import { commands } from '../api/commands';
 *
 * // Container operations
 * const info = await commands.container.getInfo(path);
 * const children = await commands.container.getChildren(path, parentId);
 *
 * // Hash operations
 * await commands.hash.compute(path, 'SHA-256');
 *
 * // Database operations
 * await commands.database.upsertFile(fileData);
 * ```
 */

export type * from "./contracts";
import { containerCommands } from "./containers";
export * from "./containers";
import { hashCommands } from "./hashing";
export * from "./hashing";
import { artifactCommands, sourceAnalysisCommands } from "./analysis";
export * from "./analysis";
import { projectDbCommands } from "./projects";
export * from "./projects";
import { viewerCommands, documentCommands, imageCommands, binaryCommands } from "./preview";
export * from "./preview";
import {
  registryCommands,
  plistCommands,
  emailCommands,
  pstCommands,
  spreadsheetCommands,
  officeCommands,
  sqliteCommands,
} from "./documents";
export * from "./documents";
import { databaseCommands, systemCommands } from "./database";
export * from "./database";

// =============================================================================
// Unified Commands Export
// =============================================================================

/**
 * Unified commands API for all Tauri backend operations.
 * Provides type-safe wrappers with organized namespaces.
 */
export const commands = {
  container: containerCommands,
  hash: hashCommands,
  artifact: artifactCommands,
  sourceAnalysis: sourceAnalysisCommands,
  projectDb: projectDbCommands,
  viewer: viewerCommands,
  document: documentCommands,
  image: imageCommands,
  binary: binaryCommands,
  registry: registryCommands,
  plist: plistCommands,
  email: emailCommands,
  pst: pstCommands,
  spreadsheet: spreadsheetCommands,
  office: officeCommands,
  sqlite: sqliteCommands,
  database: databaseCommands,
  system: systemCommands,
} as const;

export default commands;
