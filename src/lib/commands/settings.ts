import { invoke } from "@tauri-apps/api/core";
import type { ListedModel } from "$lib/settings/cloudModels";
import type { LibraryKind } from "$lib/settings/cloudOffer";

export interface CloudModel {
  id: string;
  inputs: string[];
  json_schema: boolean;
}

export interface CloudKindSetting {
  enabled: boolean;
  model: CloudModel | null;
  /** Set by Rust when the row is switched on; memories saved since then are analysed. */
  since?: number | null;
  /** Set by Rust when the person accepts the library offer. */
  include_existing?: boolean;
}

export type CloudKind = "photos" | "notes_links" | "pdfs" | "voice" | "video";

export interface CloudAiConfig {
  api_key?: string;
  main_model: CloudModel | null;
  allow_data_collection: boolean;
  photos: CloudKindSetting;
  notes_links: CloudKindSetting;
  pdfs: CloudKindSetting;
  voice: CloudKindSetting;
  video: CloudKindSetting;
  /** Read PDFs with Mistral OCR ($2 per 1,000 pages) instead of the free converter. */
  pdf_ocr: boolean;
}

export interface EnrichmentSettings {
  auto_enrich_on_import: boolean;
  enabled_producers: string[];
  max_concurrent_jobs: number;
  cloud_ai: CloudAiConfig;
}

export interface EnrichmentSettingsView extends EnrichmentSettings {
  has_openrouter_key: boolean;
  cloud_pause: string | null;
}

export const DEFAULT_SETTINGS: EnrichmentSettings = {
  auto_enrich_on_import: true,
  enabled_producers: ["color", "embedding", "ocr", "tag_synthesis"],
  max_concurrent_jobs: 2,
  cloud_ai: {
    main_model: null,
    allow_data_collection: false,
    photos: { enabled: false, model: null },
    notes_links: { enabled: false, model: null },
    pdfs: { enabled: false, model: null },
    voice: { enabled: false, model: null },
    video: { enabled: false, model: null },
    pdf_ocr: false,
  },
};

export async function getEnrichmentSettings(): Promise<EnrichmentSettingsView> {
  return invoke("get_enrichment_settings");
}

export async function saveEnrichmentSettings(
  settings: EnrichmentSettings,
): Promise<void> {
  return invoke("save_enrichment_settings", { settings });
}

export async function clearOpenrouterApiKey(): Promise<void> {
  return invoke("clear_openrouter_api_key");
}

export async function listCloudModels(refresh = false): Promise<ListedModel[]> {
  return invoke("list_cloud_models", { refresh });
}

export function cloudLibraryOffer(): Promise<LibraryKind[]> {
  return invoke("cloud_library_offer");
}

export function analyseExistingLibrary(kinds: CloudKind[]): Promise<void> {
  return invoke("analyse_existing_library", { kinds });
}

export function stopLibraryAnalysis(): Promise<void> {
  return invoke("stop_library_analysis");
}
