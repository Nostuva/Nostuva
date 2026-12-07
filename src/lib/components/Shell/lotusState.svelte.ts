import { activity } from "$lib/runes/activity.svelte";
import { appStatus } from "$runes";
import { lotusView, type LotusView } from "./lotusView";

export const lotus = {
  get view(): LotusView {
    return lotusView({
      working: activity.working,
      work: activity.work,
      chipNeeds: appStatus.chipNeeds,
      unseenErrors: activity.unseenErrors,
    });
  },
};
