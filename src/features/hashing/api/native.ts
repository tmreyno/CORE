import type {
  ProjectDbHashRecord,
  ProjectDbVerificationRecord,
  HashSourceInput,
  ProjectDbHashSourceRequest,
} from "@/api/contracts";
import { invoke } from "@/infrastructure/tauri/invoke";

export function ad1HashSegments({ algorithm, inputPath }: { algorithm: string; inputPath: string }) {
  return invoke<string>("ad1_hash_segments", { algorithm, inputPath });
}

export function batchHashWithLimits<T>({
  algorithm,
  concurrencyOverrides,
  files,
}: {
  algorithm: string;
  concurrencyOverrides: Record<string, number> | null | undefined;
  files: unknown[];
}) {
  return invoke<T>("batch_hash", { algorithm, concurrencyOverrides, files });
}

export function e01V3Verify({ algorithm, inputPath }: { algorithm: string; inputPath: string }) {
  return invoke<string>("e01_v3_verify", { algorithm, inputPath });
}

export function ewfInfo<T>({ path }: { path: string }) {
  return invoke<T>("ewf_info", { path });
}

export function hashQueueStop<T>() {
  return invoke<T>("hash_queue_stop");
}

export function hashSource<T>({ algorithm, source }: { algorithm: string; source: HashSourceInput }) {
  return invoke<T>("hash_source", { algorithm, source });
}

export function projectDbHashSourceAndInsert<T>({ request }: { request: ProjectDbHashSourceRequest }) {
  return invoke<T>("project_db_hash_source_and_insert", { request });
}

export function projectDbInsertHash<T>({ hash }: { hash: ProjectDbHashRecord }) {
  return invoke<T>("project_db_insert_hash", { hash });
}

export function projectDbInsertVerification<T>({ v }: { v: ProjectDbVerificationRecord }) {
  return invoke<T>("project_db_insert_verification", { v });
}

export function projectDbIsOpen() {
  return invoke<boolean>("project_db_is_open");
}

export function rawVerify({ algorithm, inputPath }: { algorithm: string; inputPath: string }) {
  return invoke<string>("raw_verify", { algorithm, inputPath });
}

export function ufedInfo<T>({ path }: { path: string }) {
  return invoke<T>("ufed_info", { path });
}

export function controlQueue(action: "pause" | "resume" | "stop") {
  return invoke("hash_queue_" + action);
}
