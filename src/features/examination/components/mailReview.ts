import { timelineInstant } from "@/features/timeline/timelineOrder";
import type { MailExamination, MailMessage } from "../api/mailExamination";
import type { ExaminationFinding } from "./types";

export function messageDate(message: MailMessage) {
  return [message.sent, message.received].find((t): t is string => !!t && !!timelineInstant(t));
}

export function formatMailDate(date: string, short = false) {
  const parsed = timelineInstant(date);
  if (!parsed) return date;
  const iso = new Date(parsed.second * 1000).toISOString();
  return short ? iso.slice(0, 10) : iso.slice(0, 19).replace("T", " ") + " UTC";
}

export function folderName(id: number, name?: string) {
  return name || `Folder ${id.toString(16).toUpperCase()}`;
}

export interface MailRow {
  message: MailMessage;
  folders: number[];
  path: string;
  text: string;
  date: number;
}

/** Work from the native parent IDs. Limit depth and break cycles even if an
 * incomplete store links a folder to itself or loses its top-level node. */
export function organizeMail(mail: MailExamination) {
  const folders = new Map(mail.folders.map((folder) => [folder.id, folder]));
  const paths = new Map<number, number[]>();
  const counts = new Map<number, number>();
  for (const message of mail.messages) {
    if (message.folder != null && !folders.has(message.folder)) {
      folders.set(message.folder, { id: message.folder, parent: null, name: "" });
    }
  }
  for (const folder of folders.values()) {
    const path: number[] = [];
    let current: typeof folder | undefined = folder;
    while (current && path.length < 64 && !path.includes(current.id)) {
      path.unshift(current.id);
      current = current.parent == null ? undefined : folders.get(current.parent);
    }
    paths.set(folder.id, path);
  }
  const rows: MailRow[] = mail.messages.map((message) => {
    const ids = message.folder != null ? paths.get(message.folder) ?? [] : [];
    ids.forEach((id) => counts.set(id, (counts.get(id) ?? 0) + 1));
    const path = ids.map((id) => folderName(id, folders.get(id)?.name)).join(" / ");
    const text = [message.subject, message.sender, message.to, message.cc, message.bcc,
      message.body, ...message.attachments.map((att) => att.name)].join("\n").toLowerCase();
    const date = Date.parse(messageDate(message) || "");
    return { message, folders: ids, path, text, date };
  });
  const tree = Array.from(folders.values(), (folder) => {
    const ancestors = (paths.get(folder.id) ?? []).slice(0, -1);
    return {
      id: folder.id,
      name: folderName(folder.id, folder.name),
      count: counts.get(folder.id) ?? 0,
      ancestors,
      branch: false,
    };
  });
  const parents = new Set(tree.flatMap((item) => item.ancestors));
  tree.forEach((item) => { item.branch = parents.has(item.id); });
  // Compare whole paths so a branch is immediately followed by its children.
  tree.sort((a, b) => {
    const left = paths.get(a.id)!;
    const right = paths.get(b.id)!;
    for (let i = 0; i < Math.min(left.length, right.length); i++) {
      if (left[i] !== right[i]) {
        return (counts.get(right[i]) ?? 0) - (counts.get(left[i]) ?? 0)
          || left[i] - right[i];
      }
    }
    return left.length - right.length;
  });
  return { rows, tree };
}

export function messageFinding(row: MailRow): ExaminationFinding {
  const m = row.message;
  return {
    kind: "message",
    id: m.id,
    title: m.subject || "(No subject)",
    timestamp: messageDate(m) || undefined,
    description: [
      row.path, `Message ${m.id}`,
      m.sender && `From ${m.sender}`,
      m.to && `To ${m.to}`,
      m.cc && `Cc ${m.cc}`,
      m.bcc && `Bcc ${m.bcc}`,
      m.sent && `Sent ${m.sent}`,
      m.received && `Received ${m.received}`,
      ...m.attachments.map((a) => `Attachment ${a.name || "(unnamed)"}`),
      m.body && m.body.slice(0, 480) + (m.body.length > 480 || m.truncated ? "…" : ""),
    ].filter(Boolean).join("\n"),
  };
}

export function initialMailText(query?: string) {
  const text = query?.trim().replace(/^content:/i, "").trim() || "";
  if (text === "*" || /^(coverage|extension|filename|category|artifact):/i.test(text)) return "";
  return text.replace(/^"(.+)"$/, "$1");
}
