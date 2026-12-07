// Search text stays in memory: URLs, and so the WebView history, carry only an opaque token.
export const SEARCH_PARAM = "s";

/** Far above a session's back stack, so Back to an earlier search still finds its text. */
export const REMEMBERED_SEARCHES = 256;

const textsByToken = new Map<string, string[]>();
const tokenByKey = new Map<string, string>();

function newToken(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(8));
  return Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join("");
}

function touch(token: string, texts: string[]) {
  textsByToken.delete(token);
  textsByToken.set(token, texts);
  while (textsByToken.size > REMEMBERED_SEARCHES) {
    const [oldest, oldTexts] = textsByToken.entries().next().value!;
    textsByToken.delete(oldest);
    tokenByKey.delete(JSON.stringify(oldTexts));
  }
}

export function searchToken(blockTexts: string[]): string {
  const texts = [...blockTexts];
  const key = JSON.stringify(texts);
  const token = tokenByKey.get(key) ?? newToken();
  tokenByKey.set(key, token);
  touch(token, texts);
  return token;
}

/** The searched block texts, or none when the token is from an earlier run or was evicted. */
export function urlBlockTexts(url: URL): string[] {
  const token = url.searchParams.get(SEARCH_PARAM);
  const texts = token ? textsByToken.get(token) : undefined;
  if (!token || !texts) return [];
  touch(token, texts);
  return [...texts];
}
