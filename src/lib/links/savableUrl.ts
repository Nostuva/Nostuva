export function savableUrl(text: string): string | null {
  const value = text.trim();
  if (!value || value.length > 8192 || /\s|\p{Cc}/u.test(value)) return null;
  try {
    const url = new URL(value);
    return (url.protocol === "http:" || url.protocol === "https:") &&
      !url.username &&
      !url.password
      ? url.href
      : null;
  } catch {
    return null;
  }
}
