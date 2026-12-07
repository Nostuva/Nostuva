import { listCloudModels } from "$commands";
import { errorDetails } from "$lib/utils/errorDetails";
import type { ListedModel } from "./cloudModels";

function createCloudModelList() {
  let list = $state<ListedModel[] | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);

  async function load(refresh = false) {
    if (loading || (list && !refresh)) return;
    loading = true;
    error = null;
    try {
      list = await listCloudModels(refresh);
    } catch (failure) {
      error = errorDetails(failure);
    } finally {
      loading = false;
    }
  }

  return {
    get list() {
      return list;
    },
    get loading() {
      return loading;
    },
    get error() {
      return error;
    },
    load,
  };
}

export const cloudModelList = createCloudModelList();
