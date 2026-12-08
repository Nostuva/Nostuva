import {
  getDeviceInfo,
  getSyncSecretsStatus,
  hasDeviceIdentity,
  phraseJoinPending,
  type DeviceIdentity,
  type SyncSecretsStatus,
} from "$commands";

function createDevicesPlace() {
  let loaded = $state(false);
  let identityExists = $state(false);
  let identity = $state<DeviceIdentity | null>(null);
  let joinPending = $state(false);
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
      joinPending = identityExists && (await phraseJoinPending());
    } catch {
      identityExists = false;
    }
    loaded = true;
  }

  async function identityCreated(created: DeviceIdentity | null) {
    identity = created;
    identityExists = true;
    joinPending = false;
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
    /** A phrase join still looking for a device of its account. */
    get joinPending() {
      return joinPending;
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
