export function createWindowHold(setPans: (pans: boolean) => void) {
  let holders = 0;
  // A new note page mounts before the old one is destroyed, so the window pans again only when the last holder lets go.
  return function hold(): () => void {
    if (holders === 0) setPans(false);
    holders += 1;
    let held = true;
    return () => {
      if (!held) return;
      held = false;
      holders -= 1;
      if (holders === 0) setPans(true);
    };
  };
}
