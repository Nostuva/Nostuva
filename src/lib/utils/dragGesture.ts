export function rubberBand(distance: number, extent: number) {
  if (distance >= 0) return distance;
  const limit = Math.max(1, extent * 0.18);
  return -limit * (1 - 1 / (1 + Math.abs(distance) / limit));
}

export function shouldDismiss(
  distance: number,
  extent: number,
  velocity: number,
  fraction: number,
) {
  return distance > extent * fraction || (distance > 8 && velocity > 0.5);
}

export function createDragVelocity() {
  let samples: { position: number; time: number }[] = [];
  return {
    start(position: number, time: number) {
      samples = [{ position, time }];
    },
    move(position: number, time: number) {
      samples = samples.filter(sample => time - sample.time <= 80);
      samples.push({ position, time });
    },
    at(time: number) {
      const first = samples[0];
      const last = samples.at(-1);
      if (!first || !last || time - last.time > 100 || last.time <= first.time)
        return 0;
      return (last.position - first.position) / (last.time - first.time);
    },
  };
}
