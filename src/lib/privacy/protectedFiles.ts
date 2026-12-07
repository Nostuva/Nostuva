import { applyReviewTo, reviewImport } from "./reviewImport";

const NOT_CHOSEN =
  "Not saved. Choose what to do with the location in your photos, or remove them from the list.";

export async function reviewProtectedFiles(files: File[]): Promise<File[]> {
  const review = await reviewImport({ files });
  if (review.skipped > 0) throw NOT_CHOSEN;
  return applyReviewTo(review, files);
}
