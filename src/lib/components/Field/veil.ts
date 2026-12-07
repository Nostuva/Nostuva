const BAR_EM_PER_LETTER = 0.5;
const SHORTEST_BAR_EM = 0.8;
export const VEILED_CLASS = "nk-veiled";
export const VEILED_COPY_CLASS = "nk-veiled-copy";

function barsFor(text: string): DocumentFragment {
  const fragment = document.createDocumentFragment();
  for (const word of text.split(/\s+/).filter(Boolean)) {
    const bar = document.createElement("i");
    bar.className = "nk-bar";
    bar.style.width = `${Math.max(word.length * BAR_EM_PER_LETTER, SHORTEST_BAR_EM)}em`;
    fragment.append(bar, " ");
  }
  return fragment;
}

function veilWithin(root: Node) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const found: Text[] = [];
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const text = node as Text;
    if (text.data.trim() && !text.parentElement?.closest("svg"))
      found.push(text);
  }
  for (const text of found) text.replaceWith(barsFor(text.data));
}

function veiledCopy(root: HTMLElement, shown: HTMLElement) {
  const copy = document.createDocumentFragment();
  for (const child of root.children) {
    if (child === shown) continue;
    const clone = child.cloneNode(true) as Element;
    clone.querySelectorAll("video, audio").forEach(media => media.remove());
    copy.append(clone);
  }
  veilWithin(copy);
  return copy;
}

export function veilText(root: HTMLElement) {
  root.classList.add(VEILED_CLASS);
  const shown = document.createElement("div");
  shown.className = VEILED_COPY_CLASS;
  shown.setAttribute("aria-hidden", "true");
  root.append(shown);
  let frame = 0;
  const draw = () => {
    frame = 0;
    shown.replaceChildren(veiledCopy(root, shown));
  };
  draw();
  const observer = new MutationObserver(records => {
    if (frame || records.every(record => shown.contains(record.target))) return;
    frame = requestAnimationFrame(draw);
  });
  observer.observe(root, {
    childList: true,
    subtree: true,
    characterData: true,
  });
  return () => {
    observer.disconnect();
    cancelAnimationFrame(frame);
    shown.remove();
    root.classList.remove(VEILED_CLASS);
  };
}
