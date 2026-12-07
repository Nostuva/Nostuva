import { getTextBetween, getTextSerializersFromSchema } from "@tiptap/core";
import {
  DOMSerializer,
  Fragment,
  Slice,
  type Mark,
  type Node as ProseMirrorNode,
} from "@tiptap/pm/model";
import {
  Plugin,
  PluginKey,
  TextSelection,
  type EditorState,
} from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";
import {
  coveredSegment,
  isCovered,
  jumpOver,
  normalizeSelection,
  selectBeforeDelete,
} from "./atomic";
import { DECOY_CLASS, HIDDEN_LABEL, VEIL_MARK } from "./constants";
import {
  decoySpec,
  revealStyle,
  textSeed,
  wordWidths,
  type DecoyInput,
} from "./decoy";
import { createSignalLayer } from "./signal";
import { collectSegments, segmentsOf, type VeilSegment } from "./segments";

export interface VeilPluginState {
  revealed: ReadonlySet<string>;
  segments: VeilSegment[];
  hidden: VeilSegment[];
}

interface VeilMeta {
  reveal: string[];
}

export const veilKey = new PluginKey<VeilPluginState>("veil");

export function createVeilId(): string {
  return crypto.randomUUID().replace(/-/g, "").slice(0, 12);
}

function stateFor(
  segments: VeilSegment[],
  revealed: ReadonlySet<string>,
): VeilPluginState {
  return {
    revealed,
    segments,
    hidden: segments.filter(segment => !revealed.has(segment.id)),
  };
}

export function veilStateOf(state: EditorState): VeilPluginState {
  return veilKey.getState(state) ?? stateFor([], new Set());
}

export function revealMeta(ids: string[]): VeilMeta {
  return { reveal: ids };
}

export function revealVeil(view: EditorView, id: string): boolean {
  const { segments } = veilStateOf(view.state);
  const owned = segmentsOf(segments, id);
  if (owned.length === 0) return false;
  const end = Math.max(...owned.map(segment => segment.to));
  const tr = view.state.tr.setMeta(veilKey, revealMeta([id]));
  tr.setSelection(TextSelection.create(tr.doc, end));
  view.dispatch(tr);
  view.focus();
  return true;
}

function decoyOf(event: Event): HTMLElement | null {
  const target = event.target;
  if (typeof Element === "undefined" || !(target instanceof Element)) {
    return null;
  }
  return target.closest<HTMLElement>(`.${DECOY_CLASS}`);
}

function renderDecoy(input: DecoyInput, selected: boolean): HTMLElement {
  const { dom } = DOMSerializer.renderSpec(
    document,
    decoySpec(input, { interactive: true, selected }),
  );
  return dom as HTMLElement;
}

function buildDecorations(state: EditorState): DecorationSet | null {
  const { segments, revealed } = veilStateOf(state);
  if (segments.length === 0) return null;
  const selection = state.selection;
  const decorations: Decoration[] = [];
  for (const segment of segments) {
    if (revealed.has(segment.id)) {
      decorations.push(
        Decoration.inline(segment.from, segment.to, {
          class: "nk-veil-revealed",
          style: revealStyle(segment.id),
        }),
      );
      continue;
    }
    const text = state.doc.textBetween(segment.from, segment.to);
    const input: DecoyInput = {
      id: segment.id,
      seed: textSeed(segment.id, text),
      widths: wordWidths(text),
    };
    const selected = isCovered(selection, segment);
    decorations.push(
      Decoration.inline(segment.from, segment.to, {
        class: "nk-veil-hidden",
      }),
      Decoration.widget(segment.to, () => renderDecoy(input, selected), {
        side: -1,
        key: `veil:${segment.id}:${input.seed}:${selected ? 1 : 0}`,
      }),
    );
  }
  return DecorationSet.create(state.doc, decorations);
}

function remapMarks(
  marks: readonly Mark[],
  renamed: Map<string, string>,
): Mark[] {
  return marks.map(mark => {
    if (mark.type.name !== VEIL_MARK) return mark;
    const old = String(mark.attrs.id);
    if (!renamed.has(old)) renamed.set(old, createVeilId());
    return mark.type.create({ ...mark.attrs, id: renamed.get(old) });
  });
}

function remapFragment(
  fragment: Fragment,
  renamed: Map<string, string>,
): Fragment {
  const children: ProseMirrorNode[] = [];
  fragment.forEach(child => {
    const content = child.isText
      ? child.content
      : remapFragment(child.content, renamed);
    const marks = remapMarks(child.marks, renamed);
    children.push(
      child.isText ? child.mark(marks) : child.mark(marks).copy(content),
    );
  });
  return Fragment.fromArray(children);
}

export function freshenPastedIds(slice: Slice): Slice {
  const renamed = new Map<string, string>();
  const content = remapFragment(slice.content, renamed);
  return renamed.size === 0
    ? slice
    : new Slice(content, slice.openStart, slice.openEnd);
}

function concealHiddenText(
  fragment: Fragment,
  revealed: ReadonlySet<string>,
): Fragment {
  const children: ProseMirrorNode[] = [];
  fragment.forEach(child => {
    if (child.isText) {
      const veil = child.marks.find(mark => mark.type.name === VEIL_MARK);
      if (veil && !revealed.has(String(veil.attrs.id))) {
        const last = children[children.length - 1];
        if (!last || last.text !== HIDDEN_LABEL) {
          children.push(child.type.schema.text(HIDDEN_LABEL));
        }
        return;
      }
      children.push(child);
      return;
    }
    children.push(child.copy(concealHiddenText(child.content, revealed)));
  });
  return Fragment.fromArray(children);
}

export function clipboardTextOf(slice: Slice, state: EditorState): string {
  const { revealed } = veilStateOf(state);
  const fragment = concealHiddenText(slice.content, revealed);
  const textSerializers = getTextSerializersFromSchema(state.schema);
  return getTextBetween(
    fragment as unknown as ProseMirrorNode,
    { from: 0, to: fragment.size },
    { blockSeparator: "\n\n", textSerializers },
  );
}

function hasModifier(event: KeyboardEvent): boolean {
  return event.metaKey || event.ctrlKey || event.altKey;
}

export function handleVeilKey(view: EditorView, event: KeyboardEvent): boolean {
  const { hidden } = veilStateOf(view.state);
  const selection = view.state.selection;
  const decoy = decoyOf(event);

  if (decoy && (event.key === "Enter" || event.key === " ")) {
    const id = decoy.dataset.veil;
    return id ? revealVeil(view, id) : false;
  }
  if (hidden.length === 0) return false;

  if (event.key === "Enter" && !event.shiftKey && !hasModifier(event)) {
    const covered = coveredSegment(selection, hidden);
    return covered ? revealVeil(view, covered.id) : false;
  }

  if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
    const direction = event.key === "ArrowRight" ? 1 : -1;
    const next = jumpOver(selection, hidden, direction, event.shiftKey);
    if (!next) return false;
    view.dispatch(view.state.tr.setSelection(next).scrollIntoView());
    return true;
  }

  if (event.key === "Backspace" || event.key === "Delete") {
    const direction = event.key === "Delete" ? 1 : -1;
    const next = selectBeforeDelete(selection, hidden, direction);
    if (!next) return false;
    view.dispatch(view.state.tr.setSelection(next));
    return true;
  }

  return false;
}

export function createVeilPlugin(): Plugin<VeilPluginState> {
  return new Plugin<VeilPluginState>({
    key: veilKey,
    state: {
      init: (_config, state) => stateFor(collectSegments(state.doc), new Set()),
      apply: (tr, value) => {
        const meta = tr.getMeta(veilKey) as VeilMeta | undefined;
        const revealed = meta?.reveal.length
          ? new Set([...value.revealed, ...meta.reveal])
          : value.revealed;
        if (!tr.docChanged && revealed === value.revealed) return value;
        const segments = tr.docChanged
          ? collectSegments(tr.doc)
          : value.segments;
        return stateFor(segments, revealed);
      },
    },
    appendTransaction: (_transactions, oldState, newState) => {
      const { hidden } = veilStateOf(newState);
      const corrected = normalizeSelection(
        newState.selection,
        hidden,
        oldState.selection.head,
      );
      return corrected ? newState.tr.setSelection(corrected) : null;
    },
    view: editorView => {
      const layer = createSignalLayer(editorView.dom, true);
      return {
        update: layer.update,
        destroy: layer.destroy,
      };
    },
    props: {
      decorations: buildDecorations,
      handleKeyDown: (view, event) => handleVeilKey(view, event),
      handleDOMEvents: {
        mousedown: (view, event) => {
          const decoy = decoyOf(event);
          const id = decoy?.dataset.veil;
          if (!id || (event as MouseEvent).button !== 0) return false;
          event.preventDefault();
          return revealVeil(view, id);
        },
      },
      transformPasted: slice => freshenPastedIds(slice),
      clipboardTextSerializer: (slice, view) =>
        clipboardTextOf(slice, view.state),
    },
  });
}
