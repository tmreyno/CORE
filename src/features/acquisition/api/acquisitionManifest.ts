import { invoke } from "@/infrastructure/tauri/invoke";

export interface AcquisitionManifest {
  path: string;
  sha256: string;
  acquisitionId: string;
  segmentCount: number;
  readback: "verified" | "skipped" | "compromised";
}

export function requireManifest(receipt: AcquisitionManifest | undefined, verified: boolean) {
  if (!receipt?.path || !receipt.acquisitionId || !/^[a-f0-9]{64}$/i.test(receipt.sha256) ||
      !Number.isSafeInteger(receipt.segmentCount) || receipt.segmentCount < 1 ||
      receipt.readback !== (verified ? "verified" : "skipped")) {
    throw new Error("Acquisition manifest missing or inconsistent. Preserve the output as unverified.");
  }
  return receipt;
}

export async function recheckManifest(path: string, expectedSha256 = "") {
  const receipt = await invoke<AcquisitionManifest>("recheck_acquisition_manifest", { path, expectedSha256 });
  requireManifest(receipt, true);
  if (expectedSha256 && receipt.sha256.toLowerCase() !== expectedSha256.toLowerCase()) {
    throw new Error("Manifest digest differs from the trusted record.");
  }
  return receipt;
}
