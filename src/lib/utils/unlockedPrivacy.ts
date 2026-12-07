interface PrivacyBridges {
  NostuvaRecents?: { setHidden(hidden: boolean): void };
  NostuvaTextMenu?: { setPrivate(value: boolean): void };
}

export function applyUnlockedPrivacy(unlocked: boolean) {
  const bridges = window as Window & PrivacyBridges;
  bridges.NostuvaRecents?.setHidden(unlocked);
  bridges.NostuvaTextMenu?.setPrivate(unlocked);
}
