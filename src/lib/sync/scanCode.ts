import {
  Format,
  cancel,
  requestPermissions,
  scan,
} from "@tauri-apps/plugin-barcode-scanner";

/** Scans a QR code with the back camera; null when the user cancels or denies the camera. */
export async function scanQrCode(): Promise<string | null> {
  if ((await requestPermissions()) !== "granted") return null;
  document.documentElement.classList.add("nk-scanning");
  try {
    const scanned = await scan({ windowed: true, formats: [Format.QRCode] });
    return scanned.content;
  } catch {
    return null;
  } finally {
    document.documentElement.classList.remove("nk-scanning");
  }
}

export async function cancelScan(): Promise<void> {
  await cancel().catch(() => {});
}
