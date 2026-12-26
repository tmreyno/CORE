import { describe, expect, it } from "vitest";
import { render } from "solid-js/web";
import { formatFiletime, NtfsDetails } from "./NtfsDetails";

describe("NTFS file information", () => {
  it("retains hundred-nanosecond ticks on both sides of the Unix epoch", () => {
    expect(formatFiletime("116444736000000001")).toBe("1970-01-01 00:00:00.0000001 UTC");
    expect(formatFiletime("116444735999999999")).toBe("1969-12-31 23:59:59.9999999 UTC");
    expect(formatFiletime("0")).toBe("Unset");
    expect(formatFiletime("-1")).toBe("Invalid FILETIME");
    expect(formatFiletime("18446744073709551615")).toBe("Invalid FILETIME");
  });

  it("keeps the selected name's timestamps distinct and shows named streams", () => {
    const other = { modified: "0", accessed: "0", changed: "0" };
    const container = document.createElement("div");
    const dispose = render(() => <NtfsDetails value={{
      record: 42, sequence: 3, referenceCount: 2, namespace: 2, reparsePoint: true,
      standardInformation: { ...other, created: "116444736000000001" },
      fileName: { ...other, created: "116444736000000002" },
      streams: [{ name: "test", size: 5, resident: true, allocatedBytes: null }],
    }} />, container);
    expect(container.textContent).toMatch(/\$STANDARD_INFORMATION.*0000001 UTC.*\$FILE_NAME.*0000002 UTC/s);
    expect(container.textContent).toContain(":test:$DATA");
    expect(container.textContent).toContain("Inside MFT record");
    expect(container.textContent).toContain("DOS");
    dispose();
  });
});
