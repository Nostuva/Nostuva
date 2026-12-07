interface CameraBridge {
  isGranted(withSound: boolean): boolean;
  request(withSound: boolean): void;
}

function bridge(): CameraBridge | undefined {
  return (window as Window & { NostuvaCamera?: CameraBridge }).NostuvaCamera;
}

export async function requestCameraAccess(
  withSound: boolean,
): Promise<{ camera: boolean; audio: boolean }> {
  const native = bridge();
  if (!native) return { camera: true, audio: withSound };
  if (!native.isGranted(withSound)) {
    const answered = new Promise(resolve =>
      window.addEventListener("app:camera-permission", resolve, { once: true }),
    );
    native.request(withSound);
    await answered;
  }
  return {
    camera: native.isGranted(false),
    audio: withSound && native.isGranted(true),
  };
}
