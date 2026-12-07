import { Mark, Node, type JSONContent } from "@tiptap/core";
import { VEIL_DECOY_NODE, VEIL_MARK, VEIL_MASK } from "./constants";
import { decoySpec, textSeed, wordWidths, type DecoyInput } from "./decoy";

type RunReplacer = (id: string, text: string) => JSONContent;

function veilIdOfJson(node: JSONContent): string | null {
  if (node.type !== "text") return null;
  const mark = node.marks?.find(candidate => candidate.type === VEIL_MARK);
  return mark ? String(mark.attrs?.id ?? "") : null;
}

function replaceRuns(node: JSONContent, replace: RunReplacer): JSONContent {
  if (!node.content) return node;
  const content: JSONContent[] = [];
  let run: { id: string; text: string } | null = null;
  const flush = () => {
    if (run) content.push(replace(run.id, run.text));
    run = null;
  };
  for (const child of node.content) {
    const id = veilIdOfJson(child);
    if (id === null) {
      flush();
      content.push(replaceRuns(child, replace));
    } else if (run && run.id === id) {
      run.text += child.text ?? "";
    } else {
      flush();
      run = { id, text: child.text ?? "" };
    }
  }
  flush();
  return { ...node, content };
}

export function maskVeilsInJson(doc: JSONContent): JSONContent {
  return replaceRuns(doc, () => ({ type: "text", text: VEIL_MASK }));
}

export function concealVeilsForPreview(doc: JSONContent): JSONContent {
  return replaceRuns(doc, (id, text) => ({
    type: VEIL_DECOY_NODE,
    attrs: { id, seed: textSeed(id, text), widths: wordWidths(text) },
  }));
}

export const VeilPreviewMark = Mark.create({
  name: VEIL_MARK,
  inclusive: false,

  addAttributes() {
    return {
      id: {
        default: null,
        parseHTML: element => element.getAttribute("data-veil"),
        renderHTML: () => ({}),
      },
    };
  },

  parseHTML() {
    return [{ tag: "span[data-veil]" }];
  },

  renderHTML() {
    return ["span", { hidden: "", "aria-hidden": "true" }, 0];
  },
});

export const VeilDecoyNode = Node.create({
  name: VEIL_DECOY_NODE,
  group: "inline",
  inline: true,
  atom: true,
  selectable: false,

  addAttributes() {
    return {
      id: { default: "", rendered: false },
      seed: { default: 0, rendered: false },
      widths: { default: [], rendered: false },
    };
  },

  renderHTML({ node }) {
    return decoySpec(node.attrs as DecoyInput, { interactive: false });
  },
});
