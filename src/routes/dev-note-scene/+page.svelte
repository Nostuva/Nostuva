<script lang="ts">
  import { page } from "$app/state";
  import { Editor } from "@tiptap/core";
  import Document from "@tiptap/extension-document";
  import Paragraph from "@tiptap/extension-paragraph";
  import Text from "@tiptap/extension-text";
  import Heading from "@tiptap/extension-heading";
  import Bold from "@tiptap/extension-bold";
  import Image from "@tiptap/extension-image";
  import { ListKit } from "@tiptap/extension-list";
  import { TableKit } from "@tiptap/extension-table";
  import NoteScene from "$lib/components/MemoryDetail/backgrounds/NoteScene.svelte";
  import { NOTES } from "./notes";

  const note = NOTES[page.url.searchParams.get("note") ?? "long"] ?? NOTES.long;
  let title = $state(note.title);
  let host: HTMLDivElement | undefined = $state();
  let editor: Editor | null = $state(null);

  $effect(() => {
    if (!host) return;
    const created = new Editor({
      element: host,
      content: note.body,
      extensions: [
        Document,
        Paragraph,
        Text,
        Heading,
        Bold,
        Image.configure({ allowBase64: true }),
        ListKit,
        TableKit,
      ],
      editorProps: { attributes: { class: "rich-text note-dev-editor" } },
    });
    editor = created;
    (window as unknown as { __noteSceneDev: unknown }).__noteSceneDev = {
      editor: created,
    };
    return () => {
      editor = null;
      created.destroy();
    };
  });
</script>

{#if page.url.searchParams.get("scene") !== "off"}
  <NoteScene {editor} />
{/if}

<section
  class="relative z-10 flex size-full flex-col overflow-hidden text-[#E4E4E7]"
>
  <div class="note-scroll">
    <div class="note-column">
      <textarea
        class="note-title"
        rows={1}
        placeholder="Title"
        bind:value={title}></textarea>
      <div bind:this={host} class="note-body"></div>
    </div>
  </div>
</section>

<style>
  .note-scroll {
    flex: 1 1 0;
    min-height: 0;
    overflow-y: scroll;
  }

  .note-column {
    box-sizing: border-box;
    width: 100%;
    max-width: 44rem;
    margin-inline: auto;
    padding: 56px 16px 120px;
  }

  .note-title {
    width: 100%;
    resize: none;
    background: transparent;
    font-family: var(--font-serif, serif);
    font-size: 1.75rem;
    line-height: 1.25;
    outline: none;
  }

  .note-body {
    min-height: 60vh;
  }

  .note-body :global(.ProseMirror) {
    outline: none;
  }

  .note-body :global(img) {
    max-width: 100%;
    border-radius: 12px;
  }

  .note-body :global(table) {
    width: 100%;
    border-collapse: collapse;
  }

  .note-body :global(td),
  .note-body :global(th) {
    border-bottom: 1px solid rgb(255 255 255 / 0.12);
    padding: 6px 4px;
    text-align: left;
  }
</style>
