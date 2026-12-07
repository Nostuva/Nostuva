import type { CloudAiConfig, CloudKind } from "$lib/commands/settings";
import { isFree, price, type ListedModel } from "./cloudModels";

export interface LibraryKind {
  kind: CloudKind;
  /** Memories saved before the row went on that were never analysed. */
  existing: number;
  /** Older memories still waiting while an accepted offer runs. */
  analysing: number;
}

// ponytail: typical sizes, not measured per memory; a PDF's pages or a recording's length would sharpen it.
const TOKENS_PER_MEMORY: Record<CloudKind, number> = {
  photos: 1_300,
  notes_links: 1_500,
  pdfs: 4_000,
  voice: 3_000,
  video: 7_800,
};
const ANSWER_TOKENS = 300;

/** Rough dollars to analyse the offered memories with each row's model, or null when a model has no listed price. */
export function estimateCost(
  offer: readonly LibraryKind[],
  cloud: CloudAiConfig,
  models: readonly ListedModel[],
): number | null {
  let total = 0;
  for (const { kind, existing } of offer) {
    if (existing === 0) continue;
    const id = (cloud[kind].model ?? cloud.main_model)?.id;
    const model = models.find(listed => listed.id === id);
    if (!model) return null;
    if (isFree(model)) continue;
    const prompt = price(model.prompt_price);
    const completion = price(model.completion_price);
    if (prompt === null || completion === null) return null;
    total +=
      existing *
      (TOKENS_PER_MEMORY[kind] * prompt + ANSWER_TOKENS * completion);
  }
  return total;
}

export function costLabel(dollars: number | null): string {
  if (dollars === null) return "an unknown amount";
  if (dollars === 0) return "nothing (free models have daily limits)";
  if (dollars < 0.01) return "less than $0.01";
  return `about $${dollars.toFixed(2)}`;
}
