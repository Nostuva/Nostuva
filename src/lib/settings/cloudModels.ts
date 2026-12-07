import type { CloudModel } from "$lib/commands/settings";

/** One entry of OpenRouter's public model list, as `list_cloud_models` returns it. */
export interface ListedModel {
  id: string;
  name: string;
  inputs: string[];
  structured: boolean;
  json_schema: boolean;
  prompt_price: string;
  completion_price: string;
}

export type ModelInput = "image" | "text" | "file" | "audio" | "video";

const INPUT_NAMES: Record<ModelInput, string> = {
  image: "images",
  text: "text",
  file: "files",
  audio: "audio",
  video: "video",
};

export function inputName(input: ModelInput): string {
  return INPUT_NAMES[input];
}

/** A listed price in dollars per token, or null when OpenRouter gives none (routers list -1). */
export function price(raw: string): number | null {
  const value = raw.trim() === "" ? NaN : Number(raw);
  return Number.isFinite(value) && value >= 0 ? value : null;
}

export function isFree(model: ListedModel): boolean {
  return (
    model.id.endsWith(":free") ||
    (price(model.prompt_price) === 0 && price(model.completion_price) === 0)
  );
}

function perMillion(perToken: number): string {
  const dollars = perToken * 1_000_000;
  return `$${dollars < 1 ? dollars.toFixed(3).replace(/0$/, "") : dollars.toFixed(2)}`;
}

export function priceLabel(model: ListedModel): string {
  if (isFree(model)) return "Free";
  const prompt = price(model.prompt_price);
  const completion = price(model.completion_price);
  if (prompt === null || completion === null) return "Price varies";
  return `${perMillion(prompt)} in · ${perMillion(completion)} out per 1M tokens`;
}

/** Models that read `input` (any input when null) and answer in the structured form tagging needs, matching `query`. */
export function modelsFor(
  models: readonly ListedModel[],
  input: ModelInput | null,
  query = "",
): ListedModel[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return models.filter(
    model =>
      model.structured &&
      (input === null || model.inputs.includes(input)) &&
      words.every(
        word =>
          model.id.toLowerCase().includes(word) ||
          model.name.toLowerCase().includes(word),
      ),
  );
}

export function toCloudModel(model: ListedModel): CloudModel {
  return { id: model.id, inputs: model.inputs, json_schema: model.json_schema };
}

export type ModelCheck =
  | { ok: true; model: CloudModel; listed: ListedModel }
  | { ok: false; message: string };

/** Checks a typed model ID against the list before it is saved. */
export function checkModelId(
  models: readonly ListedModel[],
  rawId: string,
  input: ModelInput | null,
): ModelCheck {
  const id = rawId.trim();
  if (!id) return { ok: false, message: "Enter a model ID." };
  const listed = models.find(model => model.id === id);
  if (!listed)
    return {
      ok: false,
      message: `${id} isn't on OpenRouter's model list. Check the ID on openrouter.ai/models.`,
    };
  if (!listed.structured)
    return {
      ok: false,
      message: `${listed.name} can't return tags in the structured form Nostuva needs.`,
    };
  if (input && !listed.inputs.includes(input))
    return {
      ok: false,
      message: `${listed.name} can't read ${inputName(input)}.`,
    };
  return { ok: true, model: toCloudModel(listed), listed };
}
