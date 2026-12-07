import { listen } from "@tauri-apps/api/event";
import { error as logError } from "@tauri-apps/plugin-log";
import {
  getNetworkState,
  setOnlyOnWifi,
  useMobileDataOnce,
  type NetworkState,
  type TransferKind,
} from "$commands";
import { errorDetails } from "$lib/utils/errorDetails";
import { notice } from "./activity.svelte";

function createNetworkStore() {
  let state = $state<NetworkState | null>(null);
  let saving = $state(false);
  let initPromise: Promise<void> | null = null;

  async function init() {
    if (initPromise) return initPromise;
    initPromise = (async () => {
      try {
        await listen<NetworkState>("network:state", event => {
          state = event.payload;
        });
        state = await getNetworkState();
      } catch (error) {
        logError(`Network state is unavailable: ${errorDetails(error)}`);
      }
    })();
    return initPromise;
  }

  async function saveOnlyOnWifi(onlyOnWifi: boolean) {
    saving = true;
    try {
      state = await setOnlyOnWifi(onlyOnWifi);
    } catch (error) {
      notice.error("Couldn't save the network setting", errorDetails(error), {
        label: "Open Devices",
        href: "/settings/devices#only-on-wifi",
      });
    } finally {
      saving = false;
    }
  }

  async function useMobileData(kind: TransferKind) {
    try {
      await useMobileDataOnce(kind);
    } catch (error) {
      notice.error("Couldn't start the download", errorDetails(error), {
        label: "Open Devices",
        href: "/settings/devices#only-on-wifi",
      });
    }
  }

  return {
    get state() {
      return state;
    },
    get supported() {
      return state?.supported ?? false;
    },
    get onlyOnWifi() {
      return state?.onlyOnWifi ?? false;
    },
    get saving() {
      return saving;
    },
    isWaiting(kind: TransferKind) {
      return state?.waiting.includes(kind) ?? false;
    },
    init,
    saveOnlyOnWifi,
    useMobileData,
  };
}

export const networkStore = createNetworkStore();
