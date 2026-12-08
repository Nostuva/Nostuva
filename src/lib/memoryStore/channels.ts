import type { ProtectedAction } from "./decisions";

export type Gate = {
  file: string;
  check?: string;
  when?: boolean;
  call?: string;
  via?: string;
  exposedAs?: string;
};

export type ChannelUse =
  | { kind: "safe"; reason: string; callers?: string[] }
  | {
      kind: "gated";
      action: ProtectedAction;
      callers: string[];
      gates: Gate[];
    };

function safe(reason: string): ChannelUse {
  return { kind: "safe", reason };
}

function sink(reason: string, callers: string[]): ChannelUse {
  return { kind: "safe", reason, callers };
}

function gated(
  action: ProtectedAction,
  callers: string[],
  ...gates: Gate[]
): ChannelUse {
  return { kind: "gated", action, callers, gates };
}

function allows(action: ProtectedAction, file: string, call?: string): Gate {
  return { file, check: `allows("${action}")`, ...(call ? { call } : {}) };
}

function never(call: string): Gate {
  return { file: "", call, check: "never" };
}

const APP_STATE = "App-wide state that carries no memory content";
const PREFERENCE = "A setting, never memory content";
const PURE = "A pure calculation on values already in memory";
const PRIVACY_REVIEW =
  "Strips location from a picked file before it is sealed; reads only the picked file";
const SEALED_RECORDING =
  "Inside a vault the recording carries a sealed target and stays in memory until it is sealed";
const SEALED_PDF = "Takes a sealed target for protected PDFs (pdfAnnotate)";
const CONFLICT_CHOICE =
  "The version choice of a conflicted protected memory (resolveConflict): it passes the unlocked Space id and epoch, resolves through vault_write::resolve_protected and is forgotten on relock";

const EDITOR = "src/lib/components/Note/Editor.svelte";
const CAPTURE_HOST = "src/lib/components/Shell/CaptureHost.svelte";
const SPACES_SECTION = "src/lib/components/Spaces/SpacesSection.svelte";
const SPACE_PANEL = "src/lib/components/Spaces/SpacePanel.svelte";
const NOTE_DETAILS = "src/lib/components/Note/NoteDetails.svelte";
const TASK_SHEET =
  "src/lib/components/MemoryDetail/tasks/TaskConfigSheet.svelte";
const IMAGE_ANALYSIS =
  "src/lib/components/MemoryDetail/sections/ImageAnalysis.svelte";
const VOICE_DETAIL = "src/lib/components/MemoryDetail/VoiceDetail.svelte";
const CLOUD_DESCRIPTION =
  "src/lib/components/MemoryDetail/sections/CloudDescription.svelte";
const TAG_MANAGER = "src/lib/components/TagManager.svelte";
const LINK_CARD = "src/lib/components/MemoryCard/LinkCard.svelte";
const OUTSIDE_PROTECTION = { check: "insideProtected", when: false };
const DEBUG_PANEL = "src/lib/components/MemoryDetail/DebugPanel.svelte";
const COUNTER_CARD = "src/lib/components/MemoryCard/CounterCard.svelte";
const VOICE_CARD = "src/lib/components/MemoryCard/VoiceCard.svelte";

const SEARCH_FIELD = "src/lib/components/Shell/SearchField.svelte";
const SEARCH_MODEL = "src/lib/components/Shell/search.svelte.ts";
const SHELL = "src/lib/components/Shell/Shell.svelte";
const LOTUS = "src/lib/components/Shell/LotusPanel.svelte";
const PALETTE = "src/lib/components/Palette/paletteState.svelte.ts";
const VAULT_SPACE = "src/lib/memoryStore/vaultSpace.ts";
const LIBRARY = "src/lib/library/library.svelte.ts";
const PLAIN_LIBRARY =
  "Reads the plain library (index and card rows). Its ids come only from the plain index and plain commands, never from a protected page; protected pages read its cache and never query through it";
const VAULT_ROUTE_CHECK = 'page.url.pathname.startsWith("/vault/")';

const APP_LOG_CALLERS = [
  "src/lib/components/CounterMaker/CounterMaker.svelte",
  "src/lib/components/MemoryCard/CounterCard.svelte",
  "src/lib/components/MemoryCard/LinkCard.svelte",
  "src/lib/components/MemoryCard/QuickMenu.svelte",
  "src/lib/components/MemoryCard/VoiceCard.svelte",
  "src/lib/components/MemoryDetail/DocumentDetail.svelte",
  "src/lib/components/MemoryDetail/LinkDetail.svelte",
  "src/lib/components/MemoryDetail/MediaDetail.svelte",
  "src/lib/components/MemoryDetail/MemoryInfoSheet.svelte",
  "src/lib/library/library.svelte.ts",
  "src/lib/components/MemoryDetail/NoteDetail.svelte",
  "src/lib/components/MemoryDetail/VoiceDetail.svelte",
  "src/lib/components/MemoryDetail/backgrounds/MemoryBackground.svelte",
  "src/lib/components/MemoryDetail/backgrounds/NoteScene.svelte",
  "src/lib/components/MemoryDetail/backgrounds/scene/host.ts",
  "src/lib/components/MemoryDetail/counter/CounterCalendarSheet.svelte",
  "src/lib/components/MemoryDetail/counter/CounterDayNote.svelte",
  "src/lib/components/MemoryDetail/counter/CounterManualIncreaseView.svelte",
  "src/lib/components/MemoryDetail/sections/CounterConfigSection.svelte",
  "src/lib/components/MemoryDetail/sections/MemoryDateRow.svelte",
  "src/lib/components/MemoryDetail/tasks/TaskConfigSheet.svelte",
  "src/lib/components/Note/Editor.svelte",
  "src/lib/components/Note/NoteDetails.svelte",
  "src/lib/components/Note/blocks/BlockInspect.svelte",
  "src/lib/components/Note/extensions/spellMarks.ts",
  "src/lib/components/Note/menus/dates.ts",
  "src/lib/components/Note/panel/NoteSection.svelte",
  "src/lib/components/Protected/ProtectedAutomaticBanner.svelte",
  "src/lib/components/Palette/paletteState.svelte.ts",
  "src/lib/components/Shell/CaptureHost.svelte",
  "src/lib/components/Shell/LotusPanel.svelte",
  "src/lib/components/Shell/SearchDateMenu.svelte",
  "src/lib/components/Shell/SearchField.svelte",
  "src/lib/components/Shell/recentStore.ts",
  "src/lib/components/Shell/search.svelte.ts",
  "src/lib/components/Spaces/QueryEditor.svelte",
  "src/lib/components/Spaces/SpacePage.svelte",
  SPACE_PANEL,
  "src/lib/components/Spaces/SpaceScene.svelte",
  "src/lib/links/clipboardUrl.ts",
  "src/lib/links/saveLink.ts",
  "src/lib/memoryStore/protectedRescue.ts",
  "src/lib/pdf/closeGuard.ts",
  "src/lib/pdf/pdfChromePrefs.svelte.ts",
  "src/lib/pdf/pdfStyle.svelte.ts",
  "src/lib/runes/activity.svelte.ts",
  "src/lib/runes/appStatus.svelte.ts",
  "src/lib/runes/lastBackup.svelte.ts",
  "src/lib/runes/memoryLayout.svelte.ts",
  "src/lib/runes/modelDownloads.svelte.ts",
  "src/lib/runes/network.svelte.ts",
  "src/lib/runes/noteScenePrefs.svelte.ts",
  "src/lib/runes/protectedFilePick.svelte.ts",
  "src/lib/runes/restoring.svelte.ts",
  "src/lib/runes/semanticSearch.svelte.ts",
  "src/lib/runes/taskSchedules.svelte.ts",
  "src/lib/runes/uiPreferences.svelte.ts",
  "src/lib/runes/updates.svelte.ts",
  "src/lib/runes/voiceRecorder.svelte.ts",
  "src/lib/runes/writingDefaults.svelte.ts",
  "src/lib/settings/spelling.svelte.ts",
  "src/lib/utils/androidDocuments.ts",
  "src/lib/utils/cardThumbnails.ts",
  "src/lib/utils/externalLinks.ts",
  "src/lib/utils/fileDrop.ts",
  "src/lib/utils/memoryPersistence.svelte.ts",
  "src/lib/utils/memoryRows.svelte.ts",
  "src/lib/utils/pdfPrefetch.ts",
  "src/lib/utils/protectedPosters.ts",
  "src/lib/utils/spaces.ts",
  "src/routes/[id]/MemoryDetailView.svelte",
  "src/routes/vault/[spaceId]/trash/+page.svelte",
];

const CONSOLE_CALLERS = [
  "src/lib/components/MemoryCard/NoteCard.svelte",
  "src/lib/components/MemoryDetail/backgrounds/GardenStage.svelte",
  "src/lib/components/MemoryDetail/backgrounds/MemoryBackground.svelte",
  "src/lib/components/MemoryDetail/backgrounds/RoomStage.svelte",
  "src/lib/components/MemoryDetail/backgrounds/scene/host.ts",
  "src/lib/memoryStore/plainWriteGuard.ts",
  "src/lib/scene/garden/tier.ts",
  "src/lib/scene/room/stream.ts",
  "src/lib/utils/clipboard.ts",
  "src/routes/[id]/MemoryDetailView.svelte",
];

export const SHARED_CHANNELS: Record<string, ChannelUse | ChannelUse[]> = {
  "log:app": sink(
    "App log lines; on protected pages failures stay generic and name no file, tag, URL or title. A new caller is reviewed for that before it is listed",
    APP_LOG_CALLERS,
  ),
  "log:console": sink(
    "WebView console lines for development and scene diagnostics; none prints memory content",
    CONSOLE_CALLERS,
  ),
  "browser:localStorage": sink(
    "Display and scene preferences, the plain store's seen marks (protected pages use the RAM seen store), and the shared note scene's one global place (no memory id or text; a protected Space scene has no key and never saves)",
    [
      "src/lib/runes/uiPreferences.svelte.ts",
      "src/lib/scene/room/seen.ts",
      "src/lib/scene/garden/depth.svelte.ts",
      "src/lib/spaces/scene.ts",
      "src/lib/components/MemoryDetail/backgrounds/scene/host.ts",
    ],
  ),
  "browser:sessionStorage": sink(
    "The library's own scroll snapshot and its list of shown memories; a vault list is kept in RAM only and cleared on relock (memoryListContext)",
    ["src/lib/utils/memoryListContext.ts", "src/lib/utils/dashboardRestore.ts"],
  ),
  "browser:clipboard": gated(
    "debugPanel",
    [DEBUG_PANEL],
    allows("debugPanel", DEBUG_PANEL),
  ),
  "@tauri-apps/api/core#isTauri": safe(APP_STATE),
  "@tauri-apps/api/event#listen": safe(APP_STATE),
  "@tauri-apps/api/webview#getCurrentWebview": safe(
    "Receives OS file drops; the store decides where they go (embedFile, newMemoriesFromDrop)",
  ),
  "@tauri-apps/api/window#*": safe(APP_STATE),
  "@tauri-apps/plugin-clipboard-manager#writeText": safe(
    "Copies the specific address or picture text the user chose",
  ),
  "@tauri-apps/plugin-clipboard-manager#readImage": safe(
    "Reads the clipboard on an explicit paste",
  ),
  "@tauri-apps/plugin-clipboard-manager#readText": safe(
    "Reads the clipboard on an explicit paste",
  ),
  "@tauri-apps/plugin-opener#openUrl": safe(
    "Opens a link the user chose, an explicit act like Share and Copy",
  ),
  "@tauri-apps/plugin-process#relaunch": safe(APP_STATE),
  "@tauri-apps/plugin-store#load": safe(PREFERENCE),
  "@tauri-apps/plugin-updater#check": safe(APP_STATE),
  "invoke:attachments_open": gated(
    "openFileOutside",
    ["src/lib/components/Note/blocks/BlockInspect.svelte"],
    allows(
      "openFileOutside",
      "src/lib/components/Note/blocks/BlockInspect.svelte",
    ),
  ),
  "invoke:get_spelling_settings": safe(PREFERENCE),
  "invoke:set_spelling_settings": safe(PREFERENCE),
  "invoke:spelling_misspellings": safe(
    "Checks words in memory and stores or logs none",
  ),
  "invoke:load_pdf_annotation_layer": safe(SEALED_PDF),
  "invoke:save_pdf_annotation_layer": gated(
    "pdfAnnotate",
    ["src/lib/pdf/annotations.ts"],
    { file: "src/lib/pdf/annotations.ts", check: "sealed", when: false },
  ),
  "invoke:session_save_pdf_annotation_layer": safe(
    "Writes PDF ink through the verified vault epoch and never calls the ordinary writer",
  ),
  "src/lib/commands/removalJournal.ts#pendingRemovals": safe(
    "Reads unfinished Remove protection runs: the new ordinary Space's id, slug and name and a file count; no protected content",
  ),
  "src/lib/commands/removalJournal.ts#restoringAttachments": safe(
    "Reads the ids of ordinary attachments still waiting to be placed after Remove protection; no protected content",
  ),
  "src/lib/commands/saveCopy.ts#protectedCopyFailure": safe(
    "Displays only the fixed protected-copy refusal",
  ),
  "invoke:read_pdf_original_chunk": safe(
    "Reads a protected original through the unlocked session",
  ),
  "invoke:verify_pdf_original": safe(
    "Hashes a protected original through the unlocked session and returns only its length",
  ),
  "src/lib/commands/activity.ts#loadActivityHistory": safe(
    "Notices from protected pages carry no file name, tag or URL",
  ),
  "src/lib/commands/activity.ts#saveActivityHistory": safe(
    "Notices from protected pages carry no file name, tag or URL",
  ),
  "src/lib/commands/automaticSpaces.ts#saveSearchAsSpace": gated(
    "plainSearchHistory",
    ["src/lib/spaces/saveSearch.ts"],
    { file: "src/lib/spaces/saveSearch.ts", via: "saveSearchAndLand" },
    {
      file: SEARCH_FIELD,
      call: "saveSearchAndLand",
      check: "search.local",
      when: false,
    },
  ),
  "src/lib/commands/conflicts.ts#listSyncConflicts": safe(
    "Counts conflicts for the status row; a locked protected entry carries no content",
  ),
  "src/lib/commands/conflicts.ts#previewSyncConflict": safe(CONFLICT_CHOICE),
  "src/lib/commands/conflicts.ts#resolveSyncConflict": safe(CONFLICT_CHOICE),
  "src/lib/commands/ingest.ts#ingestFiles": [
    gated(
      "newMemoriesFromDrop",
      [EDITOR],
      allows("newMemoriesFromDrop", EDITOR),
    ),
    gated("capture", [CAPTURE_HOST], {
      file: CAPTURE_HOST,
      check: "target",
      when: false,
    }),
  ],
  "src/lib/commands/ingest.ts#ingestPaths": gated(
    "newMemoriesFromDrop",
    [EDITOR],
    allows("newMemoriesFromDrop", EDITOR),
  ),
  "src/lib/commands/importReport.ts#createImportReport": safe(
    "Protected imports supply counts only. The report stores no file name, path, or native error",
  ),
  "src/lib/commands/importReport.ts#showImportProgress": safe(
    "Import progress uses counts and a transient job id",
  ),
  "src/lib/commands/links.ts#captureProtectedLink": safe(
    "Seals fetched page details into the unlocked vault",
  ),
  "src/lib/commands/links.ts#protectedLinkCapabilities": safe(APP_STATE),
  "src/lib/commands/links.ts#createLinkMemory": gated(
    "capture",
    ["src/lib/links/saveLink.ts"],
    { file: "src/lib/links/saveLink.ts", via: "saveLink" },
    {
      file: CAPTURE_HOST,
      call: "saveLink",
      check: VAULT_ROUTE_CHECK,
      when: false,
    },
    {
      file: PALETTE,
      call: "saveLink",
      check: VAULT_ROUTE_CHECK,
      when: false,
    },
  ),
  "src/lib/commands/links.ts#getLinkMemory": gated("linkPage", [LINK_CARD], {
    file: LINK_CARD,
    ...OUTSIDE_PROTECTION,
  }),
  "src/lib/commands/localMedia.ts#localMediaBaseUrl": safe(APP_STATE),
  "src/lib/commands/models.ts#cancelModelDownload": safe(APP_STATE),
  "src/lib/commands/models.ts#ensureModels": safe(APP_STATE),
  "src/lib/commands/models.ts#forceRedownloadModels": safe(APP_STATE),
  "src/lib/commands/models.ts#getModelDownloadState": safe(APP_STATE),
  "src/lib/commands/models.ts#getModelStatus": safe(APP_STATE),
  "src/lib/commands/network.ts#acquireTransfer": safe(APP_STATE),
  "src/lib/commands/network.ts#getNetworkState": safe(APP_STATE),
  "src/lib/commands/network.ts#releaseTransfer": safe(APP_STATE),
  "src/lib/commands/network.ts#setOnlyOnWifi": safe(PREFERENCE),
  "src/lib/commands/network.ts#useMobileDataOnce": safe(PREFERENCE),
  "src/lib/commands/privacy.ts#DEFAULT_PRIVACY_SETTINGS": safe(PREFERENCE),
  "src/lib/commands/privacy.ts#getPrivacySettings": safe(PREFERENCE),
  "src/lib/commands/privacy.ts#savePrivacySettings": safe(PREFERENCE),
  "src/lib/commands/privacy.ts#pathsCarryingLocation": safe(PRIVACY_REVIEW),
  "src/lib/commands/privacy.ts#photoCaptureDate": safe(PRIVACY_REVIEW),
  "src/lib/commands/privacy.ts#photoCarriesLocation": safe(PRIVACY_REVIEW),
  "src/lib/commands/privacy.ts#treatPhotoForImport": safe(PRIVACY_REVIEW),
  "src/lib/commands/recording.ts#cancelVoiceRecording": safe(SEALED_RECORDING),
  "src/lib/commands/recording.ts#onVoiceRecordingLevel": safe(APP_STATE),
  "src/lib/commands/recording.ts#pauseVoiceRecording": safe(SEALED_RECORDING),
  "src/lib/commands/recording.ts#resumeVoiceRecording": safe(SEALED_RECORDING),
  "src/lib/commands/recording.ts#startVoiceRecording": safe(SEALED_RECORDING),
  "src/lib/commands/recording.ts#stopVoiceRecording": safe(SEALED_RECORDING),
  "src/lib/commands/schedules.ts#deleteMemorySchedule": gated(
    "reminders",
    [TASK_SHEET],
    allows("reminders", TASK_SHEET),
  ),
  "src/lib/commands/schedules.ts#listMemorySchedules": gated(
    "reminders",
    ["src/lib/runes/taskSchedules.svelte.ts"],
    {
      file: "src/lib/runes/taskSchedules.svelte.ts",
      via: "load",
      exposedAs: "taskSchedulesStore.load",
    },
    allows("reminders", TASK_SHEET, "taskSchedulesStore.load"),
  ),
  "src/lib/commands/schedules.ts#syncMemoryTasks": gated(
    "reminders",
    [TASK_SHEET],
    allows("reminders", TASK_SHEET),
  ),
  "src/lib/commands/schedules.ts#upsertMemorySchedule": gated(
    "reminders",
    [TASK_SHEET],
    allows("reminders", TASK_SHEET),
  ),
  "src/lib/commands/search.ts#parseSearchText": safe(
    "Parses typed date text in memory; stores nothing",
  ),
  "src/lib/commands/search.ts#resolveSearchText": safe(PURE),
  "src/lib/commands/search.ts#prepareSearchText": gated(
    "plainSearchHistory",
    [SEARCH_MODEL],
    { file: SEARCH_MODEL, check: "this.local", when: false },
    { file: SEARCH_MODEL, check: "this.sealed", when: false },
  ),
  "src/lib/commands/spaces.ts#setSpaceDashboardVisibility": gated(
    "dashboardVisibility",
    [SPACE_PANEL],
    allows("dashboardVisibility", SPACE_PANEL),
  ),
  "src/lib/commands/search.ts#searchMemories": gated(
    "plainSearchHistory",
    [PALETTE],
    { file: PALETTE, via: "followMembers" },
    {
      file: SHELL,
      call: "followMembers",
      check: "search.sealed",
      when: false,
    },
  ),
  "src/lib/commands/tagPool.ts#listTagPool": gated(
    "plainSearchHistory",
    [SEARCH_MODEL],
    {
      file: SEARCH_MODEL,
      check: "this.privatePool",
      when: false,
    },
  ),
  "src/lib/commands/sync.ts#allowRemovedDevice": safe(APP_STATE),
  "src/lib/commands/sync.ts#getLinkedDevices": safe(APP_STATE),
  "src/lib/commands/sync.ts#getRemovedDevices": safe(APP_STATE),
  "src/lib/commands/sync.ts#getInvitingDevice": safe(APP_STATE),
  "src/lib/commands/sync.ts#getSyncRelay": safe(PREFERENCE),
  "src/lib/commands/sync.ts#removeDevice": safe(APP_STATE),
  "src/lib/commands/sync.ts#setSyncRelay": safe(PREFERENCE),
  "src/lib/commands/sync.ts#startSync": safe(APP_STATE),
  "src/lib/commands/sync.ts#stopSync": safe(APP_STATE),
  "src/lib/commands/sync.ts#triggerSync": safe(APP_STATE),
  "src/lib/commands/sync.ts#listDuplicates": safe(
    "Reads plain memories only; protected spaces are never in these tables",
  ),
  "src/lib/commands/sync.ts#syncWithoutSafetyCopy": safe(APP_STATE),
  "src/lib/commands/sync.ts#listSyncSnapshots": safe(
    "Lists safety copies by device and date; returns no memory content",
  ),
  "src/lib/commands/sync.ts#deleteSyncSnapshots": safe(
    "Deletes the safety-copy folders so no unprotected copy outlives protecting",
  ),
  "src/lib/commands/tracing.ts#getTraceStatus": safe(PREFERENCE),
  "src/lib/commands/tracing.ts#setTraceMode": safe(PREFERENCE),
  "src/lib/commands/diagnostics.ts#getCrashReporting": safe(PREFERENCE),
  "src/lib/commands/diagnostics.ts#setCrashReporting": safe(PREFERENCE),
  "src/lib/commands/links.ts#getLinkFetchingEnabled": safe(PREFERENCE),
  "src/lib/commands/links.ts#setLinkFetchingEnabled": safe(PREFERENCE),
  "src/lib/commands/settings.ts#clearOpenrouterApiKey": safe(PREFERENCE),
  "src/lib/commands/settings.ts#DEFAULT_SETTINGS": safe(PURE),
  "src/lib/commands/settings.ts#getEnrichmentSettings": safe(PREFERENCE),
  "src/lib/commands/settings.ts#saveEnrichmentSettings": safe(PREFERENCE),
  "src/lib/commands/mediaDetails.ts#sessionMediaDetails": safe(
    "Reads the original into RAM through the current unlocked vault epoch and returns only its file facts",
  ),
  "src/lib/commands/signals.ts#imageAnalysisDetails": gated(
    "analysis",
    [IMAGE_ANALYSIS],
    allows("analysis", IMAGE_ANALYSIS),
  ),
  "src/lib/commands/signals.ts#cloudDescription": gated(
    "analysis",
    [CLOUD_DESCRIPTION],
    allows("analysis", CLOUD_DESCRIPTION),
  ),
  "src/lib/commands/signals.ts#removeCloudDescription": gated(
    "analysis",
    [CLOUD_DESCRIPTION],
    allows("analysis", CLOUD_DESCRIPTION),
  ),
  "src/lib/commands/signals.ts#enrichMemoryManual": [
    gated("analysis", [IMAGE_ANALYSIS], allows("analysis", IMAGE_ANALYSIS)),
    gated("analysis", [TAG_MANAGER], allows("analysis", TAG_MANAGER)),
  ],
  "src/lib/commands/signals.ts#getAnalysisEnabled": safe(PREFERENCE),
  "src/lib/commands/sync.ts#getSyncStatus": safe(APP_STATE),
  "src/lib/commands/thumbnails.ts#saveAttachmentThumbnail": gated(
    "capture",
    ["src/lib/utils/cardThumbnails.ts"],
    {
      file: "src/lib/utils/cardThumbnails.ts",
      via: "generateThumbnail",
      exposedAs: "cardThumbnails.request",
    },
    {
      file: "src/lib/runes/cardThumbnail.svelte.ts",
      call: "cardThumbnails.request",
      check: "insideProtected",
      when: false,
    },
    {
      file: "src/lib/components/Field/FieldFace.svelte",
      call: "cardThumbnails.request",
      check: "openFile",
    },
  ),
  "src/lib/commands/trash.ts#trashCount": safe(APP_STATE),
  "src/lib/commands/uiPreferences.ts#getUiPreferences": safe(PREFERENCE),
  "src/lib/commands/uiPreferences.ts#initializeUiPreferences": safe(PREFERENCE),
  "src/lib/commands/uiPreferences.ts#saveUiPreference": safe(PREFERENCE),
  "src/lib/commands/updates.ts#getAppVersion": safe(APP_STATE),
  "src/lib/commands/updates.ts#getUpdateBundleType": safe(APP_STATE),
  "src/lib/commands/updates.ts#newerManualRelease": safe(APP_STATE),
  "src/lib/db/counters.ts#computeCounterValue": safe(PURE),
  "src/lib/db/counters.ts#computeStreaks": safe(PURE),
  "src/lib/db/counters.ts#localDateString": safe(PURE),
  "src/lib/db/counters.ts#getCounterEntries": gated("counter", [COUNTER_CARD], {
    file: COUNTER_CARD,
    check: "memory.counter",
    when: false,
  }),
  "src/lib/db/counters.ts#getCounterMeta": [
    gated("counter", [COUNTER_CARD], {
      file: COUNTER_CARD,
      check: "memory.counter",
      when: false,
    }),
    gated(
      "counter",
      ["src/lib/scene/warmStill.ts"],
      { file: "src/lib/scene/warmStill.ts", via: "warmGardenMarksFor" },
      never("warmGardenMarksFor"),
    ),
  ],
  "src/lib/db/index.ts#getDb": [
    gated("debugPanel", [DEBUG_PANEL], allows("debugPanel", DEBUG_PANEL)),
    safe(
      "The running-analysis status reads plain enrichment jobs by state, binding no memory id or text",
    ),
  ],
  "src/lib/db/memories/methods.ts#getMemoryWithAttachments": gated(
    "spaceTools",
    ["src/lib/utils/memoryRows.svelte.ts"],
    { file: "src/lib/utils/memoryRows.svelte.ts", via: "refreshMemoryRow" },
    never("refreshMemoryRow"),
  ),
  "src/lib/db/memories/methods.ts#listMemoryIndex": sink(PLAIN_LIBRARY, [
    LIBRARY,
  ]),
  "src/lib/db/memories/methods.ts#listMemoryCards": sink(PLAIN_LIBRARY, [
    LIBRARY,
  ]),
  "src/lib/db/memories/methods.ts#listRecentMemoryCards": sink(PLAIN_LIBRARY, [
    LIBRARY,
  ]),
  "src/lib/db/spaces/methods.ts#addMemoriesToLockedSpace": gated(
    "spaces",
    [SPACES_SECTION],
    allows("spaces", SPACES_SECTION),
  ),
  "src/lib/db/spaces/methods.ts#addMemoriesToSpace": gated(
    "spaces",
    [SPACES_SECTION],
    allows("spaces", SPACES_SECTION),
  ),
  "src/lib/db/spaces/methods.ts#createSpace": [
    gated("spaces", [SPACES_SECTION], allows("spaces", SPACES_SECTION)),
    gated("newSpaceFromSelection", [LOTUS], {
      file: LOTUS,
      check: "sealed",
      when: false,
    }),
  ],
  "src/lib/db/spaces/methods.ts#deleteSpace": gated(
    "deleteSpace",
    [SPACE_PANEL],
    {
      file: SPACE_PANEL,
      check: "store.sealed",
      when: false,
    },
  ),
  "src/lib/db/spaces/methods.ts#lockSpace": gated(
    "protectSpace",
    [SPACE_PANEL],
    allows("protectSpace", SPACE_PANEL),
  ),
  "src/lib/db/spaces/methods.ts#setLockedTags": gated(
    "hiddenTags",
    [SPACE_PANEL],
    allows("hiddenTags", SPACE_PANEL),
  ),
  "src/lib/db/spaces/methods.ts#listMemorySpaceIds": gated(
    "spaces",
    [NOTE_DETAILS, SPACES_SECTION],
    allows("spaces", NOTE_DETAILS),
    allows("spaces", SPACES_SECTION),
  ),
  "src/lib/db/spaces/methods.ts#listSpaces": [
    gated(
      "spaces",
      [NOTE_DETAILS, SPACES_SECTION],
      allows("spaces", NOTE_DETAILS),
      allows("spaces", SPACES_SECTION),
    ),
    sink(
      "Reads the ordinary Space list without passing a protected ID or query",
      [VAULT_SPACE, PALETTE],
    ),
  ],
  "src/lib/db/spaces/methods.ts#resolveLockedSpacesByPassword": [
    gated("spaces", [SPACES_SECTION], allows("spaces", SPACES_SECTION)),
    sink(
      "Explicit destination password. Returns matching profiles without unlocking a browsing session",
      [VAULT_SPACE],
    ),
  ],
  "src/lib/db/tags.ts#automaticTagKeys": safe(PURE),
  "src/lib/db/voiceNotes.ts#getVoiceMeta": [
    gated(
      "plainVoiceDetails",
      [VOICE_CARD],
      allows("plainVoiceDetails", VOICE_CARD),
    ),
    gated(
      "plainVoiceDetails",
      [VOICE_DETAIL],
      allows("plainVoiceDetails", VOICE_DETAIL),
    ),
  ],
};
