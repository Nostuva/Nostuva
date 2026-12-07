export interface KeyboardHold {
  target: HTMLElement;
  previousInputMode: string | null;
}

interface StayingDown {
  previousInputMode: string | null;
  stop: () => void;
}

const stayingDown = new WeakMap<HTMLElement, StayingDown>();

function isEditable(element: Element | null): element is HTMLElement {
  return (
    element instanceof HTMLElement &&
    (element.isContentEditable ||
      element instanceof HTMLTextAreaElement ||
      element instanceof HTMLInputElement)
  );
}

function setInputMode(target: HTMLElement, mode: string | null) {
  if (mode === null) target.removeAttribute("inputmode");
  else target.setAttribute("inputmode", mode);
}

function hold(target: HTMLElement): KeyboardHold {
  const waiting = stayingDown.get(target);
  if (waiting) {
    waiting.stop();
    return { target, previousInputMode: waiting.previousInputMode };
  }
  const previousInputMode = target.getAttribute("inputmode");
  target.setAttribute("inputmode", "none");
  return { target, previousInputMode };
}

// Android raises the keyboard when inputmode leaves a focused field, so a focused one keeps "none" until touched or left.
function stayDownUntilTouched({ target, previousInputMode }: KeyboardHold) {
  function stop() {
    target.removeEventListener("pointerdown", touched, true);
    target.removeEventListener("focusout", touched, true);
    stayingDown.delete(target);
  }
  function touched() {
    stop();
    setInputMode(target, previousInputMode);
  }
  target.addEventListener("pointerdown", touched, true);
  target.addEventListener("focusout", touched, true);
  stayingDown.set(target, { previousInputMode, stop });
}

export function holdKeyboardDown(
  editorDom: HTMLElement | null,
): KeyboardHold[] {
  const holds: KeyboardHold[] = [];
  if (editorDom) holds.push(hold(editorDom));
  const active = document.activeElement;
  if (isEditable(active) && active !== editorDom) holds.push(hold(active));
  return holds;
}

export function holdAlso(
  holds: KeyboardHold[],
  target: HTMLElement,
): KeyboardHold[] {
  if (holds.some(held => held.target === target)) return holds;
  return [...holds, hold(target)];
}

export function releaseKeyboard(holds: KeyboardHold[], showAgain: boolean) {
  const active = document.activeElement;
  const refocus = isEditable(active) ? active : (holds[0]?.target ?? null);
  for (const held of holds) {
    if (!showAgain && held.target === active) stayDownUntilTouched(held);
    else setInputMode(held.target, held.previousInputMode);
  }
  if (!showAgain || !refocus?.isConnected) return;
  refocus.blur();
  refocus.focus({ preventScroll: true });
}
