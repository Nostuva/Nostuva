import { getAnalysisEnabled } from "$commands";

function createAnalysisAvailability() {
  let value = $state<boolean | null>(null);
  let loading: Promise<void> | null = null;

  function load() {
    loading ??= getAnalysisEnabled().then(
      enabled => {
        value = enabled;
      },
      () => {
        value = true;
      },
    );
    return loading;
  }

  return {
    get enabled() {
      return value === true;
    },
    get off() {
      return value === false;
    },
    load,
  };
}

export const analysisAvailability = createAnalysisAvailability();
