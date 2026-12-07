export interface UiPosterFailure {
  at: number;
  strikes: number;
}

export interface UiPreferences {
  sceneEnabled: boolean;
  sceneMotion: "full" | "calm" | "still";
  sceneTime: "follow" | "lock";
  sceneHour: number;
  writingSpace: {
    countMode: "characters" | "words" | "hidden";
    panelSection: "page" | "note";
  };
  keyboardHeight: number | null;
  panelPlacement: "docked" | "floating";
  confirmedPastDays: string[];
  posterFailures: Record<string, UiPosterFailure>;
}

export type UiPreferenceKey = keyof UiPreferences;

export const LEGACY_UI_PREFERENCE_KEYS = {
  sceneEnabled: "nostuva:scene",
  sceneMotion: "nostuva:scene-motion",
  sceneTime: "nostuva:scene-time",
  sceneHour: "nostuva:scene-hour",
  writingSpace: "nostuva.writing-space",
  keyboardHeight: "nostuva.keyboard-height",
  panelPlacement: "nostuva.panel-placement",
  confirmedPastDays: "nostuva.counter.confirmedPastDays",
  posterFailures: "nostuva.posterFailures.v1",
} as const satisfies Record<UiPreferenceKey, string>;
