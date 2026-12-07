import { uiPreferences } from "./uiPreferences.svelte";

type Panel = {
  id: string;
  close: () => void;
  presentation: "panel" | "sheet";
};

let panels = $state<Panel[]>([]);

export const detailPanels = {
  get placement() {
    return uiPreferences.get("panelPlacement");
  },
  get open() {
    return panels.length > 0;
  },
  get hasPanel() {
    return panels.some(panel => panel.presentation === "panel");
  },
  isTop(id: string) {
    return panels.at(-1)?.id === id;
  },
  togglePlacement() {
    uiPreferences.set(
      "panelPlacement",
      uiPreferences.get("panelPlacement") === "docked" ? "floating" : "docked",
    );
  },
  register(
    id: string,
    close: () => void,
    presentation: "panel" | "sheet" = "panel",
    stacked = false,
  ) {
    if (!stacked) {
      for (const panel of panels) {
        if (panel.id !== id) panel.close();
      }
    }
    panels = [
      ...panels.filter(panel => panel.id !== id),
      { id, close, presentation },
    ];
    return () => {
      panels = panels.filter(panel => panel.id !== id);
    };
  },
};
