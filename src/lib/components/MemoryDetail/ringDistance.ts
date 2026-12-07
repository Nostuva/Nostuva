export function ringDistance(a: Float32Array, b: Float32Array): number {
  let difference = 0;
  let energy = 0;
  for (let index = 0; index < a.length; index++) {
    difference += Math.abs(a[index] - b[index]);
    energy += Math.max(a[index], b[index]);
  }
  return energy > 0 ? difference / energy : 0;
}
