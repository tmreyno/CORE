import { beforeEach, describe, expect, it, vi } from "vitest";
import { mockInvoke } from "../../__tests__/setup";

const mockGetDocument = vi.fn();

vi.mock("pdfjs-dist", () => ({
  getDocument: (...args: any[]) => mockGetDocument(...args),
  PDFDataRangeTransport: class {
    onDataRange = vi.fn();
  },
}));

import { loadPdfDocument } from "./pdfHelpers";

describe("pdfHelpers", () => {
  beforeEach(() => {
    mockGetDocument.mockReset();
    mockGetDocument.mockReturnValue({
      promise: Promise.resolve({ numPages: 1 }),
    });
  });

  it("loads PDFs through bounded range chunks", async () => {
    mockInvoke
      .mockResolvedValueOnce({
        path: "/evidence/report.pdf",
        size: 5,
        maxInlineBytes: 100,
        supportsRangeReads: true,
      })
      .mockResolvedValueOnce({
        offset: 0,
        bytesRead: 5,
        totalSize: 5,
        eof: true,
        data: "aGVsbG8=",
      });

    await expect(loadPdfDocument("/evidence/report.pdf")).resolves.toMatchObject({
      numPages: 1,
    });

    expect(mockInvoke).toHaveBeenCalledWith("viewer_get_binary_info", {
      path: "/evidence/report.pdf",
    });
    expect(mockInvoke).toHaveBeenCalledWith("viewer_read_binary_base64_chunk", {
      path: "/evidence/report.pdf",
      offset: 0,
      size: 5,
    });
    expect(mockGetDocument).toHaveBeenCalledWith({
      data: new Uint8Array([104, 101, 108, 108, 111]),
    });
  });

  it("rejects oversized local PDFs before allocating the byte buffer", async () => {
    mockInvoke.mockResolvedValueOnce({
      path: "/evidence/huge.pdf",
      size: 101 * 1024 * 1024,
      maxInlineBytes: 100 * 1024 * 1024,
      supportsRangeReads: true,
    });

    await expect(loadPdfDocument("/evidence/huge.pdf")).rejects.toThrow(
      "PDF is too large for inline preview",
    );

    expect(mockInvoke).toHaveBeenCalledWith("viewer_get_binary_info", {
      path: "/evidence/huge.pdf",
    });
    expect(mockInvoke).not.toHaveBeenCalledWith(
      "viewer_read_binary_base64_chunk",
      expect.anything(),
    );
    expect(mockGetDocument).not.toHaveBeenCalled();
  });

  it("retains the inline limit for nested source PDFs", async () => {
    const source = {
      containerPath: "/evidence/image.ad1",
      entryPath: "docs/huge.pdf",
      nestedArchivePath: "nested.zip",
      containerType: "ad1",
    };
    mockInvoke.mockResolvedValueOnce({
      path: "ad1:/evidence/image.ad1:docs/huge.pdf",
      size: 101 * 1024 * 1024,
      maxInlineBytes: 100 * 1024 * 1024,
      supportsRangeReads: true,
    });

    await expect(loadPdfDocument("/evidence/huge.pdf", source)).rejects.toThrow(
      "PDF is too large for inline preview",
    );

    expect(mockInvoke).toHaveBeenCalledWith("viewer_get_binary_info_source", {
      source,
    });
    expect(mockInvoke).not.toHaveBeenCalledWith(
      "viewer_read_binary_source_base64_chunk",
      expect.anything(),
    );
    expect(mockGetDocument).not.toHaveBeenCalled();
  });
  const mib = 1024 * 1024;
  const length = 101 * mib;
  const source = { containerPath: "image.ad1", entryPath: "report.pdf", containerType: "ad1" };
  const info = { size: length, maxInlineBytes: 100 * mib, supportsRangeReads: true };

  it.each(["ad1", "raw", "e01"])("requests only demanded %s ranges and handles grouped reads", async (containerType) => {
    const input = { ...source, containerType };
    mockInvoke.mockResolvedValueOnce(info);
    const job = loadPdfDocument("report.pdf", input);
    await job;
    expect(job.isRanged()).toBe(true);
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    const options = mockGetDocument.mock.calls[0][0];
    expect(options).toMatchObject({ disableStream: true, disableAutoFetch: true, length });
    expect(options.data).toBeUndefined();
    const begin = length - mib - 2;
    mockInvoke.mockResolvedValueOnce({
      offset: begin, bytesRead: mib, totalSize: length, eof: false, data: btoa("x".repeat(mib)),
    }).mockResolvedValueOnce({
      offset: length - 2, bytesRead: 2, totalSize: length, eof: true, data: btoa("yz"),
    });
    options.range.requestDataRange(begin, length);
    await vi.waitFor(() => expect(options.range.onDataRange).toHaveBeenCalledOnce());
    expect(mockInvoke).toHaveBeenCalledWith("viewer_read_binary_source_base64_chunk", {
      source: input, offset: begin, size: mib,
    });
    expect(mockInvoke).toHaveBeenLastCalledWith("viewer_read_binary_source_base64_chunk", {
      source: input, offset: length - 2, size: 2,
    });
    const [offset, result] = options.range.onDataRange.mock.calls[0];
    expect(offset).toBe(begin);
    expect(result.length).toBe(mib + 2);
    expect(Array.from(result.slice(-3))).toEqual([120, 121, 122]);
  });

  it("fails a pending load on a source error and terminates the task", async () => {
    const destroy = vi.fn().mockResolvedValue(undefined);
    mockGetDocument.mockReturnValue({ promise: new Promise(() => {}), destroy });
    mockInvoke.mockResolvedValueOnce(info).mockRejectedValueOnce("Damaged segment");
    const job = loadPdfDocument("report.pdf", source);
    await vi.waitFor(() => expect(mockGetDocument).toHaveBeenCalledOnce());
    mockGetDocument.mock.calls[0][0].range.requestDataRange(0, 500);
    await expect(job).rejects.toThrow("Damaged segment");
    expect(destroy).toHaveBeenCalledOnce();
  });

  it("reports a changed source size during later navigation", async () => {
    const destroy = vi.fn().mockResolvedValue(undefined);
    mockGetDocument.mockReturnValue({ promise: Promise.resolve({ numPages: 2 }), destroy });
    mockInvoke.mockResolvedValueOnce(info).mockResolvedValueOnce({
      offset: 10, bytesRead: 1, totalSize: length - 1, eof: false, data: "AA==",
    });
    const job = loadPdfDocument("report.pdf", source);
    const onError = vi.fn();
    job.onRangeError(onError);
    await job;
    const range = mockGetDocument.mock.calls[0][0].range;
    range.requestDataRange(10, 11);
    await vi.waitFor(() => expect(onError).toHaveBeenCalledOnce());
    expect(onError.mock.calls[0][0].message).toContain("byte 10");
    expect(range.onDataRange).not.toHaveBeenCalled();
    expect(destroy).toHaveBeenCalledOnce();
  });

  it("cancels queued reads when leaving a document", async () => {
    const destroy = vi.fn().mockResolvedValue(undefined);
    mockGetDocument.mockReturnValue({ promise: Promise.resolve({ numPages: 2 }), destroy });
    mockInvoke.mockResolvedValueOnce(info);
    const job = loadPdfDocument("report.pdf", source);
    await job;
    const range = mockGetDocument.mock.calls[0][0].range;
    job.cancel();
    range.requestDataRange(0, 1);
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(destroy).toHaveBeenCalledOnce();
  });

  it("rejects images beyond the worker limit before issuing reads", async () => {
    mockInvoke.mockResolvedValueOnce({ ...info, size: 1024 * mib + 1 });
    await expect(loadPdfDocument("report.pdf", source)).rejects.toThrow("1 GiB");
    expect(mockGetDocument).not.toHaveBeenCalled();
  });
});
