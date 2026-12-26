import { expect, it } from "vitest";
import { indexingLabel } from "./IndexControls";

it("distinguishes the first extraction from a stalled counter and shows checkpoint reuse", () => {
  const initial = {
    phase: "extractingContent" as const, containerPath: "/case/Archive.E01",
    filesIndexed: 0, filesTotal: 0, percent: 0, currentFile: "", contentExtracted: 0,
  };
  expect(indexingLabel(initial)).toContain("Reading first files");
  expect(indexingLabel({...initial, checkpointError:true})).toContain("Cannot save checkpoints");
  expect(indexingLabel({...initial, filesIndexed:253, contentExtracted:253, resumed:253})).toContain("253 restored");
});
