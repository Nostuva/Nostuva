import type { CloudKind } from "$lib/commands/settings";
import type { ModelInput } from "./cloudModels";

export interface CloudKindRow {
  kind: CloudKind;
  /** Setting id and page anchor of the row's switch. */
  id: string;
  title: string;
  /** What a model must read to analyse this kind. */
  input: ModelInput;
  /** Exactly what leaves the device for one memory of this kind. */
  sends: string;
  keywords: string[];
}

export const CLOUD_KIND_ROWS: CloudKindRow[] = [
  {
    kind: "photos",
    id: "cloud-ai-tagging",
    title: "Photos",
    input: "image",
    sends: "Only the image is sent, nothing else from the memory.",
    keywords: ["photos", "images", "vlm"],
  },
  {
    kind: "notes_links",
    id: "cloud-ai-notes-links",
    title: "Notes and links",
    input: "text",
    sends:
      "A note's title and text are sent. For a link, its title, address and the page text Nostuva saved are sent. Your own description and tags stay on your device.",
    keywords: ["notes", "links", "text", "web pages"],
  },
  {
    kind: "pdfs",
    id: "cloud-ai-pdfs",
    title: "PDFs",
    input: "text",
    sends:
      "The PDF file is sent, without its name. OpenRouter turns it into text with its free converter (run by Cloudflare), or with Mistral OCR when that's on, then your model reads the text.",
    keywords: ["pdf", "documents", "files"],
  },
  {
    kind: "voice",
    id: "cloud-ai-voice",
    title: "Voice",
    input: "audio",
    sends:
      "The recording or audio file is sent, up to 10 MB (about 20 minutes), and nothing else from the memory. The copy sent is rebuilt from the sound alone, so details stored inside the file, such as tags, cover art, a location or the device, are left out; your file is not changed. Ogg Opus, MP3, AAC, M4A (as its AAC sound) and WAV files are sent; FLAC and AIFF files aren't yet. Only tags and a short description come back; no transcript is kept. Recordings are Ogg files, which Google Gemini models read; some others, such as OpenAI's, don't.",
    keywords: ["voice", "recordings", "audio", "memos"],
  },
  {
    kind: "video",
    id: "cloud-ai-video",
    title: "Video",
    input: "image",
    sends:
      "Six still frames from the video are sent, never the video itself or its sound, and nothing else from the memory. Nostuva takes the frames while the app is open.",
    keywords: ["video", "videos", "frames", "clips"],
  },
];
