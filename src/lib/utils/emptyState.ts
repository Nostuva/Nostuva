export const SEMANTIC_PENDING = "Searching for meaning…";

export const NO_RESULTS = {
  title: "Nothing matches yet.",
  hint: "Try another word or a tag.",
} as const;

export function isPhonePlatform(platform: string): boolean {
  return platform === "android" || platform === "ios";
}
