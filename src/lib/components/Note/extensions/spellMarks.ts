import { Extension } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import {
  Plugin,
  PluginKey,
  type EditorState,
  type Transaction,
} from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";
import { warn } from "@tauri-apps/plugin-log";

export type Ranges = [number, number][];
export type CheckTexts = (texts: string[]) => Promise<Ranges[]>;

type Block = { pos: number; node: PMNode };
type Result = Block & { ranges: Ranges };
type Meta =
  | { kind: "taken" }
  | { kind: "results"; results: Result[] }
  | { kind: "forget"; word: string }
  | { kind: "reset" };
type State = {
  marks: DecorationSet;
  pending: number[] | "all";
  held: number | null;
};

const spellMarksKey = new PluginKey<State>("spellMarks");
const QUIET_MS = 250;
const BATCH = 20;
const CLASS = "nk-misspelled";

function textOf(node: PMNode) {
  return node.textBetween(0, node.content.size, undefined, "￼");
}

function checkable(node: PMNode) {
  return node.isTextblock && !node.type.spec.code && node.content.size > 0;
}

function blocksAround(doc: PMNode, positions: number[] | "all") {
  const found = new Map<number, PMNode>();
  const collect = (from: number, to: number) =>
    doc.nodesBetween(from, to, (node, pos) => {
      if (!node.isTextblock) return true;
      if (checkable(node)) found.set(pos, node);
      return false;
    });
  if (positions === "all") collect(0, doc.content.size);
  else {
    for (const pos of positions) {
      const at = Math.max(0, Math.min(pos, doc.content.size));
      collect(Math.max(0, at - 1), Math.min(doc.content.size, at + 1));
    }
  }
  return [...found].map(([pos, node]) => ({ pos, node }));
}

function changedPositions(state: State, tr: Transaction) {
  if (state.pending === "all") return "all" as const;
  const mapped = state.pending.map(pos => tr.mapping.map(pos));
  tr.mapping.maps.forEach((map, index) => {
    const rest = tr.mapping.slice(index + 1);
    map.forEach((_oldStart, _oldEnd, newStart, newEnd) => {
      mapped.push(rest.map(newStart), rest.map(newEnd));
    });
  });
  return mapped;
}

function blockPositions(doc: PMNode) {
  const positions = new Map<PMNode, number>();
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    positions.set(node, pos);
    return false;
  });
  return positions;
}

function applyResults(
  marks: DecorationSet,
  doc: PMNode,
  results: Result[],
  caret: number | null,
) {
  let held: number | null = null;
  let moved: Map<PMNode, number> | null = null;
  for (const { pos: checkedAt, node, ranges } of results) {
    let pos: number | undefined = checkedAt;
    if (doc.nodeAt(pos) !== node) {
      moved ??= blockPositions(doc);
      pos = moved.get(node);
    }
    if (pos === undefined) continue;
    const start = pos + 1;
    marks = marks.remove(marks.find(start, pos + node.nodeSize - 1));
    const text = textOf(node);
    const decorations = ranges
      .filter(([, to]) => {
        const typing = start + to === caret;
        if (typing) held = caret;
        return !typing;
      })
      .map(([from, to]) =>
        Decoration.inline(
          start + from,
          start + to,
          { class: CLASS },
          { word: text.slice(from, to) },
        ),
      );
    marks = marks.add(doc, decorations);
  }
  return { marks, held };
}

function caretOf(state: EditorState) {
  return state.selection.empty ? state.selection.head : null;
}

class Checker {
  private timer: ReturnType<typeof setTimeout> | undefined;
  private running = false;

  constructor(
    private view: EditorView,
    private check: CheckTexts,
    private enabled: () => boolean,
  ) {
    this.schedule(0);
  }

  schedule(delay = QUIET_MS) {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.run(), delay);
  }

  private async run() {
    if (this.running) return this.schedule();
    const { state } = this.view;
    const pending = spellMarksKey.getState(state)?.pending ?? [];
    if (pending !== "all" && pending.length === 0) return;
    if (!this.enabled()) return;
    this.running = true;
    try {
      const blocks = blocksAround(state.doc, pending);
      this.view.dispatch(
        this.view.state.tr.setMeta(spellMarksKey, {
          kind: "taken",
        } satisfies Meta),
      );
      for (let index = 0; index < blocks.length; index += BATCH) {
        const batch = blocks.slice(index, index + BATCH);
        const ranges = await this.check(batch.map(block => textOf(block.node)));
        if (this.view.isDestroyed) return;
        const results = batch.map((block, at) => ({
          ...block,
          ranges: ranges[at] ?? [],
        }));
        this.view.dispatch(
          this.view.state.tr.setMeta(spellMarksKey, {
            kind: "results",
            results,
          } satisfies Meta),
        );
      }
    } catch (failure) {
      void warn(`Spelling marks could not be checked (${errorKind(failure)})`);
    } finally {
      this.running = false;
    }
  }

  destroy() {
    clearTimeout(this.timer);
  }
}

export function errorKind(failure: unknown) {
  return failure instanceof Error ? failure.name : typeof failure;
}

export function forgetMisspelling(view: EditorView, word: string) {
  view.dispatch(
    view.state.tr.setMeta(spellMarksKey, {
      kind: "forget",
      word,
    } satisfies Meta),
  );
}

export function recheckSpelling(view: EditorView) {
  view.dispatch(
    view.state.tr.setMeta(spellMarksKey, { kind: "reset" } satisfies Meta),
  );
}

export const SpellMarks = Extension.create<{
  check: CheckTexts;
  enabled: () => boolean;
}>({
  name: "spellMarks",

  addOptions() {
    return { check: async texts => texts.map(() => []), enabled: () => true };
  },

  addProseMirrorPlugins() {
    const { check, enabled } = this.options;
    let checker: Checker | null = null;
    return [
      new Plugin<State>({
        key: spellMarksKey,
        state: {
          init: () => ({
            marks: DecorationSet.empty,
            pending: "all",
            held: null,
          }),
          apply(tr, previous, _old, next) {
            const meta = tr.getMeta(spellMarksKey) as Meta | undefined;
            let marks = previous.marks.map(tr.mapping, tr.doc);
            let pending = tr.docChanged
              ? changedPositions(previous, tr)
              : previous.pending;
            let held =
              previous.held === null ? null : tr.mapping.map(previous.held);
            if (tr.docChanged) {
              tr.mapping.maps.forEach((map, index) => {
                const rest = tr.mapping.slice(index + 1);
                map.forEach((_a, _b, from, to) => {
                  marks = marks.remove(
                    marks.find(rest.map(from), rest.map(to)),
                  );
                });
              });
            }
            if (meta?.kind === "reset")
              return { marks: DecorationSet.empty, pending: "all", held: null };
            if (meta?.kind === "forget") {
              marks = marks.remove(
                marks.find(
                  undefined,
                  undefined,
                  spec => spec.word === meta.word,
                ),
              );
            }
            if (meta?.kind === "taken") pending = [];
            if (meta?.kind === "results") {
              const applied = applyResults(
                marks,
                tr.doc,
                meta.results,
                caretOf(next),
              );
              marks = applied.marks;
              held = applied.held ?? held;
            }
            if (held !== null && caretOf(next) !== held) {
              if (pending !== "all") pending = [...pending, held];
              held = null;
            }
            return { marks, pending, held };
          },
        },
        props: {
          decorations: state => spellMarksKey.getState(state)?.marks ?? null,
        },
        view: view => {
          checker = new Checker(view, check, enabled);
          return {
            update: (next, before) => {
              const state = spellMarksKey.getState(next.state);
              const earlier = spellMarksKey.getState(before);
              const changed = next.state.doc !== before.doc;
              const reset = state?.pending === "all";
              const queued =
                state?.pending !== earlier?.pending &&
                (state?.pending.length ?? 0) > 0;
              if (changed || reset || queued)
                checker?.schedule(reset && !changed ? 0 : QUIET_MS);
            },
            destroy: () => checker?.destroy(),
          };
        },
      }),
    ];
  },
});
