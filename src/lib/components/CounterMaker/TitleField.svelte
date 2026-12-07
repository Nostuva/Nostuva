<script lang="ts">
  import { singleLine } from "./model";
  import { memoryStore } from "$lib/memoryStore";
  import { sealedText } from "$lib/attachments/sealedText";

  interface Props {
    value: string;
    placeholder: string;
    onsubmit: () => void;
    onescape: () => void;
  }

  const MAX_LENGTH = 120;
  const spelling = memoryStore().allows("systemSpelling");

  let {
    value = $bindable(),
    placeholder,
    onsubmit,
    onescape,
  }: Props = $props();

  function oninput(event: Event & { currentTarget: HTMLTextAreaElement }) {
    const field = event.currentTarget;
    const clean = singleLine(field.value);
    if (clean === field.value) return;
    const caret =
      (field.selectionStart ?? 0) - (field.value.length - clean.length);
    field.value = clean;
    value = clean;
    field.setSelectionRange(caret, caret);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === "Enter") {
      event.preventDefault();
      onsubmit();
    } else if (event.key === "Escape") {
      event.preventDefault();
      onescape();
    }
  }
</script>

<span class="field" data-value={value || placeholder}>
  <textarea
    data-maker-title
    rows="1"
    maxlength={MAX_LENGTH}
    {placeholder}
    enterkeyhint="done"
    autocomplete="off"
    spellcheck={spelling}
    {@attach sealedText(!spelling)}
    aria-label="Title"
    bind:value
    {oninput}
    {onkeydown}></textarea>
  <span class="rule" aria-hidden="true"></span>
</span>

<style>
  .field {
    --rule-reach: 9rem;
    --rule-limit: 26rem;
    display: grid;
    width: 100%;
  }

  .field::after,
  textarea {
    grid-area: 1 / 1;
    margin: 0;
    padding: 0 0 0.12em;
    border: 0;
    font: inherit;
    letter-spacing: inherit;
    line-height: inherit;
    text-align: inherit;
    text-wrap: balance;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .field::after {
    content: attr(data-value) " ";
    visibility: hidden;
    pointer-events: none;
  }

  textarea {
    resize: none;
    overflow: hidden;
    background: transparent;
    color: inherit;
    text-shadow: inherit;
    caret-color: var(--nk-cyan);
    outline: none;
  }

  .rule {
    grid-area: 2 / 1;
    justify-self: var(--rule-align, center);
    width: 0;
    border-top: 1px dashed rgb(255 255 255 / 0.4);
    transition:
      width 220ms cubic-bezier(0.22, 1, 0.36, 1),
      border-color 160ms;
  }

  .field:has(textarea:placeholder-shown) .rule {
    width: var(--rule-reach);
  }

  .field:has(textarea:hover) .rule {
    border-top-color: rgb(255 255 255 / 0.7);
  }

  .field:has(textarea:focus) .rule {
    width: min(100%, var(--rule-limit));
    border-top: 1px solid var(--nk-cyan);
  }

  textarea::placeholder {
    color: rgb(255 255 255 / 0.66);
    opacity: 1;
  }

  @media (prefers-reduced-motion: reduce) {
    .rule {
      transition: none;
    }
  }
</style>
