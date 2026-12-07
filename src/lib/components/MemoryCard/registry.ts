import CounterCard from "./CounterCard.svelte";
import DocumentCard from "./DocumentCard.svelte";
import FileCard from "./FileCard.svelte";
import LinkCard from "./LinkCard.svelte";
import NoteCard from "./NoteCard.svelte";
import PhotoCard from "./PhotoCard.svelte";
import VideoCard from "./VideoCard.svelte";
import VoiceCard from "./VoiceCard.svelte";

import type { Component } from "svelte";
import type { CardVariant } from "$lib/utils/memoryLayout";
import type { Memory } from "$types";

export type CardProps = { memory: Memory; variant?: CardVariant };

export type CardRenderer = Component<CardProps>;

export const cardRenderers: Record<string, CardRenderer> = {
  note: NoteCard,
  link: LinkCard,
  image: PhotoCard,
  video: VideoCard,
  document: DocumentCard,
  file: FileCard,
  counter: CounterCard,
  voice: VoiceCard,
  audio: VoiceCard,
};
