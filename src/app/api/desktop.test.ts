import { expect, it, vi } from "vitest";
import { invoke } from "@/infrastructure/tauri/invoke";
import { cleanupPreviewCache, collectSupportLogs, writeTextFile } from "./desktop";

vi.mock("@/infrastructure/tauri/invoke", () => ({ invoke: vi.fn() }));

it("preserves desktop command names, arguments and log location", async () => {
  const native = vi.mocked(invoke);
  native.mockResolvedValueOnce({ deleted: 2 }).mockResolvedValueOnce("support.zip");
  await cleanupPreviewCache();
  expect(await collectSupportLogs("support.zip")).toBe("support.zip");
  await writeTextFile("/tmp/bookmarks.json", "[]");
  expect(native.mock.calls).toEqual([
    ["cleanup_preview_cache"],
    ["collect_support_logs", { destPath: "support.zip" }],
    ["write_text_file", { path: "/tmp/bookmarks.json", content: "[]" }],
  ]);
});

it("propagates a failed export once for the sidebar to report", async () => {
  const native = vi.mocked(invoke).mockClear().mockRejectedValueOnce(new Error("Read only"));
  await expect(writeTextFile("bookmarks.json", "[]")).rejects.toThrow("Read only");
  expect(native).toHaveBeenCalledOnce();
});
