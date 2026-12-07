import { invoke } from "@tauri-apps/api/core";

export interface EnrichmentStats {
  pending: number;
  running: number;
  completed: number;
  failed: number;
  total: number;
}

export interface SignalData {
  id: string;
  signal_type: string;
  producer: string;
  confidence: number | null;
  data: Record<string, unknown>;
  version: string | null;
  created_at: number;
}

export interface AutoTag {
  tag_name: string;
  tag_key: string;
  added_by: "auto";
  confidence: number | null;
  source: string | null;
}

export interface SearchResultItem {
  memory_id: string;
  score: number;
  match_sources: string[];
}

export async function enrichMemoryManual(
  memoryId: string,
  jobTypes: string[],
): Promise<string[]> {
  return invoke("enrich_memory_manual", {
    memoryId,
    jobTypes,
  });
}

export async function processPendingEnrichments(
  limit?: number,
): Promise<number> {
  return invoke("process_pending_enrichments", { limit });
}

export async function getAnalysisEnabled(): Promise<boolean> {
  return invoke("get_analysis_enabled");
}

export async function getEnrichmentStatus(): Promise<EnrichmentStats> {
  return invoke("get_enrichment_status");
}

export async function cancelEnrichment(memoryId: string): Promise<number> {
  return invoke("cancel_enrichment", { memoryId });
}

export async function getMemorySignals(
  memoryId: string,
): Promise<SignalData[]> {
  return invoke("get_memory_signals", { memoryId });
}

export async function getMemoryAutoTags(memoryId: string): Promise<AutoTag[]> {
  return invoke("get_memory_auto_tags", { memoryId });
}

export async function searchByColorHex(
  hexColor: string,
  limit?: number,
): Promise<SearchResultItem[]> {
  return invoke("search_by_color_hex", { hexColor, limit });
}

export async function semanticSearch(
  query: string,
  limit?: number,
): Promise<SearchResultItem[]> {
  return invoke("semantic_search", { query, limit });
}

export async function findSimilar(
  memoryId: string,
  limit?: number,
): Promise<SearchResultItem[]> {
  return invoke("find_similar", { memoryId, limit });
}

export async function extractTextOcr(
  memoryId: string,
): Promise<Record<string, unknown>> {
  return invoke("extract_text_ocr", { memoryId });
}

export interface ImageAnalysisStep {
  job_type: string;
  status: string;
  error: string | null;
  completed_at: number | null;
}

export function imageAnalysisDetails(memoryId: string): Promise<{
  text: string | null;
  steps: ImageAnalysisStep[];
}> {
  return invoke("image_analysis_details", { memoryId });
}

export interface CloudDescription {
  text: string | null;
  model: string | null;
  waiting: boolean;
  failed: string | null;
}

export function cloudDescription(memoryId: string): Promise<CloudDescription> {
  return invoke("cloud_description", { memoryId });
}

export function removeCloudDescription(memoryId: string): Promise<void> {
  return invoke("remove_cloud_description", { memoryId });
}
