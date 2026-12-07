interface MediaLocationBridge {
  isGranted(): boolean;
  request(): void;
}

function bridge(): MediaLocationBridge | undefined {
  return (window as Window & { NostuvaMediaLocation?: MediaLocationBridge })
    .NostuvaMediaLocation;
}

export async function ensureMediaLocationPermission(): Promise<void> {
  const native = bridge();
  if (!native || native.isGranted()) return;
  await new Promise<void>(resolve => {
    window.addEventListener("app:media-location", () => resolve(), {
      once: true,
    });
    native.request();
  });
}
