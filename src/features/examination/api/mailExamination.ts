import { invoke } from "@/infrastructure/tauri/invoke";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree/types";

export interface MailFolder {
  id: number;
  parent: number | null;
  name: string;
}

export interface MailAttachment {
  name: string;
  mime: string;
  size: number | null;
  /** UTF-8 text only. Never interpret as HTML or as a file path. */
  preview: string | null;
}

export interface MailMessage {
  id: string;
  folder: number | null;
  subject: string;
  sender: string;
  to: string;
  cc: string;
  bcc: string;
  sent: string | null;
  received: string | null;
  body: string;
  attachments: MailAttachment[];
  incompleteAttachments: boolean;
  truncated: boolean;
}

export interface MailExamination {
  folders: MailFolder[];
  messages: MailMessage[];
  skipped: number;
  truncated: boolean;
}

export function examineMail(entry: SelectedEntry): Promise<MailExamination> {
  return invoke("examine_mail", {
    containerPath: entry.containerPath,
    entryPath: entry.entryPath,
    dataAddr: entry.dataAddr ?? null,
    size: entry.size,
  });
}
