import {
  createEffect,
  createMemo,
  createSignal,
  lazy,
  Match,
  on,
  Show,
  Suspense,
  Switch,
  type JSX,
} from "solid-js";
import { isGenericDatabase } from "../../api/artifactExamination";
import { isMac } from "../../utils/platform";
import type { ExaminationProps } from "./types";
import { examinerFor, examinationTerm } from "./navigation";

const MailExaminer = lazy(() => import("./MailExaminer"));
const PageExaminer = lazy(() => import("./PageExaminer"));
const ArtifactExaminer = lazy(() => import("./ArtifactExaminer"));

export function ExaminationView(
  props: ExaminationProps & {
    children: JSX.Element;
    coverage?: string;
    enabled: boolean;
  },
) {
  const kind = createMemo(() => props.enabled && examinerFor(props.entry));
  const [examining, setExamining] = createSignal(false);
  createEffect(
    on(
      [
        () => props.entry,
        () => props.initialId,
        () => props.query,
        () => props.coverage,
        kind,
      ],
      () => {
        setExamining(
          !!props.initialId ||
            (kind() === "page"
              ? props.coverage === "ocr"
              : !isGenericDatabase(props.entry.name) || props.coverage === "forensic"),
        );
      },
    ),
  );
  const label = () =>
    kind() === "message"
      ? "Messages"
      : kind() === "artifact"
        ? "Artifact records"
        : "Page OCR";
  return (
    <Show
      when={kind() && (kind() !== "page" || isMac)}
      fallback={props.children}
    >
      <div class="h-full min-h-0 flex flex-col">
        <div
          role="group"
          aria-label="File examination"
          class="flex flex-wrap items-center gap-2 px-3 py-1.5 border-b border-border bg-bg-panel text-xs"
        >
          <ModeButton
            label={label()}
            active={examining()}
            select={() => setExamining(true)}
          />
          <ModeButton
            label="Original file"
            active={!examining()}
            select={() => setExamining(false)}
          />
          <span
            class="truncate min-w-0 flex-1 text-right text-txt-muted"
            title={props.entry.entryPath}
          >
            {props.entry.name}
          </span>
        </div>
        <div class="flex-1 min-h-0 overflow-hidden">
          <Show when={examining()} fallback={props.children}>
            <Suspense
              fallback={
                <p role="status" class="text-txt-muted p-4">
                  Opening evidence…
                </p>
              }
            >
              <Switch>
                <Match when={kind() === "message"}>
                  <MailExaminer
                    {...props}
                    query={examinationTerm(props.query ?? "")}
                  />
                </Match>
                <Match when={kind() === "artifact"}>
                  <ArtifactExaminer
                    {...props}
                    query={examinationTerm(props.query ?? "")}
                  />
                </Match>
                <Match when={kind() === "page"}>
                  <PageExaminer
                    {...props}
                    query={examinationTerm(props.query ?? "")}
                  />
                </Match>
              </Switch>
            </Suspense>
          </Show>
        </div>
      </div>
    </Show>
  );
}

function ModeButton(props: {
  label: string;
  active: boolean;
  select: () => void;
}) {
  return (
    <button
      type="button"
      class="btn btn-sm"
      classList={{
        "btn-primary": props.active,
        "btn-secondary": !props.active,
      }}
      aria-pressed={props.active}
      onClick={props.select}
    >
      {props.label}
    </button>
  );
}
