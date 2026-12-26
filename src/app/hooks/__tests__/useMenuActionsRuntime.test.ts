// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { mockListen } from "@/__tests__/setup";
import { useMenuActions, type UseMenuActionsDeps } from "../useMenuActions";

const menu = vi.hoisted(() => {
  const listen = vi.fn<(name: string, receive: (event: { payload: string }) => void) => Promise<() => void>>();
  return {
    platform: { isTauri: false },
    listen,
    getCurrentWebviewWindow: vi.fn(() => ({ listen })),
  };
});

vi.mock("@/utils/platform", () => menu.platform);
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: menu.getCurrentWebviewWindow,
}));

function mountMenu(isTauri: boolean) {
  menu.platform.isTauri = isTauri;
  const onOpenProject = vi.fn();
  const dispose = createRoot((dispose) => {
    useMenuActions({ onOpenProject: () => onOpenProject() } as UseMenuActionsDeps);
    return dispose;
  });
  return { dispose, onOpenProject };
}

describe("useMenuActions runtime guards", () => {
  it("does not register native menu listeners outside a Tauri runtime", async () => {
    const { dispose } = mountMenu(false);
    try {
      await Promise.resolve();
      expect(menu.getCurrentWebviewWindow).not.toHaveBeenCalled();
      expect(menu.listen).not.toHaveBeenCalled();
      expect(mockListen).not.toHaveBeenCalledWith("menu-action", expect.any(Function));
    } finally {
      dispose();
    }
  });

  it("dispatches only the current WebView's menu actions and removes its listener on disposal", async () => {
    const unlisten = vi.fn();
    menu.listen.mockResolvedValueOnce(unlisten);
    const { dispose, onOpenProject } = mountMenu(true);
    try {
      await Promise.resolve();
      expect(menu.getCurrentWebviewWindow).toHaveBeenCalledOnce();
      expect(menu.listen).toHaveBeenCalledExactlyOnceWith("menu-action", expect.any(Function));
      expect(mockListen).not.toHaveBeenCalledWith("menu-action", expect.any(Function));
      const receive = menu.listen.mock.calls[0][1];
      receive({ payload: "open-project" });
      expect(onOpenProject).toHaveBeenCalledOnce();
      expect(unlisten).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("ignores queued actions and removes a listener that finishes registering after disposal", async () => {
    let finish!: (unlisten: () => void) => void;
    const registration = new Promise<() => void>(resolve => { finish = resolve; });
    menu.listen.mockReturnValueOnce(registration);
    const { dispose, onOpenProject } = mountMenu(true);
    await Promise.resolve();
    dispose();

    const receive = menu.listen.mock.calls[0][1];
    receive({ payload: "open-project" });
    const unlisten = vi.fn();
    finish(unlisten);
    await registration;
    expect(onOpenProject).not.toHaveBeenCalled();
    expect(unlisten).toHaveBeenCalledOnce();
  });
});
