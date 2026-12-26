import { expect, it } from "vitest";
import { mockInvoke } from "../../__tests__/setup";
import { resolveEvidenceSources } from "../evidenceSources";

it("resolves each dropped path without adding unrelated siblings", async () => {
  mockInvoke.mockImplementation(
    async (cmd: string, args: { path?: string; dirPath?: string }) =>
      cmd === "path_is_directory"
        ? args.path === "/images"
        : [
            { path: args.dirPath + "/a.ad1" },
            { path: args.dirPath + "/b.E01" },
          ],
  );
  const files = await resolveEvidenceSources([
    "/one/a.ad1",
    "/two/b.E01",
    "/images",
    "/one/a.ad1",
  ]);
  expect(files.map((f) => f.path).sort()).toEqual([
    "/images/a.ad1",
    "/images/b.E01",
    "/one/a.ad1",
    "/two/b.E01",
  ]);
  await expect(resolveEvidenceSources(["/one/a.ad2"])).rejects.toThrow(
    "first segment",
  );
});
