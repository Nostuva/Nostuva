import { loadMediaPrefs, mediaPrefs } from "$lib/runes/mediaPrefs.svelte";
import { spelling } from "./spelling.svelte";
import type { EnrichmentSettings, PhotoLocationPolicy } from "$commands";
import { type as getOsType } from "@tauri-apps/plugin-os";
import {
  loadMemoryLayout,
  loadWritingDefaults,
  memoryLayout,
  networkStore,
  writingDefaults,
} from "$runes";
import type { DefaultStyleKey } from "$lib/components/Note/extensions/textStyle/defaultStyle";
import {
  optionIdFor,
  valueForOption,
} from "$lib/components/Note/extensions/textStyle/writingOptions";
import { parseMotion } from "$lib/scene/sceneSettings";
import {
  loadNoteScenePrefs,
  noteScenePrefs,
  parseNoteScenePace,
} from "$lib/runes/noteScenePrefs.svelte";
import { sceneSettings } from "$lib/scene/sceneSettings.svelte";
import { parseMemoryLayout } from "$lib/utils/memoryLayout";
import {
  CATALOG,
  producerSettingId,
  rankSettings,
  settingAvailable,
  SETTING_IDS,
  type SettingDescriptor,
} from "./catalog";
import { enrichmentSettings } from "./enrichmentSettings.svelte";
import { CLOUD_KIND_ROWS } from "./cloudKinds";
import { PRODUCERS } from "./options";
import { privacySettings } from "./privacySettings.svelte";
import { linkCaptureSettings } from "./linkCapture.svelte";
import { saveFeedback } from "./saveFeedback.svelte";
import { crashReporting } from "./crashReporting.svelte";
import { traceMode } from "$lib/diagnostics/traceMode.svelte";

export type {
  SettingDescriptor,
  SettingGroup,
  SettingKind,
  SettingOption,
} from "./catalog";

export interface ToggleAccessors {
  get(): boolean;
  set(value: boolean): Promise<void>;
}

export interface ChoiceAccessors {
  get(): string;
  set(value: string): Promise<void>;
}

export type ToggleSetting = SettingDescriptor & ToggleAccessors;
export type ChoiceSetting = SettingDescriptor & ChoiceAccessors;
export type PlainSetting = SettingDescriptor & {
  get?: undefined;
  set?: undefined;
};
export type SettingEntry = ToggleSetting | ChoiceSetting | PlainSetting;

type Accessors = ToggleAccessors | ChoiceAccessors;

function toggle(accessors: ToggleAccessors): Accessors {
  return accessors;
}

function choice(accessors: ChoiceAccessors): Accessors {
  return accessors;
}

function updateEnrichment(
  id: string,
  change: (settings: EnrichmentSettings) => EnrichmentSettings,
): Promise<void> {
  return enrichmentSettings.change(id, change(enrichmentSettings.value));
}

function withCloud(
  settings: EnrichmentSettings,
  patch: Partial<EnrichmentSettings["cloud_ai"]>,
): EnrichmentSettings {
  return { ...settings, cloud_ai: { ...settings.cloud_ai, ...patch } };
}

function producerToggle(producerId: string): ToggleAccessors {
  const id = producerSettingId(producerId);
  return {
    get: () => enrichmentSettings.value.enabled_producers.includes(producerId),
    set: value =>
      updateEnrichment(id, settings => ({
        ...settings,
        enabled_producers: value
          ? [...new Set([...settings.enabled_producers, producerId])]
          : settings.enabled_producers.filter(
              producer => producer !== producerId,
            ),
      })),
  };
}

async function saveOnlyOnWifi(value: boolean) {
  await saveFeedback.track(SETTING_IDS.onlyOnWifi, async () => {
    await networkStore.saveOnlyOnWifi(value);
    return networkStore.onlyOnWifi === value;
  });
}

async function saveSimple(id: string, save: () => Promise<void> | void) {
  await saveFeedback.track(id, async () => {
    await save();
    return true;
  });
}

function writingChoice(id: string, key: DefaultStyleKey): ChoiceAccessors {
  return {
    get: () => optionIdFor(key, writingDefaults.current),
    set: value =>
      saveSimple(id, () =>
        writingDefaults.update({ [key]: valueForOption(key, value) }),
      ),
  };
}

const ACCESSORS: Record<string, Accessors> = {
  [SETTING_IDS.spellCheck]: toggle({
    get: () => spelling.enabled,
    set: enabled =>
      saveFeedback.track(SETTING_IDS.spellCheck, () =>
        spelling.set({ enabled }),
      ),
  }),
  [SETTING_IDS.spellingLanguage]: choice({
    get: () => spelling.language,
    set: language =>
      saveFeedback.track(SETTING_IDS.spellingLanguage, () =>
        spelling.set({ language }),
      ),
  }),
  [SETTING_IDS.traceMode]: toggle({
    get: () => traceMode.active,
    set: value => traceMode.set(value),
  }),
  [SETTING_IDS.sendCrashReports]: toggle({
    get: () => crashReporting.enabled,
    set: value => crashReporting.set(value),
  }),
  [SETTING_IDS.analyzeOnImport]: toggle({
    get: () => enrichmentSettings.value.auto_enrich_on_import,
    set: value =>
      updateEnrichment(SETTING_IDS.analyzeOnImport, settings => ({
        ...settings,
        auto_enrich_on_import: value,
      })),
  }),
  ...Object.fromEntries(
    PRODUCERS.map(producer => [
      producerSettingId(producer.id),
      producerToggle(producer.id),
    ]),
  ),
  ...Object.fromEntries(
    CLOUD_KIND_ROWS.map(({ kind, id }) => [
      id,
      toggle({
        get: () => enrichmentSettings.value.cloud_ai[kind].enabled,
        set: value =>
          updateEnrichment(id, settings =>
            withCloud(settings, {
              [kind]: { ...settings.cloud_ai[kind], enabled: value },
            }),
          ),
      }),
    ]),
  ),
  [SETTING_IDS.cloudPdfOcr]: toggle({
    get: () => enrichmentSettings.value.cloud_ai.pdf_ocr,
    set: value =>
      updateEnrichment(SETTING_IDS.cloudPdfOcr, settings =>
        withCloud(settings, { pdf_ocr: value }),
      ),
  }),
  [SETTING_IDS.cloudDataCollection]: toggle({
    get: () => enrichmentSettings.value.cloud_ai.allow_data_collection,
    set: value =>
      updateEnrichment(SETTING_IDS.cloudDataCollection, settings =>
        withCloud(settings, { allow_data_collection: value }),
      ),
  }),
  [SETTING_IDS.concurrency]: choice({
    get: () => String(enrichmentSettings.value.max_concurrent_jobs),
    set: value =>
      updateEnrichment(SETTING_IDS.concurrency, settings => ({
        ...settings,
        max_concurrent_jobs: Number(value),
      })),
  }),
  [SETTING_IDS.linkFetching]: toggle({
    get: () => linkCaptureSettings.enabled,
    set: async value => {
      await linkCaptureSettings.set(value);
    },
  }),
  [SETTING_IDS.photoLocation]: choice({
    get: () => privacySettings.value.photo_location,
    set: value =>
      privacySettings.change(SETTING_IDS.photoLocation, {
        ...privacySettings.value,
        photo_location: value as PhotoLocationPolicy,
      }),
  }),
  [SETTING_IDS.stripMetadata]: toggle({
    get: () => privacySettings.value.strip_all_metadata,
    set: value =>
      privacySettings.change(SETTING_IDS.stripMetadata, {
        ...privacySettings.value,
        strip_all_metadata: value,
      }),
  }),
  [SETTING_IDS.onlyOnWifi]: toggle({
    get: () => networkStore.onlyOnWifi,
    set: saveOnlyOnWifi,
  }),
  [SETTING_IDS.imageLights]: toggle({
    get: () => mediaPrefs.get("imageLights"),
    set: value =>
      saveFeedback.track(SETTING_IDS.imageLights, () =>
        mediaPrefs.set("imageLights", value).then(
          () => true,
          () => false,
        ),
      ),
  }),
  [SETTING_IDS.videoLights]: toggle({
    get: () => mediaPrefs.get("videoLights"),
    set: value =>
      saveFeedback.track(SETTING_IDS.videoLights, () =>
        mediaPrefs.set("videoLights", value).then(
          () => true,
          () => false,
        ),
      ),
  }),
  [SETTING_IDS.cleanCopies]: toggle({
    get: () => mediaPrefs.get("cleanCopies"),
    set: value =>
      saveFeedback.track(SETTING_IDS.cleanCopies, () =>
        mediaPrefs.set("cleanCopies", value).then(
          () => true,
          () => false,
        ),
      ),
  }),
  [SETTING_IDS.layout]: choice({
    get: () => memoryLayout.current,
    set: value =>
      saveSimple(SETTING_IDS.layout, () =>
        memoryLayout.set(parseMemoryLayout(value)),
      ),
  }),
  [SETTING_IDS.countdownScene]: toggle({
    get: () => sceneSettings.enabled,
    set: value =>
      saveSimple(SETTING_IDS.countdownScene, () =>
        sceneSettings.set("enabled", value),
      ),
  }),
  [SETTING_IDS.countdownSceneMotion]: choice({
    get: () => sceneSettings.motion,
    set: value =>
      saveSimple(SETTING_IDS.countdownSceneMotion, () =>
        sceneSettings.set("motion", parseMotion(value)),
      ),
  }),
  [SETTING_IDS.writingFont]: choice(
    writingChoice(SETTING_IDS.writingFont, "fontFamily"),
  ),
  [SETTING_IDS.writingSize]: choice(
    writingChoice(SETTING_IDS.writingSize, "fontSize"),
  ),
  [SETTING_IDS.writingLineSpacing]: choice(
    writingChoice(SETTING_IDS.writingLineSpacing, "lineHeight"),
  ),
  [SETTING_IDS.writingParagraphSpacing]: choice(
    writingChoice(SETTING_IDS.writingParagraphSpacing, "paragraphSpacing"),
  ),
  [SETTING_IDS.writingLineWidth]: choice(
    writingChoice(SETTING_IDS.writingLineWidth, "lineWidth"),
  ),
  [SETTING_IDS.noteScene]: toggle({
    get: () => noteScenePrefs.enabled,
    set: value =>
      saveSimple(SETTING_IDS.noteScene, () => noteScenePrefs.set(value)),
  }),
  [SETTING_IDS.noteScenePace]: choice({
    get: () => noteScenePrefs.pace,
    set: value =>
      saveSimple(SETTING_IDS.noteScenePace, () =>
        noteScenePrefs.setPace(parseNoteScenePace(value)),
      ),
  }),
};

export const SETTINGS: readonly SettingEntry[] = CATALOG.map(
  descriptor =>
    ({
      ...descriptor,
      ...ACCESSORS[descriptor.id],
      get options() {
        return descriptor.id === SETTING_IDS.spellingLanguage
          ? spelling.languageOptions
          : descriptor.options;
      },
    }) as SettingEntry,
);

export async function loadSettings(): Promise<void> {
  await Promise.all([
    enrichmentSettings.load(),
    privacySettings.load(),
    linkCaptureSettings.load(),
    crashReporting.load(),
    networkStore.init(),
    loadMemoryLayout(),
    loadWritingDefaults(),
    spelling.load(),
    loadNoteScenePrefs(),
    loadMediaPrefs().catch(() => {}),
  ]);
}

export function settingById(id: string): SettingEntry {
  return SETTINGS.find(entry => entry.id === id)!;
}

export function toggleById(id: string): ToggleSetting {
  return settingById(id) as ToggleSetting;
}

export function choiceById(id: string): ChoiceSetting {
  return settingById(id) as ChoiceSetting;
}

export function matchSettings(query: string): SettingEntry[] {
  return rankSettings(
    query,
    SETTINGS.filter(entry => settingAvailable(entry.id, getOsType())),
  );
}
