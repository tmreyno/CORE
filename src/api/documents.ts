// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { invoke } from "@/infrastructure/tauri/invoke";
import type { HashSourceInput } from "./contracts";

// =============================================================================
// Registry Viewer Commands
// =============================================================================

export const registryCommands = {
  getInfo: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("registry_get_info", { path }),

  getInfoSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("registry_get_info_source", { source }),

  getSubkeys: <T = unknown>(hivePath: string, keyPath: string): Promise<T> =>
    invoke<T>("registry_get_subkeys", { hivePath, keyPath }),

  getSubkeysSource: <T = unknown>(
    source: HashSourceInput,
    keyPath: string,
  ): Promise<T> =>
    invoke<T>("registry_get_subkeys_source", { source, keyPath }),

  getKeyInfo: <T = unknown>(hivePath: string, keyPath: string): Promise<T> =>
    invoke<T>("registry_get_key_info", { hivePath, keyPath }),

  getKeyInfoSource: <T = unknown>(
    source: HashSourceInput,
    keyPath: string,
  ): Promise<T> =>
    invoke<T>("registry_get_key_info_source", { source, keyPath }),
};

// =============================================================================
// PLIST Commands
// =============================================================================

export const plistCommands = {
  /**
   * Read and flatten a plist from a local file path.
   */
  read: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("plist_read", { path }),

  /**
   * Read and flatten a plist from a local file or supported container entry.
   */
  readSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("plist_read_source", { source }),
};

// =============================================================================
// Email Commands
// =============================================================================

export const emailCommands = {
  parseEml: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("email_parse_eml", { path }),

  parseEmlSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("email_parse_eml_source", { source }),

  parseMbox: <T = unknown>(path: string, maxMessages?: number): Promise<T> =>
    invoke<T>("email_parse_mbox", { path, maxMessages }),

  parseMboxSource: <T = unknown>(
    source: HashSourceInput,
    maxMessages?: number,
  ): Promise<T> =>
    invoke<T>("email_parse_mbox_source", { source, maxMessages }),

  parseMsg: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("email_parse_msg", { path }),

  parseMsgSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("email_parse_msg_source", { source }),
};

// =============================================================================
// PST/OST Commands
// =============================================================================

export const pstCommands = {
  getFolders: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("pst_get_folders", { path }),

  getFoldersSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("pst_get_folders_source", { source }),

  getMessages: <T = unknown>(
    path: string,
    folderNodeId: number,
    offset?: number,
    limit?: number,
  ): Promise<T> =>
    invoke<T>("pst_get_messages", { path, folderNodeId, offset, limit }),

  getMessagesSource: <T = unknown>(
    source: HashSourceInput,
    folderNodeId: number,
    offset?: number,
    limit?: number,
  ): Promise<T> =>
    invoke<T>("pst_get_messages_source", {
      source,
      folderNodeId,
      offset,
      limit,
    }),

  getMessageDetail: <T = unknown>(
    path: string,
    messageNodeId: number,
  ): Promise<T> => invoke<T>("pst_get_message_detail", { path, messageNodeId }),

  getMessageDetailSource: <T = unknown>(
    source: HashSourceInput,
    messageNodeId: number,
  ): Promise<T> =>
    invoke<T>("pst_get_message_detail_source", { source, messageNodeId }),
};

// =============================================================================
// Spreadsheet Commands
// =============================================================================

export const spreadsheetCommands = {
  info: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("spreadsheet_info", { path }),

  infoSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("spreadsheet_info_source", { source }),

  readSheet: <T = unknown>(
    path: string,
    sheetName: string,
    startRow?: number,
    maxRows?: number,
  ): Promise<T> =>
    invoke<T>("spreadsheet_read_sheet", { path, sheetName, startRow, maxRows }),

  readSheetSource: <T = unknown>(
    source: HashSourceInput,
    sheetName: string,
    startRow?: number,
    maxRows?: number,
  ): Promise<T> =>
    invoke<T>("spreadsheet_read_sheet_source", {
      source,
      sheetName,
      startRow,
      maxRows,
    }),
};

// =============================================================================
// Office Commands
// =============================================================================

export const officeCommands = {
  readDocument: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("office_read_document", { path }),

  readDocumentSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("office_read_document_source", { source }),
};

// =============================================================================
// SQLite Viewer Commands
// =============================================================================

export const sqliteCommands = {
  getInfo: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("database_get_info", { path }),

  getInfoSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("database_get_info_source", { source }),

  getTableSchema: <T = unknown>(
    dbPath: string,
    tableName: string,
  ): Promise<T> =>
    invoke<T>("database_get_table_schema", { dbPath, tableName }),

  getTableSchemaSource: <T = unknown>(
    source: HashSourceInput,
    tableName: string,
  ): Promise<T> =>
    invoke<T>("database_get_table_schema_source", { source, tableName }),

  queryTable: <T = unknown>(
    dbPath: string,
    tableName: string,
    page: number,
    pageSize: number,
  ): Promise<T> =>
    invoke<T>("database_query_table", { dbPath, tableName, page, pageSize }),

  queryTableSource: <T = unknown>(
    source: HashSourceInput,
    tableName: string,
    page: number,
    pageSize: number,
  ): Promise<T> =>
    invoke<T>("database_query_table_source", {
      source,
      tableName,
      page,
      pageSize,
    }),
};
