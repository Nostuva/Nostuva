const PDF_THUMBNAIL_MIN_WIDTH = 320;
const PDF_THUMBNAIL_MAX_WIDTH = 960;

export function pdfThumbnailScale(
  width: number,
  height: number,
  targetWidth: number,
) {
  return Math.min(4, targetWidth / width, 1280 / Math.max(width, height));
}

export function pdfThumbnailWidth(
  cardWidth: number,
  pixelRatio: number,
): number {
  const wanted = Math.round(cardWidth * pixelRatio);
  return Math.min(
    PDF_THUMBNAIL_MAX_WIDTH,
    Math.max(PDF_THUMBNAIL_MIN_WIDTH, wanted),
  );
}
