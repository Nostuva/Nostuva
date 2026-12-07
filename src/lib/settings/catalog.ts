import { type as osType } from "@tauri-apps/plugin-os";
import { linkFetchingLabel } from "../links/captureState";
import { WRITING_OPTIONS } from "../components/Note/extensions/textStyle/writingOptions";
import { MEMORY_LAYOUTS } from "../utils/memoryLayout";
import {
  CONCURRENCY_OPTIONS,
  NOTE_SCENE_PACE_OPTIONS,
  PHOTO_LOCATION_OPTIONS,
  PRODUCERS,
  SCENE_MOTION_OPTIONS,
} from "./options";
import { CLOUD_KIND_ROWS } from "./cloudKinds";
import { placeHref, SETTINGS_INDEX, type PlaceId } from "./places";

export type SettingKind = "toggle" | "choice" | "action" | "link";

export type SettingGroup = PlaceId;

export interface SettingOption {
  id: string;
  label: string;
}

export interface SettingDescriptor {
  id: string;
  label: string;
  place: SettingGroup;
  anchor: string;
  keywords: string[];
  kind: SettingKind;
  options?: SettingOption[];
}

export const SETTING_IDS = {
  analyzeOnImport: "analyze-on-import",
  cloudTagging: "cloud-ai-tagging",
  cloudKey: "openrouter-key",
  cloudModel: "cloud-model",
  cloudDataCollection: "cloud-data-collection",
  cloudPdfOcr: "cloud-pdf-ocr",
  concurrency: "analyses-at-once",
  analysisStatus: "analysis-status",
  onDeviceModels: "on-device-models",
  linkFetching: "fetch-link-details",
  photoLocation: "photo-location",
  stripMetadata: "strip-metadata",
  onlyOnWifi: "only-on-wifi",
  sync: "sync",
  trustedDevices: "trusted-devices",
  exportBackup: "export-backup",
  restoreBackup: "restore-backup",
  trash: "trash",
  softwareUpdate: "software-update",
  saveDiagnostics: "save-diagnostics",
  traceMode: "trace-mode",
  sendCrashReports: "send-crash-reports",
  openLogsFolder: "open-logs-folder",
  sourceCode: "source-code",
  imageLights: "image-lights",
  videoLights: "video-lights",
  cleanCopies: "clean-copies",
  layout: "layout",
  countdownScene: "countdown-scene",
  countdownSceneMotion: "countdown-scene-motion",
  spellCheck: "spell-check",
  spellingLanguage: "spelling-language",
  writingFont: "writing-font",
  writingSize: "writing-size",
  writingLineSpacing: "line-spacing",
  writingParagraphSpacing: "paragraph-spacing",
  writingLineWidth: "line-width",
  noteScene: "note-scene",
  noteScenePace: "note-scene-pace",
} as const;

export function settingAvailable(
  id: string | undefined,
  platform: string,
): boolean {
  if (
    ["android", "ios"].includes(platform) &&
    id === SETTING_IDS.openLogsFolder
  )
    return false;
  return platform !== "ios" || id !== SETTING_IDS.onlyOnWifi;
}

export function producerSettingId(producerId: string): string {
  return `producer-${producerId}`;
}

const PRODUCER_DESCRIPTORS: SettingDescriptor[] = PRODUCERS.map(producer => ({
  id: producerSettingId(producer.id),
  label: producer.name,
  place: "analysis",
  anchor: producerSettingId(producer.id),
  keywords: ["on-device analysis", "producer", producer.id],
  kind: "toggle",
}));

function writingChoices(key: keyof typeof WRITING_OPTIONS): SettingOption[] {
  return WRITING_OPTIONS[key].map(option => ({
    id: option.id,
    label: option.label,
  }));
}

export const CATALOG: SettingDescriptor[] = [
  {
    id: SETTING_IDS.analyzeOnImport,
    label: "Analyze on import",
    place: "analysis",
    anchor: SETTING_IDS.analyzeOnImport,
    keywords: ["analysis", "auto", "enrich", "images", "import"],
    kind: "toggle",
  },
  ...PRODUCER_DESCRIPTORS,
  ...CLOUD_KIND_ROWS.map((row): SettingDescriptor => ({
    id: row.id,
    label: `Cloud AI for ${sentenceCase(row.title)}`,
    place: "analysis",
    anchor: row.id,
    keywords: [
      "cloud",
      "ai",
      "openrouter",
      "tags",
      "description",
      ...row.keywords,
    ],
    kind: "toggle",
  })),
  {
    id: SETTING_IDS.cloudPdfOcr,
    label: "Read PDFs with Mistral OCR ($2 per 1,000 pages)",
    place: "analysis",
    anchor: SETTING_IDS.cloudPdfOcr,
    keywords: ["cloud", "ai", "pdf", "ocr", "scan", "mistral", "price"],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.cloudDataCollection,
    label: "Allow providers that may keep data",
    place: "analysis",
    anchor: SETTING_IDS.cloudDataCollection,
    keywords: ["cloud", "ai", "privacy", "data", "retention", "training"],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.cloudKey,
    label: "OpenRouter API key",
    place: "analysis",
    anchor: "openrouter-key",
    keywords: ["cloud", "ai", "key", "secret", "provider", "token"],
    kind: "action",
  },
  {
    id: SETTING_IDS.cloudModel,
    label: "Main cloud model",
    place: "analysis",
    anchor: SETTING_IDS.cloudModel,
    keywords: ["cloud", "ai", "model", "gpt", "gemma", "openrouter", "free"],
    kind: "action",
  },
  {
    id: SETTING_IDS.concurrency,
    label: "Analyses at once",
    place: "analysis",
    anchor: SETTING_IDS.concurrency,
    keywords: ["concurrent", "parallel", "jobs", "speed"],
    kind: "choice",
    options: CONCURRENCY_OPTIONS.map(count => ({
      id: String(count),
      label: String(count),
    })),
  },
  {
    id: SETTING_IDS.analysisStatus,
    label: "Analysis status",
    place: "analysis",
    anchor: SETTING_IDS.analysisStatus,
    keywords: ["pending", "running", "completed", "failed", "process"],
    kind: "action",
  },
  {
    id: SETTING_IDS.onDeviceModels,
    label: "On-device models",
    place: "analysis",
    anchor: SETTING_IDS.onDeviceModels,
    keywords: ["download", "re-download", "files", "ai"],
    kind: "action",
  },
  {
    id: SETTING_IDS.linkFetching,
    get label() {
      return linkFetchingLabel(currentPlatform());
    },
    place: "privacy",
    anchor: SETTING_IDS.linkFetching,
    keywords: ["link", "capture", "screenshot", "fetch", "page", "privacy"],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.photoLocation,
    label: "Photo location",
    place: "privacy",
    anchor: SETTING_IDS.photoLocation,
    keywords: [
      "privacy",
      "gps",
      "geotag",
      "where taken",
      "exif",
      "photos",
      "import",
      "ask",
      "keep",
      "remove",
    ],
    kind: "choice",
    options: PHOTO_LOCATION_OPTIONS,
  },
  {
    id: SETTING_IDS.stripMetadata,
    label: "Remove metadata from photos",
    place: "privacy",
    anchor: SETTING_IDS.stripMetadata,
    keywords: [
      "privacy",
      "exif",
      "xmp",
      "iptc",
      "strip",
      "camera",
      "gps",
      "location",
      "photos",
      "import",
    ],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.onlyOnWifi,
    label: "Only on Wi-Fi",
    place: "devices",
    anchor: SETTING_IDS.onlyOnWifi,
    keywords: ["wifi", "network", "mobile data", "cellular", "transfers"],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.sync,
    label: "Sync",
    place: "devices",
    anchor: SETTING_IDS.sync,
    keywords: ["sync now", "relay", "recovery phrase", "identity", "backup"],
    kind: "link",
  },
  {
    id: SETTING_IDS.trustedDevices,
    label: "Trusted devices",
    place: "devices",
    anchor: SETTING_IDS.trustedDevices,
    keywords: ["devices", "linked", "removed", "remove"],
    kind: "link",
  },
  {
    id: SETTING_IDS.exportBackup,
    label: "Export backup",
    place: "backup",
    anchor: SETTING_IDS.exportBackup,
    keywords: ["backup", "archive", "password", "save"],
    kind: "action",
  },
  {
    id: SETTING_IDS.restoreBackup,
    label: "Choose backup to restore",
    place: "backup",
    anchor: SETTING_IDS.restoreBackup,
    keywords: ["backup", "restore", "import", "archive", "replace"],
    kind: "action",
  },
  {
    id: SETTING_IDS.trash,
    label: "Trash",
    place: "trash",
    anchor: SETTING_IDS.trash,
    keywords: ["deleted", "restore", "empty trash", "30 days"],
    kind: "link",
  },
  {
    id: SETTING_IDS.softwareUpdate,
    label: "Software update",
    place: "about",
    anchor: SETTING_IDS.softwareUpdate,
    keywords: ["update", "version", "check", "install", "download"],
    kind: "action",
  },
  {
    id: SETTING_IDS.sendCrashReports,
    label: "Send crash reports",
    place: "privacy",
    anchor: SETTING_IDS.sendCrashReports,
    keywords: ["crash", "privacy", "diagnostics", "glitchtip"],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.traceMode,
    label: "Trace mode",
    place: "about",
    anchor: SETTING_IDS.traceMode,
    keywords: [
      "trace",
      "verbose",
      "diagnostics",
      "performance",
      "flight recorder",
    ],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.saveDiagnostics,
    label: "Save diagnostics",
    place: "about",
    anchor: SETTING_IDS.saveDiagnostics,
    keywords: ["logs", "debug", "report", "problem", "zip"],
    kind: "action",
  },
  {
    id: SETTING_IDS.openLogsFolder,
    label: "Open logs folder",
    place: "about",
    anchor: SETTING_IDS.openLogsFolder,
    keywords: ["logs", "debug", "folder"],
    kind: "action",
  },
  {
    id: SETTING_IDS.sourceCode,
    label: "Source code",
    place: "about",
    anchor: SETTING_IDS.sourceCode,
    keywords: ["source-available", "license", "licence", "github", "fsl"],
    kind: "action",
  },
  {
    id: SETTING_IDS.imageLights,
    label: "Image lights",
    place: "display",
    anchor: SETTING_IDS.imageLights,
    keywords: ["media", "photos", "videos"],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.videoLights,
    label: "Video lights",
    place: "display",
    anchor: SETTING_IDS.videoLights,
    keywords: ["media", "photos", "videos"],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.cleanCopies,
    label: "Leave metadata out of copies",
    place: "privacy",
    anchor: SETTING_IDS.cleanCopies,
    keywords: ["media", "photos", "videos"],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.layout,
    label: "Layout",
    place: "display",
    anchor: SETTING_IDS.layout,
    keywords: ["compact", "normal", "wide", "grid", "density", "columns"],
    kind: "choice",
    options: MEMORY_LAYOUTS.map(layout => ({
      id: layout.id,
      label: layout.label,
    })),
  },
  {
    id: SETTING_IDS.countdownScene,
    label: "Living scene on counters",
    place: "display",
    anchor: SETTING_IDS.countdownScene,
    keywords: [
      "background",
      "countdowns",
      "days since",
      "room",
      "stone garden",
      "scene",
      "animation",
      "off",
      "still",
    ],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.countdownSceneMotion,
    label: "Counter scene motion",
    place: "display",
    anchor: SETTING_IDS.countdownSceneMotion,
    keywords: [
      "countdown",
      "scene",
      "motion",
      "animation",
      "calm",
      "still",
      "full",
    ],
    kind: "choice",
    options: SCENE_MOTION_OPTIONS.map(option => ({ ...option })),
  },
  {
    id: SETTING_IDS.spellCheck,
    label: "Spell check",
    place: "writing",
    anchor: SETTING_IDS.spellCheck,
    keywords: ["spelling", "dictionary", "misspelt", "checker", "notes"],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.spellingLanguage,
    label: "Spelling language",
    place: "writing",
    anchor: SETTING_IDS.spellingLanguage,
    keywords: ["dictionary", "spell check", "device", "language"],
    kind: "choice",
    options: [{ id: "device", label: "Device language" }],
  },
  {
    id: SETTING_IDS.writingFont,
    label: "Font",
    place: "writing",
    anchor: SETTING_IDS.writingFont,
    keywords: ["writing", "notes", "typeface", "serif", "sans", "mono", "text"],
    kind: "choice",
    options: writingChoices("fontFamily"),
  },
  {
    id: SETTING_IDS.writingSize,
    label: "Size",
    place: "writing",
    anchor: SETTING_IDS.writingSize,
    keywords: ["writing", "notes", "font size", "text", "bigger", "smaller"],
    kind: "choice",
    options: writingChoices("fontSize"),
  },
  {
    id: SETTING_IDS.writingLineSpacing,
    label: "Line spacing",
    place: "writing",
    anchor: SETTING_IDS.writingLineSpacing,
    keywords: ["writing", "notes", "line height", "leading", "text"],
    kind: "choice",
    options: writingChoices("lineHeight"),
  },
  {
    id: SETTING_IDS.writingParagraphSpacing,
    label: "Paragraph spacing",
    place: "writing",
    anchor: SETTING_IDS.writingParagraphSpacing,
    keywords: ["writing", "notes", "gap", "between paragraphs", "text"],
    kind: "choice",
    options: writingChoices("paragraphSpacing"),
  },
  {
    id: SETTING_IDS.writingLineWidth,
    label: "Line width",
    place: "writing",
    anchor: SETTING_IDS.writingLineWidth,
    keywords: [
      "writing",
      "notes",
      "measure",
      "column",
      "narrow",
      "wide",
      "text",
    ],
    kind: "choice",
    options: writingChoices("lineWidth"),
  },
  {
    id: SETTING_IDS.noteScene,
    label: "Scene behind notes",
    place: "display",
    anchor: SETTING_IDS.noteScene,
    keywords: [
      "scene",
      "backdrop",
      "background",
      "notes",
      "drawings",
      "figures",
    ],
    kind: "toggle",
  },
  {
    id: SETTING_IDS.noteScenePace,
    label: "Note scene pace",
    place: "display",
    anchor: SETTING_IDS.noteScenePace,
    keywords: [
      "scene",
      "backdrop",
      "background",
      "notes",
      "speed",
      "drawing",
      "slow",
      "fast",
    ],
    kind: "choice",
    options: NOTE_SCENE_PACE_OPTIONS.map(option => ({ ...option })),
  },
];

function currentPlatform(): string {
  try {
    return osType();
  } catch {
    return "";
  }
}

function words(text: string): string[] {
  return text
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);
}

function wordStartSuffixes(text: string): string[] {
  const parts = words(text);
  return parts.map((_, index) => parts.slice(index).join(""));
}

export const MATCH_TIER = { labelPrefix: 0, wordStart: 1, keyword: 2 } as const;

export interface Labelled {
  label: string;
  keywords: readonly string[];
}

export function searchNeedle(query: string): string {
  return words(query).join("");
}

export function matchTier(entry: Labelled, needle: string): number | null {
  if (words(entry.label).join("").startsWith(needle)) {
    return MATCH_TIER.labelPrefix;
  }
  if (wordStartSuffixes(entry.label).some(tail => tail.startsWith(needle))) {
    return MATCH_TIER.wordStart;
  }
  const inKeywords = entry.keywords.some(keyword =>
    wordStartSuffixes(keyword).some(tail => tail.startsWith(needle)),
  );
  return inKeywords ? MATCH_TIER.keyword : null;
}

export function rankLabelled<T extends Labelled>(
  query: string,
  entries: readonly T[],
): T[] {
  const needle = searchNeedle(query);
  if (!needle) return [];
  return entries
    .map((entry, order) => ({ entry, order, rank: matchTier(entry, needle) }))
    .filter(
      (match): match is { entry: T; order: number; rank: number } =>
        match.rank !== null,
    )
    .sort((a, b) => a.rank - b.rank || a.order - b.order)
    .map(match => match.entry);
}

export function rankSettings<T extends SettingDescriptor>(
  query: string,
  entries: readonly T[],
): T[] {
  return rankLabelled(query, entries);
}

export function settingHref(entry: SettingDescriptor): string {
  return placeHref(entry.place, entry.anchor);
}

/** "Notes and links" reads "notes and links" mid-sentence; an acronym such as "PDFs" keeps its capitals. */
function sentenceCase(title: string): string {
  return /^[A-Z]{2}/.test(title)
    ? title
    : title[0].toLowerCase() + title.slice(1);
}

const RETIRED_PLACES: Readonly<Record<string, PlaceId>> = {
  [`${SETTINGS_INDEX}/scene`]: "display",
};

export function settingAnchor(url: URL): string {
  try {
    return decodeURIComponent(url.hash.slice(1));
  } catch {
    return "";
  }
}

export function movedSettingHref(url: URL): string | null {
  if (!url.pathname.startsWith(SETTINGS_INDEX)) return null;
  const anchor = settingAnchor(url);
  const entry = anchor ? CATALOG.find(item => item.anchor === anchor) : null;
  if (entry) {
    const href = settingHref(entry);
    return href.startsWith(`${url.pathname}#`) ? null : href;
  }
  const place = RETIRED_PLACES[url.pathname];
  return place ? placeHref(place) : null;
}
