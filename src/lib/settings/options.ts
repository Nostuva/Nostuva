export interface ProducerInfo {
  id: string;
  name: string;
  description: string;
}

export const PRODUCERS: readonly ProducerInfo[] = [
  {
    id: "color",
    name: "Color",
    description: "Search by the main colors of a photo.",
  },
  {
    id: "embedding",
    name: "Search by meaning",
    description:
      "Search by meaning in many languages, and find similar memories.",
  },
  {
    id: "ocr",
    name: "Text in images",
    description: "Search for words that appear inside images.",
  },
  {
    id: "tag_synthesis",
    name: "Auto-tags",
    description: "A few plain tags for each photo, from what it shows.",
  },
];

export const CONCURRENCY_OPTIONS: readonly number[] = [1, 2, 4];

export const SCENE_MOTION_OPTIONS: readonly { id: string; label: string }[] = [
  { id: "full", label: "Full" },
  { id: "calm", label: "Calm" },
  { id: "still", label: "Still" },
];

export const NOTE_SCENE_PACE_OPTIONS: readonly { id: string; label: string }[] =
  [
    { id: "slow", label: "Slow" },
    { id: "steady", label: "Steady" },
    { id: "lively", label: "Lively" },
  ];

export const PHOTO_LOCATION_OPTIONS: { id: string; label: string }[] = [
  { id: "ask", label: "Ask" },
  { id: "keep", label: "Always keep" },
  { id: "remove", label: "Always remove" },
];
