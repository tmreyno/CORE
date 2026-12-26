// Keep the Tauri signature, channels, errors and promise identity intact.
// An invocation may start a destructive or non-idempotent job. Never auto-retry.
export { invoke } from "@tauri-apps/api/core";
