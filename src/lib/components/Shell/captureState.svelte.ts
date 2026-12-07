import { goto } from "$app/navigation";
import { landsAfterIngest } from "../Palette/capturePlan";
import type CaptureHost from "./CaptureHost.svelte";
import type { CaptureId } from "./types";

export interface SealedCaptureTarget {
  spaceId: string;
  epoch: number;
}

class CaptureHostRef {
  instance = $state.raw<CaptureHost | null>(null);
  sealedTarget = $state.raw<SealedCaptureTarget | null>(null);

  aimAtVault(target: SealedCaptureTarget) {
    this.sealedTarget = target;
    return () => {
      if (this.sealedTarget === target) this.sealedTarget = null;
    };
  }
  private landOnLibrary = false;

  start(id: CaptureId, landOnLibrary = false) {
    this.landOnLibrary = landOnLibrary;
    this.instance?.start(id);
  }

  ingested(added: number) {
    const land = landsAfterIngest(this.landOnLibrary, added);
    this.landOnLibrary = false;
    if (land) void goto("/");
  }
}

export const captureHost = new CaptureHostRef();
