import {
  getDeviceInfo,
  getSyncSecretsStatus,
  hasDeviceIdentity,
  type DeviceIdentity,
  type SyncSecretsStatus,
} from "$commands";

function createDevicesPlace() {
  let loaded = $state(false);
  let identityExists = $state(false);
  let identity = $state<DeviceIdentity | null>(null);
  let secretsStatus = $state<SyncSecretsStatus>("ok");

  async function refreshSecretsStatus() {
    try {
      secretsStatus = await getSyncSecretsStatus();
    } catch {
      secretsStatus = "ok";
    }
  }

  async function load() {
    await refreshSecretsStatus();
    try {
      identityExists = await hasDeviceIdentity();
      identity = identityExists ? await getDeviceInfo() : null;
    } catch {
      identityExists = false;
    }
    loaded = true;
  }

  async function identityCreated(created: DeviceIdentity | null) {
    identity = created;
    identityExists = true;
    await refreshSecretsStatus();
  }

  return {
    get loaded() {
      return loaded;
    },
    get identityExists() {
      return identityExists;
    },
    get identity() {
      return identity;
    },
    get secretsStatus() {
      return secretsStatus;
    },
    load,
    refreshSecretsStatus,
    identityCreated,
  };
}

export const devicesPlace = createDevicesPlace();
