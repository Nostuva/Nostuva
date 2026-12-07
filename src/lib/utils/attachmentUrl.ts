import { type } from "@tauri-apps/plugin-os";

export function attachmentUrl(id: string): string {
  const osType = type();
  if (osType === "android" || osType === "windows") {
    return `http://attachment.localhost/${id}`;
  }
  return `attachment://localhost/${id}`;
}

export function attachmentThumbnailUrl(id: string, version = 0): string {
  return `${attachmentUrl(id)}?thumb=${version}`;
}

export function noteImageSrc(src: string): string {
  const match = src.match(
    /^(?:attachment:\/\/(?:localhost\/)?|http:\/\/attachment\.localhost\/)([0-9a-fA-F]+)(\?.*)?$/,
  );
  return match ? `${attachmentUrl(match[1])}${match[2] ?? ""}` : src;
}

// Never hand the protocol URL to <audio>: Android WebView fails every Range request above byte 0 (net::ERR_FAILED), which Ogg duration probing and seeking issue.
export async function loadVoicePlayback(
  id: string,
): Promise<{ src: string; release: () => void }> {
  const osType = type();
  const playsOggOpusNatively = osType === "android" || osType === "ios";
  const query = playsOggOpusNatively ? "" : "?playback=wav";
  const response = await fetch(`${attachmentUrl(id)}${query}`);
  if (!response.ok) {
    throw new Error(`Audio request failed with status ${response.status}`);
  }
  const src = URL.createObjectURL(await response.blob());
  return { src, release: () => URL.revokeObjectURL(src) };
}
