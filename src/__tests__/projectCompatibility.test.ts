import { expect, it } from "vitest";
import review from "../../tests/fixtures/projects/review-v2.cffx?raw";
import { parseBrowserProjectFile } from "../features/projects/state/useProjectIO";

it("preserves the same v2 case and viewer data as the native loader", () => {
  const { project, path } = parseBrowserProjectFile(review, "review.cffx");
  expect(path).toBe("review.cffx");
  expect(project).toMatchObject(JSON.parse(review));
  expect(project.sessions).toEqual([]);
  expect(project.bookmarks).toEqual([]);
  expect(project.notes).toEqual([]);
});
