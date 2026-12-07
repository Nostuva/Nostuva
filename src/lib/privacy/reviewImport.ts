import { importFileSize, pickedDocument } from "$lib/utils/androidDocuments";
import { notice } from "$runes";
import {
  getPrivacySettings,
  pathsCarryingLocation,
  photoCaptureDate,
  photoCarriesLocation,
  savePrivacySettings,
  treatPhotoForImport,
  type LocationChoice,
  type PrivacySettings,
} from "$lib/commands/privacy";
import { privacySettings } from "$lib/settings/privacySettings.svelte";
import { ensureMediaLocationPermission } from "./mediaLocationPermission";
import { locationPrompt } from "./locationPrompt.svelte";

const PHOTO_EXTENSIONS = /\.(jpe?g|png|webp|tiff?|heic|heif|avif|dng)$/i;

const MAX_VIDEO_BYTES_FOR_CAPTURE_DATE = 64 * 1024 * 1024;

export interface ImportSources {
  files?: File[];
  paths?: string[];
  onProgress?: (completed: number, total: number) => void;
  signal?: AbortSignal;
  onInspectionError?: (source: File | string) => void;
  reportSkipped?: boolean;
}

export interface ImportReview {
  files: File[];
  paths: string[];
  choice: LocationChoice | undefined;
  skipped: number;
  settings: PrivacySettings;
}

function mayCarryLocation(file: File): boolean {
  return file.type.startsWith("image/") || PHOTO_EXTENSIONS.test(file.name);
}

export function needsMediaLocationPermission(
  files: File[],
  paths: string[] = [],
): boolean {
  return (
    paths.length > 0 ||
    files.some(
      file =>
        mayCarryLocation(file) && pickedDocument(file)?.isDocument !== true,
    )
  );
}

function mayCarryCaptureDate(file: File): boolean {
  if (file.type.startsWith("video/")) {
    return importFileSize(file) <= MAX_VIDEO_BYTES_FOR_CAPTURE_DATE;
  }
  return mayCarryLocation(file);
}

function pluralPhotos(count: number): string {
  return count === 1 ? "1 photo" : `${count} photos`;
}

function skippedMessage(count: number): string {
  return `Skipped ${pluralPhotos(count)} that ${count === 1 ? "carries" : "carry"} a location`;
}

async function locatedFlags(
  files: File[],
  paths: string[],
  { onProgress, onInspectionError, signal }: ImportSources,
): Promise<{ files: (boolean | null)[]; paths: (boolean | null)[] }> {
  async function inspect(
    source: File | string,
    check: () => Promise<boolean>,
  ): Promise<boolean | null> {
    signal?.throwIfAborted();
    try {
      const result = await check();
      signal?.throwIfAborted();
      return result;
    } catch (error) {
      signal?.throwIfAborted();
      if (!onInspectionError) throw error;
      onInspectionError(source);
      return null;
    }
  }
  const fileFlags: (boolean | null)[] = [];
  const total = files.length + paths.length;
  for (const file of files) {
    fileFlags.push(
      await inspect(
        file,
        async () =>
          mayCarryLocation(file) && (await photoCarriesLocation(file)),
      ),
    );
    onProgress?.(fileFlags.length, total);
  }
  const pathFlags: (boolean | null)[] = [];
  if (onInspectionError) {
    for (const path of paths) {
      pathFlags.push(
        await inspect(path, async () =>
          Boolean((await pathsCarryingLocation([path]))[0]),
        ),
      );
      onProgress?.(files.length + pathFlags.length, total);
    }
  } else if (paths.length) {
    pathFlags.push(...(await pathsCarryingLocation(paths)));
    onProgress?.(total, total);
  }
  return { files: fileFlags, paths: pathFlags };
}

export async function reviewImport(
  sources: ImportSources,
): Promise<ImportReview> {
  const files = sources.files ?? [];
  const paths = sources.paths ?? [];
  const { signal, reportSkipped = true } = sources;
  signal?.throwIfAborted();
  const settings = await getPrivacySettings();
  signal?.throwIfAborted();
  const unreviewed: ImportReview = {
    files,
    paths,
    choice: undefined,
    skipped: 0,
    settings,
  };
  if (settings.strip_all_metadata) return unreviewed;
  if (settings.photo_location === "keep") {
    if (needsMediaLocationPermission(files, paths))
      await ensureMediaLocationPermission();
    signal?.throwIfAborted();
    return unreviewed;
  }
  if (settings.photo_location !== "ask") return unreviewed;

  const flags = await locatedFlags(files, paths, sources);
  signal?.throwIfAborted();
  const reviewed = {
    ...unreviewed,
    files: files.filter((_, index) => flags.files[index] !== null),
    paths: paths.filter((_, index) => flags.paths[index] !== null),
  };
  const located = [...flags.files, ...flags.paths].filter(Boolean).length;
  if (located === 0) return reviewed;

  const answer = await locationPrompt.ask(located, signal);
  signal?.throwIfAborted();
  if (!answer) {
    if (reportSkipped) notice.error(skippedMessage(located));
    return {
      ...unreviewed,
      files: files.filter((_, index) => flags.files[index] === false),
      paths: paths.filter((_, index) => flags.paths[index] === false),
      skipped: located,
    };
  }
  if (answer.choice === "keep" && needsMediaLocationPermission(files, paths))
    await ensureMediaLocationPermission();
  signal?.throwIfAborted();
  if (answer.remember) {
    const next = { ...settings, photo_location: answer.choice };
    await savePrivacySettings(next);
    privacySettings.adopt(next);
  }
  return { ...reviewed, choice: answer.choice };
}

export async function applyReviewTo(
  review: ImportReview,
  files: File[],
): Promise<File[]> {
  const { settings, choice } = review;
  const removes =
    settings.strip_all_metadata ||
    settings.photo_location === "remove" ||
    choice === "remove";
  if (!removes) return files;
  return Promise.all(
    files.map(file =>
      mayCarryLocation(file) ? treatPhotoForImport(file, choice) : file,
    ),
  );
}

export async function earliestCaptureDate(
  files: File[],
): Promise<number | null> {
  const dates: number[] = [];
  for (const file of files) {
    if (!mayCarryCaptureDate(file)) continue;
    const date = await photoCaptureDate(file, file.type);
    if (date !== null) dates.push(date);
  }
  return dates.length > 0 ? Math.min(...dates) : null;
}
