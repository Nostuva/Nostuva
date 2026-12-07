/**
 * Resolves in a task after the next frame is on screen, so long work started
 * there (a WebGL context, shader compiles) cannot hold that frame back. The
 * first callback runs before the next frame renders, the second once it has.
 */
export function afterPaint(): Promise<void> {
  return new Promise(resolve =>
    requestAnimationFrame(() =>
      requestAnimationFrame(() => setTimeout(resolve, 0)),
    ),
  );
}
