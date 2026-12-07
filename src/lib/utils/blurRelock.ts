interface PermissionBridge {
  prompting(): boolean;
}

function permissionPromptOpen() {
  return (
    (
      window as Window & { NostuvaPermissions?: PermissionBridge }
    ).NostuvaPermissions?.prompting() ?? false
  );
}

export function createBlurRelock(
  relock: () => Promise<void>,
  prompting: () => boolean = permissionPromptOpen,
  pickerActive: () => Promise<boolean> = async () => false,
) {
  let deferred = false;
  let generation = 0;
  return {
    async blurred() {
      const started = ++generation;
      if (prompting()) {
        deferred = true;
        return;
      }
      const ownedPicker = await pickerActive().catch(() => false);
      if (started !== generation || ownedPicker) return;
      await relock();
    },
    focused() {
      generation++;
      deferred = false;
    },
    async backgrounded() {
      if (!deferred) return;
      deferred = false;
      await relock();
    },
    async pickerBackgrounded() {
      generation++;
      deferred = false;
      await relock();
    },
  };
}
