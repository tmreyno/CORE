import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show } from "solid-js";
import { examineMail, type MailExamination, type MailMessage } from "../api/mailExamination";
import { formatBytes } from "@/utils";
import {
  HiOutlineBookmark, HiOutlineChevronDown, HiOutlineChevronRight, HiOutlineClock,
  HiOutlineFolder, HiOutlineFolderOpen, HiOutlineFunnel, HiOutlinePaperClip, HiOutlineXMark,
} from "@/shared/components/icons";
import type { ExaminationProps } from "./types";
import { formatMailDate, initialMailText, messageDate, messageFinding, organizeMail, type MailRow } from "./mailReview";
import "./MailExaminer.css";

const PAGE_SIZE = 50;

function Highlight(props: { text: string; query: string }) {
  // Treat all message data and the search term as text, including markup.
  const highlighted = createMemo(() => {
    const term = props.query.trim();
    const text = props.text;
    if (!term) return text;
    const escaped = term.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const pattern = new RegExp(escaped, "giu");
    let offset = 0;
    const parts = [];
    for (const match of text.matchAll(pattern)) {
      const start = match.index ?? 0;
      parts.push(text.slice(offset, start), <mark class="rounded-sm bg-accent/25 text-txt">{match[0]}</mark>);
      offset = start + match[0].length;
      if (parts.length >= 200) break;
    }
    parts.push(text.slice(offset));
    return parts;
  });
  return <>{highlighted()}</>;
}

function MailReader(props: { row: MailRow; query: string; actions: ExaminationProps }) {
  const m = props.row.message;
  const addresses = [["From", m.sender], ["To", m.to], ["Cc", m.cc], ["Bcc", m.bcc]];
  const dates = [["Sent", m.sent], ["Received", m.received]] as const;
  return (
    <article class="min-w-0 overflow-auto bg-bg select-text" aria-label="Message details">
      <header class="border-b border-border px-3 py-2 space-y-2">
        <div class="flex flex-wrap items-start justify-between gap-2">
          <h3 class="mail-body min-w-0 flex-1 text-base font-semibold">
            <Highlight text={m.subject || "(No subject)"} query={props.query} />
          </h3>
          <div class="flex flex-wrap items-center gap-1">
            <button type="button" class="btn-sm-primary" onClick={() => props.actions.onBookmark(messageFinding(props.row))}>
              <HiOutlineBookmark class="h-4 w-4" /> Bookmark message
            </button>
            <Show when={props.actions.onTimeline && messageDate(m)}>
              <button type="button" class="btn-sm" onClick={() => props.actions.onTimeline?.(messageFinding(props.row))}>
                <HiOutlineClock class="h-4 w-4" /> Add to timeline
              </button>
            </Show>
          </div>
        </div>
        <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs">
          <For each={addresses.filter(([, value]) => value)}>
            {([label, value]) => <>
              <dt class="text-txt-muted">{label}</dt>
              <dd class="mail-body min-w-0"><Highlight text={value} query={props.query} /></dd>
            </>}
          </For>
          <For each={dates}>
            {([label, date]) => <Show when={date}>
              {(stamp) => <>
                <dt class="text-txt-muted">{label}</dt>
                <dd class="mail-body min-w-0"><time dateTime={stamp()} title={stamp()}>{formatMailDate(stamp())}</time></dd>
              </>}
            </Show>}
          </For>
          <Show when={props.row.path}>
            <dt class="text-txt-muted">Folder</dt><dd class="mail-body min-w-0">{props.row.path}</dd>
          </Show>
          <dt class="text-txt-muted">Record</dt><dd class="font-mono">{m.id}</dd>
        </dl>
      </header>
      <Show when={m.attachments.length > 0 || m.incompleteAttachments}>
        <section class="border-b border-border p-3 space-y-1.5 bg-bg-panel">
          <h4 class="flex items-center gap-1 font-medium">
            <HiOutlinePaperClip class="h-4 w-4" /> Attachments ({m.attachments.length})
          </h4>
          <For each={m.attachments}>
            {(att) => <div class="mail-body text-xs">
              <Highlight text={att.name || "(Unnamed attachment)"} query={props.query} />
              <span class="text-txt-muted">
                {att.mime && ` · ${att.mime}`}{att.size != null && ` · ${formatBytes(att.size)}`}
              </span>
              <Show when={att.preview}>
                <details class="mt-1">
                  <summary class="cursor-pointer text-accent">Preview text</summary>
                  <pre class="mail-body max-h-48 overflow-y-auto p-2 mt-1 bg-bg border border-border">{att.preview}</pre>
                </details>
              </Show>
            </div>}
          </For>
          <Show when={m.incompleteAttachments}><p class="text-warning">Some attachment records could not be read.</p></Show>
        </section>
      </Show>
      <div class="px-3 py-3 text-sm leading-relaxed">
        <Show when={m.body} fallback={<p class="text-txt-muted">No readable message body. Check the original for other formats.</p>}>
          <div class="mail-body"><Highlight text={m.body} query={props.query} /></div>
        </Show>
        <Show when={m.truncated}><p class="text-warning mt-2">Some message text was shortened for review.</p></Show>
      </div>
    </article>
  );
}

function Mailbox(props: { mail: MailExamination; actions: ExaminationProps }) {
  const organized = createMemo(() => organizeMail(props.mail));
  const [folder, setFolder] = createSignal<number | null>(null);
  const [foldersOpen, setFoldersOpen] = createSignal(false);
  const [emptyFolders, setEmptyFolders] = createSignal(false);
  const [closed, setClosed] = createSignal(new Set<number>());
  const [filtersOpen, setFiltersOpen] = createSignal(false);
  const [sender, setSender] = createSignal("");
  const [recipient, setRecipient] = createSignal("");
  const [attachmentsOnly, setAttachmentsOnly] = createSignal(false);
  const [query, setQuery] = createSignal("");
  const [order, setOrder] = createSignal("new");
  const [selection, setSelection] = createSignal<string>();
  const [missing, setMissing] = createSignal(false);
  let columns!: HTMLDivElement;
  let list!: HTMLDivElement;
  const compact = () => columns.clientWidth <= 790;
  const multiple = () => props.mail.messages.length > 1 || props.mail.folders.length > 0;
  const showFolders = () => props.mail.folders.length > 0;
  const activeFolder = () => organized().tree.find((item) => item.id === folder())?.name;
  const advanced = () => [sender().trim(), recipient().trim(), attachmentsOnly()].filter(Boolean).length;
  const narrowed = () => folder() != null || !!query() || advanced() > 0;
  const available = createMemo(() => {
    const term = query().toLowerCase().trim();
    const from = sender().toLowerCase().trim();
    const to = recipient().toLowerCase().trim();
    const folderId = folder();
    const result = organized().rows.filter((row) => {
      const m = row.message;
      return (folderId == null || row.folders.includes(folderId))
        && (!from || m.sender.toLowerCase().includes(from))
        && (!to || [m.to, m.cc, m.bcc].some((s) => s.toLowerCase().includes(to)))
        && (!attachmentsOnly() || m.attachments.length > 0 || m.incompleteAttachments)
        && (!term || row.text.includes(term));
    });
    if (order() !== "store") {
      const sign = order() === "new" ? -1 : 1;
      result.sort((a, b) => Number.isNaN(a.date) || Number.isNaN(b.date)
        ? Number(Number.isNaN(a.date)) - Number(Number.isNaN(b.date))
        : sign * (a.date - b.date));
    }
    return result;
  });
  const index = createMemo(() => Math.max(0, available().findIndex(({ message }) => message.id === selection())));
  const selected = () => missing() ? undefined : available()[index()];
  const offset = createMemo(() => Math.floor(index() / PAGE_SIZE) * PAGE_SIZE);
  const visible = createMemo(() => available().slice(offset(), offset() + PAGE_SIZE));

  function choose(message?: MailMessage) {
    setMissing(false);
    setSelection(message?.id);
  }

  function changeFolder(id: number | null) {
    setFolder(id);
    choose();
    if (compact()) setFoldersOpen(false);
  }

  function reset() {
    setSender("");
    setRecipient("");
    setAttachmentsOnly(false);
    setQuery("");
    changeFolder(null);
  }

  onMount(() => setFoldersOpen(showFolders() && !compact()));
  createEffect(on([() => props.actions.initialId, () => props.actions.query], ([id, text]) => {
    reset();
    if (id) {
      const row = organized().rows.find((item) => item.message.id === id);
      if (row) choose(row.message);
      else setMissing(true);
    } else {
      const literal = initialMailText(text);
      if (multiple() || organized().rows[0]?.text.includes(literal.toLowerCase())) setQuery(literal);
    }
  }));
  createEffect(on(visible, () => {
    if (list) list.scrollTop = 0;
  }));
  createEffect(on([selection, visible], () => {
    if (!selection() || !list) return;
    queueMicrotask(() => list?.querySelector('[aria-pressed="true"]')?.scrollIntoView?.({ block: "nearest" }));
  }));

  return (
    <div class="flex flex-col min-h-0 h-full text-xs">
      <Show when={multiple()}>
        <div class="flex flex-wrap gap-1.5 items-center border-b border-border p-2 bg-bg-panel">
          <Show when={showFolders()}>
            <button type="button" class="btn-sm max-w-full" aria-expanded={foldersOpen()} aria-label="Folders"
              onClick={() => setFoldersOpen((v) => !v)}>
              <HiOutlineFolderOpen class="h-4 w-4 shrink-0" />
              <span class="truncate">{activeFolder() || "Folders"}</span>
            </button>
          </Show>
          <input type="search" class="input-inline min-w-32 text-xs" placeholder="Find in messages"
            aria-label="Find in messages" maxLength={256} value={query()}
            onInput={(e) => { setQuery(e.currentTarget.value); choose(); }} />
          <button type="button" class="btn-sm" aria-expanded={filtersOpen()} onClick={() => setFiltersOpen((v) => !v)}>
            <HiOutlineFunnel class="h-4 w-4" /> Filters{advanced() ? ` (${advanced()})` : ""}
          </button>
          <Show when={narrowed()}><button type="button" class="btn-text text-xs" onClick={reset}>Clear all</button></Show>
        </div>
        <Show when={filtersOpen()}>
          <div class="flex flex-wrap items-center gap-2 px-2 py-1.5 border-b border-border">
            <input class="input-inline min-w-28 text-xs" type="search" aria-label="Sender" placeholder="Sender"
              value={sender()} onInput={(e) => { setSender(e.currentTarget.value); choose(); }} />
            <input class="input-inline min-w-28 text-xs" type="search" aria-label="Recipient" placeholder="To, Cc or Bcc"
              value={recipient()} onInput={(e) => { setRecipient(e.currentTarget.value); choose(); }} />
            <label class="flex gap-1 items-center cursor-pointer">
              <input type="checkbox" checked={attachmentsOnly()}
                onChange={(e) => { setAttachmentsOnly(e.currentTarget.checked); choose(); }} />
              With attachments
            </label>
          </div>
        </Show>
      </Show>
      <Show when={missing()}>
        <div class="px-3 py-2 text-warning border-b border-border" role="alert">
          The saved message is unavailable in this view.{" "}
          <button type="button" class="underline" onClick={reset}>Browse available messages</button>
        </div>
      </Show>
      <Show when={props.mail.truncated || props.mail.skipped > 0}>
        <p class="text-warning px-3 py-2 border-b border-border">
          Partial review. {props.mail.skipped > 0 && `${props.mail.skipped} unreadable message records. `}
          {props.mail.truncated && "A reading limit or an unsupported record prevented a complete review."}
        </p>
      </Show>
      <div class="relative flex flex-1 min-h-0" ref={columns}>
        <Show when={showFolders() && foldersOpen()}>
          <nav aria-label="Mail folders" class="mail-folders bg-bg-panel border-r border-border overflow-y-auto shrink-0">
            <div class="sticky top-0 flex justify-between gap-1 items-center bg-bg-panel px-2 py-1">
              <span class="font-medium">Folders</span>
              <button type="button" class="icon-btn-sm" aria-label="Close folders" onClick={() => setFoldersOpen(false)}>
                <HiOutlineXMark class="h-4 w-4" />
              </button>
            </div>
            <button type="button" class="flex items-center justify-between w-full px-2 py-1.5 hover:bg-bg-hover"
              classList={{ "text-accent bg-accent/10": folder() == null }} aria-pressed={folder() == null}
              onClick={() => changeFolder(null)}>
              All folders <span>{props.mail.messages.length}</span>
            </button>
            <For each={organized().tree.filter((item) => (item.count > 0 || emptyFolders())
              && !item.ancestors.some((parent) => closed().has(parent)))}>
              {(item) => (
                <div class="flex items-center gap-0.5 pr-2 hover:bg-bg-hover"
                  style={{ "padding-left": `${Math.min(item.ancestors.length, 6) * 8 + 3}px` }}
                  classList={{ "text-accent bg-accent/10": folder() === item.id }}>
                  <Show when={item.branch} fallback={<HiOutlineFolder class="h-3.5 w-4 shrink-0 text-txt-muted" />}>
                    <button type="button" aria-label={`Toggle ${item.name}`} aria-expanded={!closed().has(item.id)}
                      onClick={() => setClosed((old) => {
                        const next = new Set(old);
                        if (next.has(item.id)) next.delete(item.id);
                        else next.add(item.id);
                        return next;
                      })}>
                      <Show when={closed().has(item.id)} fallback={<HiOutlineChevronDown class="h-4 w-4" />}>
                        <HiOutlineChevronRight class="h-4 w-4" />
                      </Show>
                    </button>
                  </Show>
                  <button type="button" class="min-w-0 flex-1 flex gap-1 py-1.5 items-center text-left justify-between"
                    aria-label={item.name} title={item.name} aria-pressed={folder() === item.id}
                    onClick={() => changeFolder(item.id)}>
                    <span class="truncate">{item.name}</span><span class="tabular-nums text-txt-muted">{item.count}</span>
                  </button>
                </div>
              )}
            </For>
            <label class="flex items-center gap-1.5 cursor-pointer px-2 py-2 text-txt-muted">
              <input type="checkbox" checked={emptyFolders()} onChange={(e) => setEmptyFolders(e.currentTarget.checked)} />
              Show empty folders
            </label>
          </nav>
        </Show>
        <Show when={available().length} fallback={
          <div class="flex-1 flex flex-col justify-center items-center gap-2 p-4 text-center text-txt-muted">
            <p>{props.mail.messages.length ? "No individual message matches these filters." : "No readable messages were found."}</p>
            <Show when={narrowed()}><button type="button" class="btn-sm" onClick={reset}>Clear filters</button></Show>
          </div>
        }>
          <div class="flex-1 min-w-0 min-h-0" classList={{ "mail-columns": multiple(), "grid grid-rows-1": !multiple() }}>
            <Show when={multiple()}>
              <section class="mail-list min-h-0 flex flex-col border-r border-border bg-bg-panel" aria-label="Messages">
                <div class="px-2 py-1 flex flex-wrap items-center justify-between gap-1 border-b border-border">
                  <span role="status" class="tabular-nums">
                    {available().length} of {props.mail.messages.length}
                  </span>
                  <select aria-label="Sort messages" class="input-xs" value={order()} onChange={(e) => setOrder(e.currentTarget.value)}>
                    <option value="new">Newest first</option>
                    <option value="old">Oldest first</option>
                    <option value="store">Store order</option>
                  </select>
                </div>
                <div class="flex-1 min-h-0 overflow-y-auto" ref={list}>
                  <For each={visible()}>
                    {(row) => (
                      <button type="button" class="w-full min-w-0 text-left px-2.5 py-2 border-b border-border hover:bg-bg-hover"
                        classList={{ "bg-accent/15": selected()?.message.id === row.message.id }}
                        aria-pressed={selected()?.message.id === row.message.id} onClick={() => choose(row.message)}>
                        <div class="flex gap-1 items-center text-txt-muted">
                          <span class="flex-1 truncate">{row.message.sender || "(Unknown sender)"}</span>
                          <Show when={messageDate(row.message)}>{(d) => <span class="text-2xs">{formatMailDate(d(), true)}</span>}</Show>
                        </div>
                        <div class="flex gap-1 items-center">
                          <span class="truncate font-medium">{row.message.subject || "(No subject)"}</span>
                          <Show when={row.message.attachments.length > 0}>
                            <HiOutlinePaperClip class="w-3 h-3 shrink-0" />
                          </Show>
                        </div>
                        <div class="truncate text-txt-muted">{row.message.body.slice(0, 128) || "No readable body"}</div>
                      </button>
                    )}
                  </For>
                </div>
                <Show when={available().length > PAGE_SIZE}>
                  <div class="flex items-center justify-between gap-1 px-1 py-1 border-t border-border">
                    <button type="button" class="btn-sm" disabled={!offset()}
                      onClick={() => choose(available()[offset() - PAGE_SIZE].message)}>Previous</button>
                    <span>{offset() + 1}–{offset() + visible().length}</span>
                    <button type="button" class="btn-sm" disabled={offset() + PAGE_SIZE >= available().length}
                      onClick={() => choose(available()[offset() + PAGE_SIZE].message)}>Next</button>
                  </div>
                </Show>
              </section>
            </Show>
            <Show when={selected()} keyed>
              {(row) => <MailReader row={row} query={query()} actions={props.actions} />}
            </Show>
          </div>
        </Show>
      </div>
      <p class="text-txt-muted text-2xs border-t border-border px-2 py-1">
        Selected fields only. Verify messages and attachments against the original.
      </p>
    </div>
  );
}

export default function MailExaminer(props: ExaminationProps) {
  const [mail, setMail] = createSignal<MailExamination>();
  const [error, setError] = createSignal("");
  const [retry, setRetry] = createSignal(0);
  createEffect(on([() => props.entry.containerPath, () => props.entry.entryPath, () => props.entry.dataAddr,
    () => props.entry.size, retry], () => {
    let active = true;
    onCleanup(() => { active = false; });
    setMail(undefined);
    setError("");
    examineMail(props.entry).then(
      (value) => { if (active) setMail(value); },
      (reason) => { if (active) setError(String(reason) || "Unable to open this mail file."); },
    );
  }));
  return (
    <section class="mail-examiner h-full min-w-0 min-h-0 bg-bg text-txt overflow-hidden" aria-label="Mail examination">
      <Show when={mail()} keyed fallback={
        <div class="p-4 text-sm text-txt-muted">
          <Show when={error()} fallback={<p role="status">Reading messages from the original…</p>}>
            <p role="alert" class="text-warning mb-2">{error()}</p>
            <button type="button" class="btn-sm" onClick={() => setRetry((v) => v + 1)}>Retry</button>
          </Show>
        </div>
      }>
        {(store) => <Mailbox mail={store} actions={props} />}
      </Show>
    </section>
  );
}
