<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { fileArchive, fileDocument, filePdf } from "$lib/assets/icons";
  import { fileGlyph, fileTypeLabel, formatFileSize } from "./blocks/fileFacts";

  interface Props {
    attachmentId: string;
    fileName: string;
    fileSize: number;
    mimeType: string;
    onOpen: () => void;
  }

  let { fileName, fileSize, mimeType, onOpen }: Props = $props();

  const glyphs = {
    pdf: filePdf,
    archive: fileArchive,
    document: fileDocument,
  };
</script>

<button
  type="button"
  class="file-attachment"
  onclick={onOpen}
  title="Open {fileName}"
>
  <span class="file-icon">
    <Icon icon={glyphs[fileGlyph(mimeType)]} class="size-5" />
  </span>
  <span class="file-info">
    <span class="file-name">{fileName}</span>
    <span class="file-meta">
      {fileTypeLabel(mimeType)} · {formatFileSize(fileSize)}
    </span>
  </span>
</button>

<style>
  .file-attachment {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    max-width: 320px;
    min-height: 44px;
    padding: 4px 0;
    margin: 4px 0;
    background: transparent;
    border: 0;
    border-radius: 6px;
    cursor: pointer;
    text-align: left;
    -webkit-touch-callout: none;
    -webkit-tap-highlight-color: transparent;
    transition: transform 150ms ease;
  }

  .file-attachment:hover .file-name {
    color: var(--nk-cyan-soft);
  }

  .file-attachment:active {
    transform: scale(0.98);
  }

  .file-attachment:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 3px;
  }

  .file-icon {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    flex-shrink: 0;
    border-radius: 8px;
    background: rgb(255 255 255 / 0.06);
    color: rgb(255 255 255 / 0.75);
  }

  .file-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow: hidden;
    min-width: 0;
  }

  .file-name {
    font-size: 14px;
    font-weight: 500;
    color: rgb(255 255 255 / 0.9);
    transition: color 150ms;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .file-meta {
    font-size: 12px;
    color: rgb(255 255 255 / 0.5);
  }

  @media (prefers-reduced-motion: reduce) {
    .file-attachment {
      transition: none;
    }
  }
</style>
