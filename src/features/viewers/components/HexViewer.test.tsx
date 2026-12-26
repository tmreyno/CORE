// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { describe, it, expect, beforeEach, vi } from "vitest";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { HexViewer } from "./HexViewer";
import { mockInvoke } from "@/__tests__/setup";

vi.mock("@/utils/platform", () => ({
  isTauri: true,
}));

// Mock the hooks module used by HexViewer
const mockReadBytesFromSource = vi.fn();
const mockGetSourceKey = vi.fn();

vi.mock("@/hooks", () => ({
  readBytesFromSource: (...args: any[]) => mockReadBytesFromSource(...args),
  getSourceKey: (...args: any[]) => mockGetSourceKey(...args),
}));

// Mock preferences
vi.mock("@/features/settings/components/preferences", () => ({
  getPreference: vi.fn(() => 50), // 50MB max preview
}));

vi.mock("./hex/HexLine", () => ({
  HexLine: (props: any) => (
    <div data-testid="hex-line" data-offset={props.line.offset}>
      HexLine
    </div>
  ),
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

// Mock file objects
const mockDiskFile = {
  filename: "evidence.bin",
  path: "/evidence/evidence.bin",
  size: 4096,
  container_type: "raw",
};

const mockContainerEntry = {
  containerPath: "/evidence/image.ad1",
  entryPath: "System32/config/SAM",
  name: "SAM",
  size: 262144,
  isDir: false,
  isVfsEntry: false,
  isArchiveEntry: false,
  isDiskFile: false,
};

const mockSourceAnalysis = {
  sourceRef: { kind: "localFile", path: "/evidence/evidence.bin" },
  sourceId: "/evidence/evidence.bin",
  totalSize: 4096,
  offset: 0,
  bytesAnalyzed: 64,
  magicHex: "25 50 44 46 2D",
  signatures: [
    {
      offset: 0,
      description: "PDF Document",
      mimeType: "application/pdf",
      extensions: ["pdf"],
      category: "document",
      confidence: "high",
      magicHex: "25 50 44 46 2D",
    },
    {
      offset: 128,
      description: "PNG Image",
      mimeType: "image/png",
      extensions: ["png"],
      category: "image",
      confidence: "high",
      magicHex: "89 50 4E 47 0D 0A 1A 0A",
    },
  ],
  entropy: 4.25,
  entropyWindows: [{ offset: 0, length: 64, entropy: 4.25 }],
  histogram: Array(256).fill(0),
  printableBytes: 60,
  nulBytes: 0,
  highBitBytes: 0,
  printableRatio: 0.9375,
  isLikelyText: true,
  asciiPreview: "%PDF-1.7",
};

// Create mock byte data (first 256 bytes with some structure)
function createMockBytes(size: number): number[] {
  const bytes: number[] = [];
  for (let i = 0; i < size; i++) {
    bytes.push(i % 256);
  }
  return bytes;
}

describe("HexViewer", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    mockReadBytesFromSource.mockReset();
    mockGetSourceKey.mockReset();

    mockGetSourceKey.mockReturnValue("test-key");
  });

  describe("Disk file rendering", () => {
    it.each([false, true])("uses the header, not the .bin suffix, to identify embedded disks (boot signature %s)", async (boot) => {
      const entry = { ...mockContainerEntry, name: "exact-64k.bin", entryPath: "docs/exact-64k.bin" };
      mockReadBytesFromSource.mockResolvedValue({ bytes: createMockBytes(512), totalSize: 512 });
      mockInvoke.mockImplementation(async (cmd: string) => {
        if (cmd === "viewer_detect_type_source") return {
          description: "Raw Disk Image", extension: "bin", is_forensic_format: true,
        };
        if (cmd === "viewer_parse_header_source") return {
          format: "Raw Disk Image", fields: [], regions: boot
            ? [{ name: "Boot Signature", start: 510, end: 512, color_class: "region-signature" }]
            : [],
        };
        return undefined;
      });
      const { container, dispose } = renderComponent(() => <HexViewer entry={entry} />);
      try {
        await vi.waitFor(() => expect(container.textContent).toContain(boot ? "Raw Disk Image" : "Binary Data"));
        if (!boot) expect(container.textContent).not.toContain("Raw Disk Image");
        const input = container.querySelector<HTMLInputElement>('input[aria-label="Go to offset"]')!;
        expect(input.placeholder).toContain("0x");
        input.value = "0x14D";
        input.dispatchEvent(new Event("input", { bubbles: true }));
        input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
        expect(container.textContent).toContain("Selection 0x14D");
        const header = container.querySelector(".sticky")!;
        expect(header.classList.contains("top-0")).toBe(true);
        expect(header.parentElement!.classList.contains("p-2")).toBe(false);
      } finally {
        dispose();
      }
    });

    it("loads bytes from disk file", async () => {
      const mockBytes = createMockBytes(256);
      mockReadBytesFromSource.mockResolvedValueOnce({
        bytes: mockBytes,
        totalSize: 4096,
      });

      const { container } = renderComponent(() => (
        <HexViewer file={mockDiskFile} />
      ));
      await tick();

      // Should render hex content (HexLine components or hex data)
      expect(container.innerHTML).toBeTruthy();
      expect(mockReadBytesFromSource).toHaveBeenCalled();
    });

    it("calls readBytesFromSource with correct initial arguments", async () => {
      mockReadBytesFromSource.mockResolvedValueOnce({
        bytes: createMockBytes(64),
        totalSize: 4096,
      });

      renderComponent(() => <HexViewer file={mockDiskFile} />);
      await tick();

      expect(mockReadBytesFromSource).toHaveBeenCalledWith(
        mockDiskFile,
        undefined,
        0,
        65536, // INITIAL_LOAD_SIZE
      );
    });
  });

  describe("Container entry rendering", () => {
    it("loads bytes from container entry", async () => {
      mockReadBytesFromSource.mockResolvedValueOnce({
        bytes: createMockBytes(128),
        totalSize: 262144,
      });

      const { container } = renderComponent(() => (
        <HexViewer entry={mockContainerEntry} />
      ));
      await tick();

      expect(container.innerHTML).toBeTruthy();
      expect(mockReadBytesFromSource).toHaveBeenCalledWith(
        null,
        mockContainerEntry,
        0,
        65536,
      );
    });
  });

  describe("Large source navigation", () => {
    it("keeps a later buffered jump when an older distant read finishes", async () => {
      let jump!: (offset: number) => void;
      let resolveRead!: (data: { bytes: number[]; totalSize: number }) => void;
      const data = { bytes: createMockBytes(64), totalSize: 1024 * 1024 };
      mockReadBytesFromSource
        .mockResolvedValueOnce(data)
        .mockReturnValueOnce(new Promise(resolve => { resolveRead = resolve; }));
      const { container, dispose } = renderComponent(() => (
        <HexViewer file={mockDiskFile} onNavigatorReady={fn => { jump = fn; }} />
      ));
      try {
        await tick();
        const pending = jump(0x20000);
        await jump(16);
        resolveRead(data);
        await pending;
        expect(container.querySelector<HTMLElement>('[data-testid="hex-line"]')?.dataset.offset).toBe("0");
        expect(container.textContent).toContain("Selection 0x10");
      } finally {
        dispose();
      }
    });

    it("loads a bounded window when navigating beyond the backend chunk limit", async () => {
      let navigateTo: ((offset: number, size?: number) => void) | undefined;
      mockReadBytesFromSource
        .mockResolvedValueOnce({
          bytes: createMockBytes(64),
          totalSize: 128 * 1024 * 1024,
        })
        .mockResolvedValueOnce({
          bytes: createMockBytes(32768),
          totalSize: 128 * 1024 * 1024,
        });

      renderComponent(() => (
        <HexViewer
          file={mockDiskFile}
          onNavigatorReady={(navigator) => {
            navigateTo = navigator;
          }}
        />
      ));
      await tick();

      navigateTo?.(32 * 1024 * 1024, 16);
      await tick();

      expect(mockReadBytesFromSource).toHaveBeenLastCalledWith(
        mockDiskFile,
        undefined,
        32 * 1024 * 1024,
        32768,
      );
    });
  });

  describe("Loading and error states", () => {
    it("shows loading state initially", () => {
      mockReadBytesFromSource.mockReturnValue(new Promise(() => {}));

      const { container } = renderComponent(() => (
        <HexViewer file={mockDiskFile} />
      ));

      expect(container.textContent).toContain("Loading");
    });

    it("shows error when reading fails", async () => {
      mockReadBytesFromSource.mockRejectedValueOnce(
        new Error("Cannot read binary data")
      );

      const { container } = renderComponent(() => (
        <HexViewer file={mockDiskFile} />
      ));
      await tick();

      expect(container.textContent).toContain("Cannot read binary data");
    });

    it("ignores stale byte loads after the selected file changes", async () => {
      let resolveSlow: (value: { bytes: number[]; totalSize: number }) => void = () => {};
      const slowRead = new Promise<{ bytes: number[]; totalSize: number }>((resolve) => {
        resolveSlow = resolve;
      });
      const slowFile = {
        ...mockDiskFile,
        path: "/evidence/slow.bin",
        filename: "slow.bin",
      };
      const currentFile = {
        ...mockDiskFile,
        path: "/evidence/current.bin",
        filename: "current.bin",
      };

      mockGetSourceKey.mockImplementation((file) => file?.path ?? "none");
      mockReadBytesFromSource.mockImplementation((file) => {
        if (file?.path === "/evidence/slow.bin") {
          return slowRead;
        }
        if (file?.path === "/evidence/current.bin") {
          return Promise.resolve({
            bytes: createMockBytes(32),
            totalSize: 32,
          });
        }
        return Promise.reject(new Error("Unexpected source"));
      });

      const [file, setFile] = createSignal(slowFile);
      const { container } = renderComponent(() => <HexViewer file={file()} />);
      await tick();

      setFile(currentFile);
      await tick();

      expect(container.querySelectorAll('[data-testid="hex-line"]').length).toBe(2);

      resolveSlow({
        bytes: createMockBytes(128),
        totalSize: 128,
      });
      await tick();

      expect(container.querySelectorAll('[data-testid="hex-line"]').length).toBe(2);
    });
  });

  describe("Metadata callback", () => {
    it("calls onMetadataLoaded when metadata is available", async () => {
      mockReadBytesFromSource.mockResolvedValueOnce({
        bytes: createMockBytes(64),
        totalSize: 4096,
      });
      mockInvoke.mockImplementation(async (cmd: string) => {
        if (cmd === "viewer_analyze_path") return mockSourceAnalysis;
        if (cmd === "viewer_detect_type") {
          return {
            mime_type: "application/pdf",
            description: "PDF Document",
            extension: "pdf",
            is_text: true,
            is_forensic_format: false,
            magic_hex: "25 50 44 46 2D",
          };
        }
        if (cmd === "viewer_parse_header") return {
          format: "PDF Document",
          version: "1.7",
          regions: [],
          fields: [],
        };
        return undefined;
      });

      const onMetadata = vi.fn();

      renderComponent(() => (
        <HexViewer file={mockDiskFile} onMetadataLoaded={onMetadata} />
      ));
      await tick(200);

      expect(mockReadBytesFromSource).toHaveBeenCalled();
      expect(mockInvoke).toHaveBeenCalledWith("viewer_analyze_path", {
        path: mockDiskFile.path,
        options: { offset: 0, length: 65536, entropyWindowBytes: 4096 },
      });
      expect(onMetadata).toHaveBeenCalled();
      const lastMetadataCall = onMetadata.mock.calls[onMetadata.mock.calls.length - 1];
      expect(lastMetadataCall?.[0].fields).toEqual(
        expect.arrayContaining([
          expect.objectContaining({ key: "Entropy", value: "4.250 bits/byte" }),
          expect.objectContaining({ key: "Magic Bytes", value: "25 50 44 46 2D" }),
          expect.objectContaining({
            key: "Embedded Signatures",
            value: "PNG Image @ 0x80",
          }),
        ]),
      );
      expect(lastMetadataCall?.[0].regions).toEqual(
        expect.arrayContaining([
          expect.objectContaining({
            start: 128,
            end: 136,
            name: "Embedded Signature 1",
            description: "PNG Image (image/png) at 0x80",
          }),
        ]),
      );
    });

    it("analyzes container entries through source-aware viewer command", async () => {
      mockReadBytesFromSource.mockResolvedValueOnce({
        bytes: createMockBytes(64),
        totalSize: 262144,
      });
      mockInvoke.mockImplementation(async (cmd: string) => {
        if (cmd === "viewer_analyze_source") return {
          ...mockSourceAnalysis,
          sourceRef: {
            kind: "containerEntry",
            containerPath: mockContainerEntry.containerPath,
            entryPath: mockContainerEntry.entryPath,
            containerType: "ad1",
          },
          sourceId: "ad1:/evidence/image.ad1:System32/config/SAM",
          totalSize: mockContainerEntry.size,
        };
        return undefined;
      });

      const onMetadata = vi.fn();
      renderComponent(() => (
        <HexViewer entry={mockContainerEntry} onMetadataLoaded={onMetadata} />
      ));
      await tick(200);

      expect(mockInvoke).toHaveBeenCalledWith("viewer_analyze_source", {
        source: {
          containerPath: mockContainerEntry.containerPath,
          entryPath: mockContainerEntry.entryPath,
          containerType: "ad1",
          size: mockContainerEntry.size,
        },
        options: { offset: 0, length: 65536, entropyWindowBytes: 4096 },
      });
      expect(onMetadata).toHaveBeenCalledWith(
        expect.objectContaining({
          format: "PDF Document",
        }),
      );
    });

    it("persists disk-file source analysis when project DB is open", async () => {
      mockReadBytesFromSource.mockResolvedValueOnce({
        bytes: createMockBytes(64),
        totalSize: 4096,
      });
      mockInvoke.mockImplementation(async (cmd: string) => {
        if (cmd === "project_db_is_open") return true;
        if (cmd === "project_db_analyze_source_and_insert") {
          return {
            analysis: mockSourceAnalysis,
            record: {
              id: "analysis-1",
              sourceId: mockSourceAnalysis.sourceId,
              sourceRefJson: JSON.stringify(mockSourceAnalysis.sourceRef),
            },
          };
        }
        return undefined;
      });

      renderComponent(() => <HexViewer file={mockDiskFile} />);
      await tick(200);

      expect(mockInvoke).toHaveBeenCalledWith("project_db_analyze_source_and_insert", {
        request: {
          source: {
            path: mockDiskFile.path,
            containerType: "disk",
            size: mockDiskFile.size,
          },
          options: { offset: 0, length: 65536, entropyWindowBytes: 4096 },
          evidenceFile: {
            id: mockDiskFile.path,
            path: mockDiskFile.path,
            filename: mockDiskFile.filename,
            containerType: mockDiskFile.container_type,
            totalSize: mockDiskFile.size,
            segmentCount: 1,
            discoveredAt: expect.any(String),
            created: null,
            modified: null,
          },
          analyzer: "hex-viewer",
        },
      });
      expect(mockInvoke).not.toHaveBeenCalledWith("viewer_analyze_path", expect.anything());
    });

    it("falls back to transient source analysis when persistence is unavailable", async () => {
      mockReadBytesFromSource.mockResolvedValueOnce({
        bytes: createMockBytes(64),
        totalSize: mockContainerEntry.size,
      });
      mockInvoke.mockImplementation(async (cmd: string) => {
        if (cmd === "project_db_is_open") return true;
        if (cmd === "project_db_analyze_source_and_insert") {
          throw new Error("No project DB open");
        }
        if (cmd === "viewer_analyze_source") return mockSourceAnalysis;
        return undefined;
      });

      renderComponent(() => <HexViewer entry={mockContainerEntry} />);
      await tick(200);

      expect(mockInvoke).toHaveBeenCalledWith("project_db_analyze_source_and_insert", {
        request: expect.objectContaining({
          source: {
            containerPath: mockContainerEntry.containerPath,
            entryPath: mockContainerEntry.entryPath,
            containerType: "ad1",
            size: mockContainerEntry.size,
          },
          analyzer: "hex-viewer",
        }),
      });
      expect(mockInvoke).toHaveBeenCalledWith("viewer_analyze_source", {
        source: {
          containerPath: mockContainerEntry.containerPath,
          entryPath: mockContainerEntry.entryPath,
          containerType: "ad1",
          size: mockContainerEntry.size,
        },
        options: { offset: 0, length: 65536, entropyWindowBytes: 4096 },
      });
    });

    it("analyzes nested archive paths through source-aware viewer command", async () => {
      const nestedEntry = {
        ...mockContainerEntry,
        isArchiveEntry: true,
        entryPath: "inner.zip::nested.txt",
        containerType: "zip",
      };
      mockReadBytesFromSource.mockResolvedValueOnce({
        bytes: createMockBytes(64),
        totalSize: nestedEntry.size,
      });
      mockInvoke.mockImplementation(async (cmd: string) => {
        if (cmd === "viewer_analyze_source") return {
          ...mockSourceAnalysis,
          sourceRef: {
            kind: "nestedContainerEntry",
            containerPath: nestedEntry.containerPath,
            nestedContainerPath: "inner.zip",
            entryPath: "nested.txt",
            containerType: "ad1",
          },
        };
        return undefined;
      });

      renderComponent(() => <HexViewer entry={nestedEntry} />);
      await tick(200);

      expect(mockInvoke).toHaveBeenCalledWith("viewer_analyze_source", {
        source: expect.objectContaining({
          containerPath: nestedEntry.containerPath,
          nestedArchivePath: "inner.zip",
          entryPath: "nested.txt",
          containerType: "ad1",
          size: nestedEntry.size,
        }),
        options: { offset: 0, length: 65536, entropyWindowBytes: 4096 },
      });
    });
  });

  describe("Edge cases", () => {
    it("handles empty file (zero bytes)", async () => {
      mockReadBytesFromSource.mockResolvedValueOnce({
        bytes: [],
        totalSize: 0,
      });

      const { container } = renderComponent(() => (
        <HexViewer file={mockDiskFile} />
      ));
      await tick();

      // Should render without crashing
      expect(container.innerHTML).toBeTruthy();
    });

    it("renders without file or entry (no data)", () => {
      const { container } = renderComponent(() => <HexViewer />);

      // Should render empty state without crashing
      expect(container.innerHTML).toBeTruthy();
    });
  });
});

import { ViewerMemory,ViewerContext } from "@/features/workspace/components/investigation/viewerMemory";
it("reopens a distant Hex jump even when the new window never scrolled", async () => {
  const memory = new ViewerMemory(vi.fn());
  mockGetSourceKey.mockReturnValue("distant");
  mockReadBytesFromSource.mockReset().mockImplementation(async (_file, _entry, _offset, size) =>
    ({ bytes: createMockBytes(size), totalSize: mockContainerEntry.size }),
  );
  let jump!: (offset: number) => void;
  const open = (state: ViewerMemory) => renderComponent(() => (
    <ViewerContext.Provider value={state}>
      <HexViewer entry={mockContainerEntry} onNavigatorReady={fn => { jump = fn; }} />
    </ViewerContext.Provider>
  ));
  const first = open(memory);
  const firstLine = (container: HTMLElement) =>
    container.querySelector<HTMLElement>('[data-testid="hex-line"]')?.dataset.offset;
  try {
    await vi.waitFor(() => expect(firstLine(first.container)).toBe("0"));
    await jump(0x2000d);
    expect(firstLine(first.container)).toBe(String(0x20000));
    expect(memory.get("hex:distant")).toEqual({ offset: 0x2000d, size: 4, firstByte: 0x20000 });
  } finally {
    first.dispose();
  }
  const restored = new ViewerMemory(vi.fn());
  restored.restore(JSON.parse(JSON.stringify(memory.snapshot())));
  const second = open(restored);
  try {
    await vi.waitFor(() => expect(firstLine(second.container)).toBe(String(0x20000)));
    expect(second.container.textContent).toContain("0x2000D");
    expect(second.container.textContent).toContain("0x20010");
  } finally {
    second.dispose();
  }
});
it("restores an exact byte range and limits rendered lines for a large window",async()=>{
 const memory=new ViewerMemory(vi.fn());
 mockGetSourceKey.mockReturnValue("large");
 mockReadBytesFromSource.mockResolvedValue({bytes:createMockBytes(65536),totalSize:65536});
 memory.restore([["hex:large",{firstByte:320,offset:333,size:17}]]);
 const {container,dispose}=renderComponent(()=><ViewerContext.Provider value={memory}><HexViewer file={mockDiskFile}/></ViewerContext.Provider>);
 try {
   await vi.waitFor(()=>expect(container.textContent).toContain("0x14D"));
   expect(container.textContent).toContain("0x15D");
   expect(container.querySelectorAll('[data-testid="hex-line"]').length).toBeLessThan(100);
 }finally{dispose();}
});
