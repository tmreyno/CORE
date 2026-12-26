// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { describe, it, expect, beforeEach, vi } from "vitest";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { DatabaseViewer } from "./DatabaseViewer";
import { mockInvoke } from "../__tests__/setup";

vi.mock("../utils/platform", () => ({
  isTauri: true,
}));

// Helper to render and return the container
function renderComponent(component: () => any) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const dispose = render(component, container);
  return { container, dispose };
}

// Wait for async updates
const tick = (ms = 50) => new Promise(resolve => setTimeout(resolve, ms));

// ============================================================================
// Test Data
// ============================================================================

const mockDatabaseInfo = {
  path: "/test/evidence.db",
  fileSize: 2048000,
  pageSize: 4096,
  pageCount: 500,
  sqliteVersion: "3.42.0",
  tables: [
    {
      name: "contacts",
      rowCount: 150,
      columnCount: 4,
      isSystem: false,
    },
    {
      name: "messages",
      rowCount: 3200,
      columnCount: 6,
      isSystem: false,
    },
    {
      name: "sqlite_master",
      rowCount: 5,
      columnCount: 5,
      isSystem: true,
    },
    {
      name: "sqlite_sequence",
      rowCount: 2,
      columnCount: 2,
      isSystem: true,
    },
    {
      name: "call_log",
      rowCount: 89,
      columnCount: 8,
      isSystem: false,
    },
  ],
};

const mockTableSchema = {
  name: "contacts",
  columns: [
    { index: 0, name: "id", dataType: "INTEGER", isPrimaryKey: true, nullable: false, defaultValue: null },
    { index: 1, name: "name", dataType: "TEXT", isPrimaryKey: false, nullable: false, defaultValue: null },
    { index: 2, name: "phone", dataType: "TEXT", isPrimaryKey: false, nullable: true, defaultValue: null },
    { index: 3, name: "email", dataType: "TEXT", isPrimaryKey: false, nullable: true, defaultValue: "''" },
  ],
  rowCount: 150,
  createSql: "CREATE TABLE contacts (id INTEGER PRIMARY KEY, name TEXT NOT NULL, phone TEXT, email TEXT DEFAULT '')",
  indexes: [],
};

const mockTableRows = {
  tableName: "contacts",
  columns: ["id", "name", "phone", "email"],
  rows: [
    ["1", "John Doe", "+1-555-0101", "john@example.com"],
    ["2", "Jane Smith", "+1-555-0102", "jane@example.com"],
    ["3", "Bob Wilson", null, "bob@example.com"],
  ],
  totalCount: 150,
  page: 0,
  pageSize: 100,
  hasMore: true,
};

// ============================================================================
// Tests
// ============================================================================

describe("DatabaseViewer", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    mockInvoke.mockReset();
  });

  it("renders loading state initially", () => {
    mockInvoke.mockReturnValue(new Promise(() => {}));
    const { container } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    expect(container.textContent).toContain("Loading database");
  });

  it("renders error state on failure", async () => {
    mockInvoke.mockRejectedValue(new Error("Not a valid SQLite database"));
    const { container } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();
    expect(container.textContent).toContain("Failed to load database");
    expect(container.textContent).toContain("Not a valid SQLite database");
  });

  it("renders database info after loading", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return mockDatabaseInfo;
      if (cmd === "database_get_table_schema") return mockTableSchema;
      if (cmd === "database_query_table") return mockTableRows;
      return null;
    });

    const { container } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();

    expect(container.textContent).toContain("SQLite");
    expect(container.textContent).toContain("5 tables");
  });

  it("rejects stale rows if the WAL changes before reading the table", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return { ...mockDatabaseInfo, walStatus: "absent", snapshotId: "before" };
      if (cmd === "database_get_table_schema") return { ...mockTableSchema, snapshotId: "before" };
      if (cmd === "database_query_table") return { ...mockTableRows, snapshotId: "after" };
    });
    const { container, dispose } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();
    expect(container.textContent).toContain("WAL absent");
    expect(container.textContent).toContain("database or WAL changed");
    expect(container.textContent).not.toContain("John Doe");
    dispose();
  });

  it("clears previous rows when a different table fails to load", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return mockDatabaseInfo;
      if (cmd === "database_get_table_schema") return mockTableSchema;
      if (cmd === "database_query_table") return mockTableRows;
    });
    const { container, dispose } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();
    expect(container.textContent).toContain("John Doe");
    mockInvoke.mockRejectedValue(new Error("Unreadable page"));
    const buttons = Array.from(container.querySelectorAll("button"));
    buttons.find(button => button.textContent?.includes("messages"))!.click();
    await tick();
    expect(container.textContent).toContain("Unreadable page");
    expect(container.textContent).not.toContain("John Doe");
    dispose();
  });

  it("renders user tables in table list", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return mockDatabaseInfo;
      if (cmd === "database_get_table_schema") return mockTableSchema;
      if (cmd === "database_query_table") return mockTableRows;
      return null;
    });

    const { container } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();

    expect(container.textContent).toContain("contacts");
    expect(container.textContent).toContain("messages");
    expect(container.textContent).toContain("call_log");
  });

  it("renders system tables section", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return mockDatabaseInfo;
      if (cmd === "database_get_table_schema") return mockTableSchema;
      if (cmd === "database_query_table") return mockTableRows;
      return null;
    });

    const { container } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();

    expect(container.textContent).toContain("System");
  });

  it("renders schema columns for selected table", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return mockDatabaseInfo;
      if (cmd === "database_get_table_schema") return mockTableSchema;
      if (cmd === "database_query_table") return mockTableRows;
      return null;
    });

    const { container } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();

    expect(container.textContent).toContain("id");
    expect(container.textContent).toContain("name");
    expect(container.textContent).toContain("phone");
    expect(container.textContent).toContain("email");
  });

  it("renders table row data", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return mockDatabaseInfo;
      if (cmd === "database_get_table_schema") return mockTableSchema;
      if (cmd === "database_query_table") return mockTableRows;
      return null;
    });

    const { container } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();

    expect(container.textContent).toContain("John Doe");
    expect(container.textContent).toContain("Jane Smith");
    expect(container.textContent).toContain("Bob Wilson");
  });

  it("invokes correct commands on load", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return mockDatabaseInfo;
      if (cmd === "database_get_table_schema") return mockTableSchema;
      if (cmd === "database_query_table") return mockTableRows;
      return null;
    });

    renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();

    expect(mockInvoke).toHaveBeenCalledWith("database_get_info", { path: "/test/evidence.db" });
  });

  it("invokes source commands when an evidence source is provided", async () => {
    const source = {
      containerPath: "/evidence/case.ad1",
      entryPath: "data/messages.db",
      containerType: "ad1",
      size: 8192,
    };
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info_source") return mockDatabaseInfo;
      if (cmd === "database_get_table_schema_source") return mockTableSchema;
      if (cmd === "database_query_table_source") return mockTableRows;
      return null;
    });

    renderComponent(() => <DatabaseViewer path="/tmp/messages.db" source={source} />);
    await tick();

    expect(mockInvoke).toHaveBeenCalledWith("database_get_info_source", { source });
    expect(mockInvoke).toHaveBeenCalledWith("database_get_table_schema_source", {
      source,
      tableName: "contacts",
    });
    expect(mockInvoke).toHaveBeenCalledWith("database_query_table_source", {
      source,
      tableName: "contacts",
      page: 0,
      pageSize: 100,
    });
  });

  it("ignores stale database info after the selected database changes", async () => {
    let resolveSlowInfo: (value: typeof mockDatabaseInfo) => void = () => {};
    const slowInfo = new Promise<typeof mockDatabaseInfo>((resolve) => {
      resolveSlowInfo = resolve;
    });
    const currentInfo = {
      ...mockDatabaseInfo,
      path: "/test/current.db",
      tables: [
        {
          name: "current_table",
          rowCount: 1,
          columnCount: 1,
          isSystem: false,
        },
      ],
    };
    const currentSchema = {
      ...mockTableSchema,
      name: "current_table",
      columns: [
        {
          index: 0,
          name: "current_col",
          dataType: "TEXT",
          isPrimaryKey: false,
          nullable: true,
          defaultValue: null,
        },
      ],
    };
    const currentRows = {
      tableName: "current_table",
      columns: ["current_col"],
      rows: [["Current Row"]],
      totalCount: 1,
      page: 0,
      pageSize: 100,
      hasMore: false,
    };

    mockInvoke.mockImplementation((cmd: string, args: any) => {
      if (cmd === "database_get_info" && args?.path === "/test/slow.db") {
        return slowInfo;
      }
      if (cmd === "database_get_info" && args?.path === "/test/current.db") {
        return Promise.resolve(currentInfo);
      }
      if (
        cmd === "database_get_table_schema" &&
        args?.dbPath === "/test/current.db"
      ) {
        return Promise.resolve(currentSchema);
      }
      if (cmd === "database_query_table" && args?.dbPath === "/test/current.db") {
        return Promise.resolve(currentRows);
      }
      if (cmd === "database_get_table_schema" && args?.dbPath === "/test/slow.db") {
        return Promise.resolve(mockTableSchema);
      }
      if (cmd === "database_query_table" && args?.dbPath === "/test/slow.db") {
        return Promise.resolve({
          ...mockTableRows,
          rows: [["1", "Stale Row", null, null]],
        });
      }
      return Promise.reject(new Error(`Unexpected invoke: ${cmd}`));
    });

    const [path, setPath] = createSignal("/test/slow.db");
    const { container } = renderComponent(() => <DatabaseViewer path={path()} />);
    await tick();

    setPath("/test/current.db");
    await tick();

    expect(container.textContent).toContain("current_table");
    expect(container.textContent).toContain("Current Row");

    resolveSlowInfo({
      ...mockDatabaseInfo,
      path: "/test/slow.db",
      tables: [
        {
          name: "stale_table",
          rowCount: 1,
          columnCount: 1,
          isSystem: false,
        },
      ],
    });
    await tick();

    expect(container.textContent).toContain("current_table");
    expect(container.textContent).toContain("Current Row");
    expect(container.textContent).not.toContain("stale_table");
    expect(container.textContent).not.toContain("Stale Row");
  });

  it("shows row counts for tables", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return mockDatabaseInfo;
      if (cmd === "database_get_table_schema") return mockTableSchema;
      if (cmd === "database_query_table") return mockTableRows;
      return null;
    });

    const { container } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();

    expect(container.textContent).toContain("150");
  });

  it("shows pagination info", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return mockDatabaseInfo;
      if (cmd === "database_get_table_schema") return mockTableSchema;
      if (cmd === "database_query_table") return mockTableRows;
      return null;
    });

    const { container } = renderComponent(() => <DatabaseViewer path="/test/evidence.db" />);
    await tick();

    expect(container.textContent).toContain("150 rows");
  });

  it("handles database with no user tables", async () => {
    const emptyDbInfo = {
      ...mockDatabaseInfo,
      tables: [
        {
          name: "sqlite_master",
          rowCount: 1,
          columnCount: 5,
          isSystem: true,
        },
      ],
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "database_get_info") return emptyDbInfo;
      return null;
    });

    const { container } = renderComponent(() => <DatabaseViewer path="/test/empty.db" />);
    await tick();

    expect(container.textContent).toContain("SQLite");
  });
});
