import { expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { StatusBar } from "./StatusBarComponent";

it("routes the three project counters to separate destinations", () => {
  const root = document.createElement("div");
  document.body.append(root);
  const onNoteClick = vi.fn();
  const onBookmarkClick = vi.fn();
  const onActivityClick = vi.fn();
  const dispose = render(() =>
    <StatusBar statusKind="ok" statusMessage="Ready" discoveredCount={1} totalSize={100}
      selectedCount={0} systemStats={null} activityCount={4} noteCount={2} bookmarkCount={3}
      onNoteClick={onNoteClick} onBookmarkClick={onBookmarkClick} onActivityClick={onActivityClick} />, root);
  try {
    root.querySelector<HTMLButtonElement>('button[title^="2 notes"]')!.click();
    expect(onNoteClick).toHaveBeenCalledOnce();
    expect(onBookmarkClick).not.toHaveBeenCalled();
    root.querySelector<HTMLButtonElement>('button[title^="3 bookmarks"]')!.click();
    expect(onBookmarkClick).toHaveBeenCalledOnce();
    root.querySelector<HTMLButtonElement>('button[title^="4 activity"]')!.click();
    expect(onActivityClick).toHaveBeenCalledOnce();
  } finally {
    dispose();
    root.remove();
  }
});
