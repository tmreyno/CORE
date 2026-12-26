import { createEffect, createMemo, createSignal, createUniqueId, For, onCleanup, Show } from "solid-js";
import { examineArtifact, type ArtifactRecord, type ArtifactView } from "../api/artifactExamination";
import { HiOutlineBookmark, HiOutlineChevronLeft, HiOutlineChevronRight, HiOutlineClock, HiOutlineMagnifyingGlass } from "@/shared/components/icons";
import { artifactFinding, filterText, timestampIndex, visibleRecords, type RecordOrder } from "./artifactReview";
import type { ExaminationProps } from "./types";

const PAGE_SIZE = 50;
const control = "min-w-0 rounded border border-border bg-bg-secondary px-2 py-1.5 text-xs text-txt";
const utc = (value: string) => value.replace("T", " ").replace(/Z$/, " UTC");

function marked(value:string, filter:string) {
  const term=filter.trim();
  if(!term) return value;
  const at=value.toLowerCase().indexOf(term.toLowerCase());
  if(at<0) return value;
  return <>{value.slice(0,at)}<mark>{value.slice(at,at+term.length)}</mark>{value.slice(at+term.length)}</>;
}

export default function ArtifactExaminer(props: ExaminationProps) {
  const [view,setView] = createSignal<ArtifactView>();
  const [error,setError] = createSignal("");
  const [retry,setRetry] = createSignal(0);
  createEffect(() => {
    retry();
    const entry = props.entry;
    let live = true;
    onCleanup(() => {live = false;});
    setView(undefined);
    setError("");
    void examineArtifact(entry).then(
      data => { if (live) setView(data); },
      reason => { if (live) setError(String(reason) || "The artifact could not be read."); },
    );
  });

  return (
    <section class="flex flex-col h-full min-w-0 overflow-auto text-sm text-txt" aria-label="Artifact examination">
      <Show when={view()} keyed fallback={
        <div class="p-4">
          <Show when={error()} fallback={<p class="text-txt-muted" role="status">Reading artifact records…</p>}>
            <p role="alert" class="text-warning break-words">{error()}</p>
            <button type="button" class="btn btn-secondary btn-sm mt-2" onClick={() => setRetry(n=>n+1)}>Retry</button>
          </Show>
        </div>
      }>
        {data => <RecordReview {...props} view={data} />}
      </Show>
    </section>
  );
}

function RecordReview(props: ExaminationProps & { view: ArtifactView }) {
  const timeGroup = createUniqueId();
  const rows = props.view.records;
  const roles = [...new Set(rows.flatMap(row=>row.times.map(t=>t[0])))];
  const [filter,setFilter] = createSignal("");
  const [order,setOrder] = createSignal<RecordOrder>("newest");
  const [role,setRole] = createSignal("");
  const [selected,setSelected] = createSignal("");
  const [missing,setMissing] = createSignal(false);
  const [timeChoice,setTimeChoice] = createSignal<number>();
  const filtered = createMemo(()=>visibleRecords(rows,filter(),order(),role()));
  const ordinal = createMemo(()=>Math.max(0,filtered().findIndex(row=>row.id===selected())));
  const current = () => missing() ? undefined : filtered()[ordinal()];
  const start = () => Math.floor(ordinal()/PAGE_SIZE)*PAGE_SIZE;
  const items = () => filtered().slice(start(), start()+PAGE_SIZE);
  let list: HTMLDivElement | undefined;

  function select(id:string, time?:number){
    setMissing(false);
    setSelected(id);
    setTimeChoice(time);
  }
  function reset(){
    select("");
    if (list) list.scrollTop=0;
  }
  createEffect(()=>{
    const [id, slot] = (props.initialId ?? "").split("@");
    const restored = rows.find(r=>r.id===id);
    const query = filterText(props.query);
    setFilter(restored ? "" : query);
    select(restored?.id ?? "",slot && restored?.times[Number(slot)] ? Number(slot) : undefined);
    setMissing(!!id && (!restored || (!!slot && !restored.times[Number(slot)])));
  });
  createEffect(()=>{
    const index=ordinal()-start();
    queueMicrotask(()=>{
      const item=list?.querySelectorAll("button")[index];
      if (!item || !list?.isConnected) return;
      if (item.offsetTop<list.scrollTop+24 || item.offsetTop+item.offsetHeight>list.scrollTop+list.clientHeight)
        list.scrollTop=Math.max(0,item.offsetTop-24);
    });
  });
  function page(direction:number){
    const next=filtered()[start()+direction*PAGE_SIZE];
    if(next) select(next.id);
  }
  const chosen = (row:ArtifactRecord) => timeChoice() ?? Math.max(0,timestampIndex(row,role()));

  return (
    <div class="flex flex-col flex-1 min-w-0 min-h-[24rem] text-xs">
      <header class="shrink-0 p-2 space-y-2 border-b border-border">
        <div class="flex items-center flex-wrap gap-x-2 gap-y-1">
          <h3 class="font-semibold text-sm">{props.view.format}</h3>
          <span role="status" class="text-txt-muted tabular-nums">
            {filtered().length.toLocaleString()} of {rows.length.toLocaleString()} records
          </span>
          <details class="ml-auto max-w-full text-txt-muted">
            <summary class="cursor-pointer text-accent">Reading notes</summary>
            <For each={props.view.notes}>{note=><p class="pt-1 break-words">{note}</p>}</For>
          </details>
        </div>
        <Show when={props.view.truncated || props.view.skipped || missing()}>
          <div role="status" class="text-warning break-words">
            <Show when={props.view.truncated}>Partial sample. The display limit was reached. </Show>
            <Show when={props.view.skipped}>Some sections could not be read ({props.view.skipped.toLocaleString()} errors). </Show>
            <Show when={missing()}>This saved record or timestamp is unavailable in the current sample.</Show>
          </div>
        </Show>
        <Show when={rows.length>0}>
          <div class="flex flex-wrap items-center gap-1.5">
            <label class="flex min-w-0 items-center gap-1.5 flex-[1_1_9rem]">
              <HiOutlineMagnifyingGlass class="w-4 h-4 text-txt-muted shrink-0" />
              <input type="search" aria-label="Filter artifact records" placeholder="Filter records and fields"
                class={control+" w-full"} value={filter()} onInput={e=>{setFilter(e.currentTarget.value);reset();}}/>
            </label>
            <Show when={roles.length>1}>
              <select class={control+" max-w-full"} aria-label="Timestamp for sorting" value={role()} onChange={e=>{
                setRole(e.currentTarget.value); setTimeChoice(undefined);
              }}>
                <option value="">Primary time</option>
                <For each={roles}>{label=><option value={label}>{label}</option>}</For>
              </select>
            </Show>
            <select class={control} aria-label="Sort artifact records" value={order()} onChange={e=>{
              setOrder(e.currentTarget.value as RecordOrder);
            }}>
              <option value="newest">Newest first</option>
              <option value="oldest">Oldest first</option>
              <option value="name">Name A–Z</option>
              <option value="source">Source order</option>
            </select>
          </div>
        </Show>
      </header>
      <Show when={filtered().length > 0} fallback={
        <div class="text-txt-muted p-4 space-y-2">
          <Show when={rows.length>0} fallback={
            <><p>No readable records were found.</p><For each={props.view.notes}>{note=><p>{note}</p>}</For></>
          }>
            <p>No records match the filter.</p>
            <button class="btn btn-secondary btn-sm" type="button" onClick={()=>{setFilter("");reset();}}>Clear filter</button>
          </Show>
        </div>
      }>
        <div ref={list} class="relative min-h-24 flex-1 overflow-auto border-b border-border">
          <div class="sticky top-0 z-10 flex justify-between px-3 py-1 bg-bg-secondary text-txt-muted">
            <span>Record</span><span>{role() || "Time"} (UTC)</span>
          </div>
          <For each={items()}>{row=>{
            const stamp = () => row.times[timestampIndex(row,role())];
            return (
              <button type="button" onClick={()=>select(row.id)} aria-pressed={row.id===current()?.id}
                class="w-full flex items-center gap-2 text-left px-3 py-1.5 border-b border-border/50 hover:bg-bg-secondary"
                classList={{"bg-accent/15":row.id===current()?.id}}>
                <span class="flex-1 min-w-0">
                  <span class="block truncate font-medium" title={row.title}>{marked(row.title,filter())}</span>
                  <span class="block truncate text-txt-muted">{marked(row.summary,filter())}</span>
                </span>
                <span class="shrink-0 text-right text-txt-muted tabular-nums">
                  <Show when={stamp()} fallback="—">{time=>
                    <><time class="block text-txt" dateTime={time()[1]} title={utc(time()[1])}>{time()[1].slice(0,19).replace("T"," ")}</time>
                    <span class="block">{time()[0]}</span></>
                  }</Show>
                </span>
              </button>
            );
          }}</For>
        </div>
        <Show when={filtered().length>PAGE_SIZE}>
          <div class="flex justify-end items-center gap-2 px-3 py-1 border-b border-border text-txt-muted">
            <span>{start()+1}–{start()+items().length} of {filtered().length.toLocaleString()}</span>
            <button type="button" class="btn btn-ghost btn-sm" aria-label="Previous records" disabled={start()===0} onClick={()=>page(-1)}>
              <HiOutlineChevronLeft class="w-4 h-4"/>
            </button>
            <button type="button" class="btn btn-ghost btn-sm" aria-label="Next records" disabled={start()+PAGE_SIZE>=filtered().length} onClick={()=>page(1)}>
              <HiOutlineChevronRight class="w-4 h-4"/>
            </button>
          </div>
        </Show>
        <Show when={current()} keyed>{row=>(
          <div class="min-h-36 flex-1 overflow-auto select-text" aria-label="Selected artifact record">
            <div class="sticky top-0 flex flex-wrap items-center gap-2 px-3 py-2 bg-bg-panel border-b border-border">
              <strong class="flex-1 min-w-24 truncate text-sm" title={row.title}>{row.title}</strong>
              <button type="button" class="btn btn-secondary btn-sm gap-1" onClick={()=>props.onBookmark(artifactFinding(row,chosen(row),filter()))}>
                <HiOutlineBookmark class="w-4 h-4"/>Bookmark record
              </button>
              <Show when={props.onTimeline}>
                <button type="button" class="btn btn-primary btn-sm gap-1" disabled={!row.times[chosen(row)]}
                  title={row.times[chosen(row)]?.[0] ?? "This record has no usable timestamp"}
                  onClick={()=>{if(row.times[chosen(row)])props.onTimeline?.(artifactFinding(row,chosen(row),filter()));}}>
                  <HiOutlineClock class="w-4 h-4"/>Add to timeline
                </button>
              </Show>
            </div>
            <div class="px-3 py-2 space-y-2">
              <Show when={row.times.length>0} fallback={<p class="text-txt-muted">No timestamp recorded for this row.</p>}>
                <fieldset class="space-y-1">
                  <Show when={row.times.length>1}><legend class="font-medium mb-1">Timestamp for this finding</legend></Show>
                  <For each={row.times}>{([label,stamp],i)=>(
                    <label class="flex flex-wrap items-center gap-x-2 gap-y-1">
                      <Show when={row.times.length>1}>
                        <input type="radio" name={timeGroup} checked={i()===chosen(row)} onChange={()=>setTimeChoice(i())}/>
                      </Show>
                      <span class="text-txt-muted">{label}</span>
                      <time dateTime={stamp} class="tabular-nums">{utc(stamp)}</time>
                    </label>
                  )}</For>
                </fieldset>
              </Show>
              <Show when={row.truncated}><p class="text-warning">Some fields are shortened or omitted.</p></Show>
              <dl class="divide-y divide-border/50">
                <For each={row.fields}>{([label,value])=>(
                  <div class="grid grid-cols-[minmax(0,35%)_minmax(0,1fr)] gap-3 py-1.5 break-words">
                    <dt class="text-txt-muted">{marked(label,filter())}</dt>
                    <dd class="whitespace-pre-wrap">{marked(value,filter())}</dd>
                  </div>
                )}</For>
              </dl>
            </div>
          </div>
        )}</Show>
      </Show>
    </div>
  );
}
