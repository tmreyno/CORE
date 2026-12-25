import { describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { NoteItem } from "./NoteItem";
import type { ProjectNote } from "../../types/project";

describe("NoteItem", () => {
  it("opens a linked file without requiring hover or also opening the editor", () => {
    const note: ProjectNote = {
      id: "1", title: "Check source", content: "Follow up", target_type: "file",
      target_path: "/Evidence/Review.raw", created_by: "Examiner",
      created_at: "2026-01-01T00:00:00Z", modified_at: "2026-01-01T00:00:00Z",
    };
    const onEdit = vi.fn();
    const onNavigate = vi.fn();
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <NoteItem note={note} onEdit={onEdit} onNavigate={onNavigate} />, root);
    try {
      const buttons = Array.from(root.querySelectorAll("button"));
      buttons.find(button => button.textContent === "Open Review.raw")!.click();
      expect(onNavigate).toHaveBeenCalledWith(note);
      expect(onEdit).not.toHaveBeenCalled();
      buttons.find(button => button.textContent === note.title)!.click();
      expect(onEdit).toHaveBeenCalledWith(note);
      expect(onNavigate).toHaveBeenCalledOnce();
    } finally {
      dispose();
      root.remove();
    }
  });
});
