export {
  loadActivityHistory,
  saveActivityHistory,
  listRunningActivity,
} from "./activity";
export { claimOpening } from "./launch";
export {
  createLinkMemory,
  getLinkMemory,
  updateLinkMemory,
  requestLinkCapture,
} from "./links";
export {
  saveDiagnostics,
  openLogsFolder,
  getCrashReporting,
  setCrashReporting,
  reportWebviewFailure,
} from "./diagnostics";
export {
  getTraceStatus,
  setTraceMode,
  recordFrontendTiming,
  type TraceStatus,
  type FrontendOperation,
} from "./tracing";

export {
  cancelExport,
  exportArchive,
  exportNeedsPassword,
  importArchive,
  hasPendingRestore,
} from "./backup";

export {
  ingestFile,
  ingestFiles,
  ingestPath,
  ingestPaths,
  ingestReviewedFile,
  linkMemoryAttachment,
  replaceAttachmentBytes,
  type IngestFilesOptions,
  type IngestFilesResult,
  type IngestPathsOptions,
} from "./ingest";

export {
  DEFAULT_PRIVACY_SETTINGS,
  getPrivacySettings,
  savePrivacySettings,
  type LocationChoice,
  type PhotoLocationPolicy,
  type PrivacySettings,
} from "./privacy";

export { saveAttachmentThumbnail, type StoredThumbnail } from "./thumbnails";

export {
  getEnrichmentSettings,
  saveEnrichmentSettings,
  clearOpenrouterApiKey,
  listCloudModels,
  cloudLibraryOffer,
  analyseExistingLibrary,
  stopLibraryAnalysis,
  type CloudModel,
  type CloudKind,
  type EnrichmentSettings,
  DEFAULT_SETTINGS,
} from "./settings";

export {
  getAnalysisEnabled,
  getEnrichmentStatus,
  processPendingEnrichments,
  enrichMemoryManual,
  cancelEnrichment,
  type EnrichmentStats,
} from "./signals";

export { searchMemories, type SearchedMemory } from "./search";
export { createNoteFromDraft, setMemoryPinned } from "./memories";

export {
  ensureModels,
  getModelStatus,
  getModelDownloadState,
  forceRedownloadModels,
  cancelModelDownload,
  type ModelFileStatus,
  type ModelGroupStatus,
  type ModelDownloadProgress,
  type ModelDownloadState,
} from "./models";

export {
  generateSeedPhrase,
  initializeDevice,
  phraseJoinPending,
  getInvitingDevice,
  type InvitingDevice,
  finishPhraseJoin,
  forgetUnpairedIdentity,
  finishDuplicateReview,
  listDuplicates,
  mergeDuplicateMemories,
  mergeDuplicateSpaces,
  type DuplicateMemoryPair,
  type DuplicateReview,
  type DuplicateSpacePair,
  hasDeviceIdentity,
  getSyncSecretsStatus,
  recoverSyncSecrets,
  getDeviceInfo,
  getLinkedDevices,
  removeDevice,
  startSync,
  stopSync,
  getSyncStatus,
  triggerSync,
  getSyncRelay,
  setSyncRelay,
  getRemovedDevices,
  allowRemovedDevice,
  listSyncSnapshots,
  deleteSyncSnapshots,
  restoreSyncSnapshot,
  syncWithoutSafetyCopy,
  type ConnectionPath,
  type RejectedPeer,
  type SafetyCopyQuestion,
  type SyncSnapshot,
  type DeviceIdentity,
  type LinkedDevice,
  type PeerConnection,
  type RemovedDevice,
  type SyncProgress,
  type SyncRelay,
  type SyncState,
  type SyncStatus,
  type SyncSecretsStatus,
} from "./sync";

export {
  getNetworkState,
  setOnlyOnWifi,
  useMobileDataOnce,
  acquireTransfer,
  releaseTransfer,
  type NetworkKind,
  type NetworkState,
  type TransferKind,
} from "./network";

export {
  listSyncConflicts,
  previewSyncConflict,
  resolveSyncConflict,
  type ConflictBranch,
  type ConflictBranchPreview,
  type ConflictChoice,
  type ConflictContentSummary,
  type ConflictEntry,
  type ConflictKind,
  type ConflictOutcome,
  type ConflictPreview,
  type ConflictResolution,
  type ConflictTarget,
} from "./conflicts";

export {
  listAudioInputDevices,
  startVoiceRecording,
  pauseVoiceRecording,
  resumeVoiceRecording,
  onVoiceRecordingLevel,
  stopVoiceRecording,
  cancelVoiceRecording,
  type AudioInputDevice,
  type StopVoiceRecordingResult,
  type VoiceRecordingLevel,
} from "./recording";

export {
  upsertMemorySchedule,
  deleteMemorySchedule,
  setScheduleEnabled,
  listMemorySchedules,
  listOccurrencesInRange,
  triggerTodoReset,
  syncMemoryTasks,
} from "./schedules";

export {
  getAppVersion,
  getUpdateBundleType,
  newerManualRelease,
  type ManualRelease,
  type UpdateBundleType,
} from "./updates";

export {
  trashMemories,
  restoreMemories,
  deleteMemoriesPermanently,
  emptyTrash,
  listTrash,
  trashCount,
  type DeleteReport,
  type RestoreReport,
  type TrashedMemory,
} from "./trash";

export {
  verifyLockedPassword,
  unlockSpace,
  sessionRelockSpace,
  sessionRelockAll,
  sessionUnlockedSpaces,
  sessionSpaceView,
  sessionSearch,
  sessionMemoryDetail,
  uploadProtectedFile,
  cancelProtectedUploads,
  sessionCollectGarbage,
  sessionCreateMemory,
  sessionSaveMemory,
  sessionDeleteTrashed,
  sessionRestoreMemories,
  sessionTrashList,
  sessionTrashMemories,
  sessionMoveIn,
  sessionMoveOut,
  sessionMediaUrl,
  sessionMoveToSpace,
} from "./protectedSpaces";

export {
  NEEDS_PHRASE,
  answerPairingRequest,
  cancelPairingInvite,
  copySensitive,
  createPairingInvite,
  hasAccountKey,
  joinWithPairingCode,
  unlockAccountKey,
  type PairingFinished,
  type PairingInvite,
  type PairingRequest,
} from "./pairing";
