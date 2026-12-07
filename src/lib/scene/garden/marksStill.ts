import { shownWeights, type Marks } from "./schedule";

export function markOverlay(
  layers: readonly ImageData[],
  evening: boolean,
  marks: Marks,
): ImageData {
  const [emptyA, emptyE, fullA, fullE, masksA, masksE] = layers;
  const empty = evening ? emptyE : emptyA;
  const full = evening ? fullE : fullA;
  const masks = evening ? masksE : masksA;
  const shown = shownWeights(marks, marks);
  const out = new ImageData(empty.width, empty.height);
  for (let i = 0; i < out.data.length; i += 4) {
    const index = masks.data[i];
    const weight = (masks.data[i + 1] / 255) * (shown[index] ?? 0);
    for (let c = 0; c < 3; c++) {
      const e = empty.data[i + c];
      out.data[i + c] = Math.round(e + (full.data[i + c] - e) * weight);
    }
    out.data[i + 3] = masksA.data[i + 3];
  }
  return out;
}
