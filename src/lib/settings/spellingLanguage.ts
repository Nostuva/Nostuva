export function spellingLanguageLabel(tag: string): string {
  try {
    return (
      new Intl.DisplayNames(["en"], {
        type: "language",
        languageDisplay: "standard",
      }).of(tag.replaceAll("_", "-")) ?? tag
    );
  } catch {
    return tag;
  }
}
