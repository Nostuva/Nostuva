# Generated file index

Generated from the source; do not edit. Exports = top-level `export` (TS) / `pub` items (Rust).

| File | Lines | Exports |
|---|---|---|
| `src/app.d.ts` | 35 |  |
| `src/hooks.client.ts` | 29 | handleError |
| `src/lib/activity/background.ts` | 123 | ANALYSIS_IDLE_DELAY, createBackgroundActivity |
| `src/lib/activity/copyNotice.ts` | 15 | notifySaveCopyFailure |
| `src/lib/activity/keyboard.ts` | 17 | isNoticeUndoShortcut |
| `src/lib/activity/listeners.ts` | 94 | startActivityListeners |
| `src/lib/activity/model.ts` | 427 | NoticeKind, WorkKind, ActivityAction, ActivityEvent, ActivityWork, NoticeAction, HISTORY_AGE, HISTORY_LIMIT, UNDO_DURATION, NOTE_DURATION, WORK_DELAY, retainHistory, createActivityModel |
| `src/lib/assets/icons/index.ts` | 155 |  |
| `src/lib/attachments/cardActivation.ts` | 126 | ActivationOrigin, Activation, CardActivationOptions, cardActivation |
| `src/lib/attachments/clickOutside.ts` | 128 | ClickOutsideExclude, ClickOutsideOptions, clickOutside |
| `src/lib/attachments/dismissable.ts` | 42 | DismissReason, DismissableOptions, dismissable |
| `src/lib/attachments/index.ts` | 10 |  |
| `src/lib/attachments/keepOnScreen.ts` | 48 | visibleBounds, keepOnScreen |
| `src/lib/attachments/longPress.ts` | 98 | longPress |
| `src/lib/attachments/masonry.ts` | 323 | MasonryOptions, remeasureMasonry, flushMasonry, masonry |
| `src/lib/attachments/masonryPack.ts` | 205 | PackItem, Placement, packDense, DensePacker, parseColumnSpan |
| `src/lib/attachments/observeSize.ts` | 33 | ObservedSize, observeSize |
| `src/lib/attachments/portal.ts` | 42 | portal, portalWhile, portalWithin |
| `src/lib/attachments/pressedPointers.ts` | 23 | trackPressedPointers, pressedPointerIds |
| `src/lib/attachments/pullStretch.svelte.ts` | 77 | PullStretchOptions, pullStretch |
| `src/lib/attachments/sealedText.ts` | 9 | sealedText |
| `src/lib/bench/frames.ts` | 123 | startFrames, frameWhen, nextFrame, everyFrame, beforeEachPaint, recordFrames, sleep, GapSummary, summarizeGaps |
| `src/lib/bench/index.ts` | 99 | startBench |
| `src/lib/bench/readiness.ts` | 408 | Readiness, imageState, canvasPainted, cardReadiness, cardType, VisitRecord, visibleCards, awaitingTiles, isVirtualGrid, CardWatch, DetailState, detailState |
| `src/lib/bench/runner.ts` | 698 | RunOutput, Runner |
| `src/lib/bench/types.ts` | 64 | BenchPhase, BenchTarget, BenchSurface, BenchQuery, BenchPlan, Sample, Mark |
| `src/lib/buildLabel.ts` | 6 | previewBuildLabel |
| `src/lib/cloud/videoFrames.ts` | 97 | installCloudVideoFrames |
| `src/lib/commands/activity.ts` | 23 | listRunningActivity, loadActivityHistory, saveActivityHistory |
| `src/lib/commands/automaticSpaces.ts` | 93 | PinnedSpaceDate, AutomaticSpaceQuery, AutomaticSpaceSummary, SpaceQueryPreview, RemovedSpaceMemory, saveSearchAsSpace, previewSpaceQuery, updateSpaceQuery, addSpaceMemoriesByHand, removeSpaceMemoriesByHand, listRemovedSpaceMemories, restoreRemovedSpaceMemory, refreshAutomaticSpaces |
| `src/lib/commands/backup.ts` | 37 | exportArchive, exportNeedsPassword, cancelExport, importArchive, hasPendingRestore |
| `src/lib/commands/conflicts.ts` | 101 | ConflictChoice, ConflictKind, ConflictBranch, ConflictEntry, ConflictContentSummary, ConflictBranchPreview, ConflictPreview, ConflictResolution, ConflictOutcome, ConflictTarget, listSyncConflicts, previewSyncConflict, resolveSyncConflict |
| `src/lib/commands/counters.ts` | 21 | setCounterKind, convertDueCountersNow, setCounterContinueAsSince |
| `src/lib/commands/diagnostics.ts` | 25 | saveDiagnostics, openLogsFolder, getCrashReporting, setCrashReporting, reportWebviewFailure |
| `src/lib/commands/importReport.ts` | 119 | showImportProgress, createImportReport |
| `src/lib/commands/index.ts` | 253 |  |
| `src/lib/commands/ingest.ts` | 265 | ingestFile, ingestPath, ingestReviewedFile, linkMemoryAttachment, replaceAttachmentBytes, IngestFilesOptions, IngestFilesResult, ingestFiles, IngestPathsOptions, ingestPaths |
| `src/lib/commands/launch.ts` | 6 | claimOpening |
| `src/lib/commands/links.ts` | 83 | getLinkMemory, updateLinkMemory, requestLinkCapture, createLinkMemory, getLinkFetchingEnabled, setLinkFetchingEnabled, setLinkCaptureContext, ProtectedLinkCapabilities, ProtectedLinkCaptureResult, protectedLinkCapabilities, captureProtectedLink |
| `src/lib/commands/localMedia.ts` | 6 | localMediaBaseUrl |
| `src/lib/commands/mediaDetails.ts` | 50 | MediaMetadata, attachmentMediaDetails, sessionMediaDetails, removeAttachmentMetadata, shareAttachment, revealAttachment |
| `src/lib/commands/memories.ts` | 20 | createNoteFromDraft, setMemoryPinned, setMemoryDate |
| `src/lib/commands/models.ts` | 48 | ModelFileStatus, ModelGroupStatus, ModelDownloadProgress, ModelDownloadState, getModelDownloadState, getModelStatus, ensureModels, forceRedownloadModels, cancelModelDownload |
| `src/lib/commands/network.ts` | 36 | NetworkKind, TransferKind, NetworkState, getNetworkState, setOnlyOnWifi, useMobileDataOnce, acquireTransfer, releaseTransfer |
| `src/lib/commands/openAttachment.ts` | 8 | openAttachmentInSystemPlayer |
| `src/lib/commands/pairing.ts` | 57 | PairingInvite, PairingRequest, PairingFinished, NEEDS_PHRASE, hasAccountKey, unlockAccountKey, createPairingInvite, cancelPairingInvite, answerPairingRequest, joinWithPairingCode, copySensitive |
| `src/lib/commands/privacy.ts` | 73 | LocationChoice, PhotoLocationPolicy, PrivacySettings, DEFAULT_PRIVACY_SETTINGS, LOCATION_DECISION_REQUIRED, getPrivacySettings, savePrivacySettings, photoCarriesLocation, photoCaptureDate, pathsCarryingLocation, treatPhotoForImport |
| `src/lib/commands/protectedSpaces.ts` | 525 | verifyLockedPassword, unlockSpace, sessionRelockSpace, sessionRelockAll, RemovedProtection, sessionRemoveProtection, DeletePreview, sessionDeletePreview, sessionDeleteProtectedSpace, discardProtectedUnlock, sessionUnlockedSpaces, sessionSpaceView, ProtectedCoverEdit, sessionPatchSpaceProfile, ProtectedIgnoredFilter, ProtectedSearchResult, sessionSearch, sessionMemoryDetail, uploadProtectedFile, cancelProtectedUploads, sessionCollectGarbage, sessionCreateMemory, sessionSaveMemory, ProtectedPatch, sessionPatchMemory, sessionUploadPath, sessionTrashMemories, sessionRestoreMemories, sessionDeleteTrashed, sessionTrashList, StoredPoster, sessionMediaUrl, sessionSetPoster, sessionMoveIn, sessionMoveOut, sessionMoveToSpace, ProtectedAutomaticReview, sessionOpenAutomaticSpace, sessionAutomaticSpaceReview, sessionKeepAutomaticMember, sessionMoveToLockedSpace, sessionPreviewSpaceQuery, sessionSaveSpaceQuery, sessionSaveCopy, sessionSaveExport |
| `src/lib/commands/recording.ts` | 68 | AudioInputDevice, StopVoiceRecordingResult, listAudioInputDevices, SealedRecordingTarget, startVoiceRecording, pauseVoiceRecording, resumeVoiceRecording, VoiceRecordingLevel, onVoiceRecordingLevel, stopVoiceRecording, cancelVoiceRecording |
| `src/lib/commands/removalJournal.ts` | 64 | PendingRemoval, ResumedRemoval, SurvivorItem, deletedSpaceSurvivors, recoverDeletedSpace, pendingRemovals, resumeRemoval, RestoringAttachment, restoringAttachments |
| `src/lib/commands/saveCopy.ts` | 48 | SavedCopy, protectedCopyFailure, copyBytesBase64, saveFileCopy, saveAttachmentCopy |
| `src/lib/commands/schedules.ts` | 54 | upsertMemorySchedule, deleteMemorySchedule, setScheduleEnabled, listMemorySchedules, listOccurrencesInRange, triggerTodoReset, syncMemoryTasks |
| `src/lib/commands/search.ts` | 72 | SearchedMemory, SearchResponse, ResolvedSearchText, searchMemories, prepareSearchText, PARTIAL_DATE_ERROR, parseSearchText, resolveSearchText |
| `src/lib/commands/settings.ts` | 92 | CloudModel, CloudKindSetting, CloudKind, CloudAiConfig, EnrichmentSettings, EnrichmentSettingsView, DEFAULT_SETTINGS, getEnrichmentSettings, saveEnrichmentSettings, clearOpenrouterApiKey, listCloudModels, cloudLibraryOffer, analyseExistingLibrary, stopLibraryAnalysis |
| `src/lib/commands/signals.ts` | 128 | EnrichmentStats, SignalData, AutoTag, SearchResultItem, enrichMemoryManual, processPendingEnrichments, getAnalysisEnabled, getEnrichmentStatus, cancelEnrichment, getMemorySignals, getMemoryAutoTags, searchByColorHex, semanticSearch, findSimilar, extractTextOcr, ImageAnalysisStep, imageAnalysisDetails, CloudDescription, cloudDescription, removeCloudDescription |
| `src/lib/commands/spaces.ts` | 19 | setSpaceDashboardVisibility, listDashboardHiddenMemoryIds, spaceIdForSlug, setSpaceBackdrop |
| `src/lib/commands/sync.ts` | 269 | DeviceIdentity, LinkedDevice, generateSeedPhrase, initializeDevice, InvitingDevice, getInvitingDevice, phraseJoinPending, finishPhraseJoin, forgetUnpairedIdentity, hasDeviceIdentity, SyncSecretsStatus, getSyncSecretsStatus, recoverSyncSecrets, getDeviceInfo, getLinkedDevices, removeDevice, RemovedDevice, getRemovedDevices, allowRemovedDevice, ConnectionPath, PeerConnection, SyncState, SyncProgress, SyncStatus, RejectedPeer, SafetyCopyQuestion, SyncSnapshot, listSyncSnapshots, deleteSyncSnapshots, restoreSyncSnapshot, syncWithoutSafetyCopy, startSync, stopSync, getSyncStatus, SyncRelay, getSyncRelay, setSyncRelay, triggerSync, DuplicateMemory, DuplicateMemoryPair, DuplicateSpace, DuplicateSpacePair, DuplicateReview, listDuplicates, mergeDuplicateMemories, mergeDuplicateSpaces, finishDuplicateReview |
| `src/lib/commands/tagPool.ts` | 16 | TagPoolEntry, listTagPool |
| `src/lib/commands/thumbnails.ts` | 15 | StoredThumbnail, saveAttachmentThumbnail |
| `src/lib/commands/tracing.ts` | 27 | FrontendOperation, TraceStatus, getTraceStatus, setTraceMode, recordFrontendTiming |
| `src/lib/commands/trash.ts` | 44 | TrashedMemory, DeleteReport, RestoreReport, trashMemories, restoreMemories, deleteMemoriesPermanently, emptyTrash, listTrash, trashCount |
| `src/lib/commands/uiPreferences.ts` | 25 | getUiPreferences, initializeUiPreferences, saveUiPreference |
| `src/lib/commands/updates.ts` | 23 | UpdateBundleType, getUpdateBundleType, getAppVersion, ManualRelease, newerManualRelease |
| `src/lib/components/Animations/FogEffect.svelte` | 680 |  |
| `src/lib/components/Animations/KineticSumi.svelte` | 1921 |  |
| `src/lib/components/Animations/KineticSumiPanel.svelte` | 314 |  |
| `src/lib/components/Animations/LotusPond.svelte` | 294 |  |
| `src/lib/components/Animations/index.ts` | 25 | AnimationBackground |
| `src/lib/components/Animations/kineticSumiState.svelte.ts` | 108 | KineticSumiParams, KineticSumiNumericParam, KineticSumiColorParam, KINETIC_SUMI_DEFAULT_PARAMS, createKineticSumiParams, KineticSumiController, createKineticSumiController |
| `src/lib/components/Animations/lotusLayout.ts` | 354 | NormalizedRect, PixelBox, PondArea, LotusSpot, PondLayout, PLANNED_EMBER, PLANNED_LOTUS, PLANNED_CRIMSON, MAX_CRIMSON_FLOWERS, BUCKET_CRIMSON, TIER_SIZE, normalizeKeepOut, hashString, seededRandom, lotusBaseRadius, lotusScaleAt, tierScaleAt, pondBucket, spotOf, placePond, flowerCount |
| `src/lib/components/Animations/lotusPondRenderer.ts` | 955 | LotusPondRenderer |
| `src/lib/components/Animations/lotusTiers.ts` | 124 | TierCounts, MergeKind, tierCount, mergeKind, Hsl, TierPalette, EMBER_HUE, CRIMSON_HUE, PURPLE_BAND, EMBER_PALETTE, CRIMSON_PALETTE, hslToRgb, hslToHex, hueOfHex, tierPaletteCss |
| `src/lib/components/Animations/pondScene.svelte.ts` | 44 | PondDay, pondScene, publishPondScene, clearPondScene, sendPondRipple, onPondRipple |
| `src/lib/components/Animations/pondWaves.ts` | 116 | WaveSample, LotusPose, sampleWaves, waveHeight, lotusPose |
| `src/lib/components/BackgroundGradient.svelte` | 24 |  |
| `src/lib/components/BottomSheet.svelte` | 619 |  |
| `src/lib/components/CounterMaker/CounterMaker.svelte` | 481 |  |
| `src/lib/components/CounterMaker/DateRows.svelte` | 206 |  |
| `src/lib/components/CounterMaker/InlineCalendar.svelte` | 67 |  |
| `src/lib/components/CounterMaker/KindSwitch.svelte` | 116 |  |
| `src/lib/components/CounterMaker/MakerStage.svelte` | 185 |  |
| `src/lib/components/CounterMaker/TitleField.svelte` | 136 |  |
| `src/lib/components/CounterMaker/model.ts` | 126 | COUNTER_MAKER_ROUTE, KindChoice, KIND_CHOICES, CounterDraft, DateFieldName, DateBounds, openingDraft, hasTarget, isStartable, startBounds, targetBounds, titleHint, startLabel, singleLine, needsDiscardAsk, creationInput, draftMeta |
| `src/lib/components/DateField.svelte` | 143 |  |
| `src/lib/components/DatePicker.svelte` | 186 |  |
| `src/lib/components/Field/Field.svelte` | 765 |  |
| `src/lib/components/Field/FieldFace.svelte` | 121 |  |
| `src/lib/components/Field/broken.ts` | 12 | isFieldThumbnailBroken, markFieldThumbnailBroken |
| `src/lib/components/Field/choose.ts` | 158 | ChooseOptions, isFieldEligible, chooseFieldMemories, buildItems, repeatItems |
| `src/lib/components/Field/compositions.ts` | 222 | layoutHomes, CLUSTER_CENTERS, AXIS_ENDS, LIGHT_POINTS, lightPoints, clusterSpot, composedPose |
| `src/lib/components/Field/depth.ts` | 247 | NEAR, FAR, CYCLE, REFERENCE_DEPTH, TRAVEL_SPEED, SURGE_SPEED, STILL_TRAVEL, clamp, smoothstep, pathPoint, focalFor, DepthSlot, depthSlot, depthAt, depthOpacity, depthFog, clearKeep, surgeEnvelope, travelRate, createDepthPose |
| `src/lib/components/Field/flight.ts` | 71 | FlightStart, CardPlace, MIN_SETTLE_MS, flightAt, flightSettled, rebaseFlight |
| `src/lib/components/Field/index.ts` | 15 |  |
| `src/lib/components/Field/lift.svelte.ts` | 558 | LiftPhase, Tile, Snap, LiftProbe, CARD_W, lift, liftProbe, smooth, lerp, easeOut, easeInOut, stagger, ghostOf, readTiles, liftScope, enterPlace, preferredIds, adopt, claim, takeOrphans, placed, registerField, leavePlace, isPlaceUrl, useLeaveGuard, cancelLift |
| `src/lib/components/Field/thumbnails.ts` | 119 | FIELD_THUMBNAIL_WIDTH, peekFieldThumbnail, fieldThumbnail |
| `src/lib/components/Field/tiles.ts` | 62 | Tile, MAX_LIFTED, visibleShare, isLiftable, nearestToCentre, pairById |
| `src/lib/components/Field/types.ts` | 73 | FIELD_LIMIT, COMPOSITIONS, CompositionName, Pose, Home, Rect, Ctx, FieldItem, PoseFn |
| `src/lib/components/Field/veil.ts` | 68 | VEILED_CLASS, VEILED_COPY_CLASS, veilText |
| `src/lib/components/FirstRun/FirstRunField.svelte` | 118 |  |
| `src/lib/components/FirstRun/FirstRunStage.svelte` | 87 |  |
| `src/lib/components/FirstRun/QuietStarts.svelte` | 89 |  |
| `src/lib/components/FirstRun/flight.ts` | 39 | Flight, flightBetween, rectOf, flyFrom |
| `src/lib/components/FirstRun/index.ts` | 3 |  |
| `src/lib/components/FirstRun/stageOrigin.ts` | 14 | rememberStageRect, takeStageRect |
| `src/lib/components/Ghost/GhostField.svelte` | 316 |  |
| `src/lib/components/Ghost/density.ts` | 28 | GHOST_GONE_AT, Point, ghostDensity, keptOutlines, nearestIndex |
| `src/lib/components/Ghost/index.ts` | 3 |  |
| `src/lib/components/Ghost/plan.ts` | 73 | Lane, Outline, buildOutline |
| `src/lib/components/Ghost/rng.ts` | 35 | hash32, randomSource, between, shuffled |
| `src/lib/components/Ghost/seed.ts` | 10 | ghostSeed |
| `src/lib/components/Ghost/shapes.ts` | 383 | Pt, Contour, ShapeKind, ShapeDefinition, SHAPE_DECK, shapeOf |
| `src/lib/components/Ghost/stage.ts` | 662 | PaintState, StageOptions, Stage, createStage |
| `src/lib/components/Ghost/style.ts` | 57 | Span, GhostStyle, GHOST_STYLE |
| `src/lib/components/Ghost/zones.ts` | 130 | GhostZone, ZoneSprite, drawFeathered, createZoneSprites |
| `src/lib/components/Icon.svelte` | 9 |  |
| `src/lib/components/ImportProgress.svelte` | 44 |  |
| `src/lib/components/Lotus/LotusOutline.svelte` | 148 |  |
| `src/lib/components/Lotus/lotusArt.ts` | 31 | LOTUS_VIEWBOX, LOTUS_MIRROR, LotusStroke, LOTUS_STROKES, LOTUS_PATH |
| `src/lib/components/MemoryCard/BarConfirm.svelte` | 207 |  |
| `src/lib/components/MemoryCard/BarFrame.svelte` | 77 |  |
| `src/lib/components/MemoryCard/CounterCard.svelte` | 78 |  |
| `src/lib/components/MemoryCard/DocumentCard.svelte` | 62 |  |
| `src/lib/components/MemoryCard/FileCard.svelte` | 56 |  |
| `src/lib/components/MemoryCard/LinkCard.svelte` | 48 |  |
| `src/lib/components/MemoryCard/LockedCard.svelte` | 20 |  |
| `src/lib/components/MemoryCard/MemoryTile.svelte` | 188 |  |
| `src/lib/components/MemoryCard/NoteCard.svelte` | 309 |  |
| `src/lib/components/MemoryCard/PhotoCard.svelte` | 103 |  |
| `src/lib/components/MemoryCard/PinnedCard.svelte` | 89 |  |
| `src/lib/components/MemoryCard/QuickMenu.svelte` | 218 |  |
| `src/lib/components/MemoryCard/QuickMenuItem.svelte` | 64 |  |
| `src/lib/components/MemoryCard/SelectionBar.svelte` | 18 |  |
| `src/lib/components/MemoryCard/VideoCard.svelte` | 95 |  |
| `src/lib/components/MemoryCard/VoiceCard.svelte` | 114 |  |
| `src/lib/components/MemoryCard/counter/CounterCardView.svelte` | 90 |  |
| `src/lib/components/MemoryCard/counter/face.ts` | 36 | CounterFace, counterFace |
| `src/lib/components/MemoryCard/counter/format.ts` | 39 | addDays, formatDay, activityDays |
| `src/lib/components/MemoryCard/documentProps.ts` | 69 | DocumentInfo, formatBytes, documentInfo, documentMeta, fileMeta |
| `src/lib/components/MemoryCard/linkProps.ts` | 44 | LinkSite, hostOf, linkSiteOf, linkProps |
| `src/lib/components/MemoryCard/mediaProps.ts` | 58 | mediaRatio, externalMediaSource, hasStoredThumbnail, Size, placeholderBox, fitInto |
| `src/lib/components/MemoryCard/registry.ts` | 29 | CardProps, CardRenderer, cardRenderers |
| `src/lib/components/MemoryCard/todoItems.ts` | 58 | todoItemsOf |
| `src/lib/components/MemoryDetail/ColourSwatch.svelte` | 42 |  |
| `src/lib/components/MemoryDetail/CounterDetail.svelte` | 56 |  |
| `src/lib/components/MemoryDetail/DebugPanel.svelte` | 768 |  |
| `src/lib/components/MemoryDetail/DocumentDetail.svelte` | 4331 |  |
| `src/lib/components/MemoryDetail/FileDetail.svelte` | 230 |  |
| `src/lib/components/MemoryDetail/FloatingPanel.svelte` | 95 |  |
| `src/lib/components/MemoryDetail/ImageGlow.svelte` | 274 |  |
| `src/lib/components/MemoryDetail/LinkCapture.svelte` | 265 |  |
| `src/lib/components/MemoryDetail/LinkDetail.svelte` | 364 |  |
| `src/lib/components/MemoryDetail/MediaDetail.svelte` | 602 |  |
| `src/lib/components/MemoryDetail/MemoryBottomBar.svelte` | 199 |  |
| `src/lib/components/MemoryDetail/MemoryInfoSheet.svelte` | 477 |  |
| `src/lib/components/MemoryDetail/MemoryPagePreview.svelte` | 683 |  |
| `src/lib/components/MemoryDetail/MemoryPeek.svelte` | 84 |  |
| `src/lib/components/MemoryDetail/MemoryTopBar.svelte` | 160 |  |
| `src/lib/components/MemoryDetail/NoteDetail.svelte` | 965 |  |
| `src/lib/components/MemoryDetail/NotePagePreview.svelte` | 277 |  |
| `src/lib/components/MemoryDetail/PdfColourField.svelte` | 194 |  |
| `src/lib/components/MemoryDetail/PdfLoupe.svelte` | 254 |  |
| `src/lib/components/MemoryDetail/ProtectedPeekCard.svelte` | 29 |  |
| `src/lib/components/MemoryDetail/Sidebar.svelte` | 348 |  |
| `src/lib/components/MemoryDetail/VideoGlow.svelte` | 439 |  |
| `src/lib/components/MemoryDetail/VideoUnplayable.svelte` | 98 |  |
| `src/lib/components/MemoryDetail/VoiceDetail.svelte` | 247 |  |
| `src/lib/components/MemoryDetail/ZoomControls.svelte` | 128 |  |
| `src/lib/components/MemoryDetail/backgrounds/GardenStage.svelte` | 1197 |  |
| `src/lib/components/MemoryDetail/backgrounds/HostedStage.svelte` | 16 |  |
| `src/lib/components/MemoryDetail/backgrounds/MemoryBackground.svelte` | 190 |  |
| `src/lib/components/MemoryDetail/backgrounds/NoteScene.svelte` | 366 |  |
| `src/lib/components/MemoryDetail/backgrounds/PlainBackground.svelte` | 23 |  |
| `src/lib/components/MemoryDetail/backgrounds/RoomCurtain.svelte` | 108 |  |
| `src/lib/components/MemoryDetail/backgrounds/RoomStage.svelte` | 1194 |  |
| `src/lib/components/MemoryDetail/backgrounds/SceneBackground.svelte` | 75 |  |
| `src/lib/components/MemoryDetail/backgrounds/SceneHost.svelte` | 37 |  |
| `src/lib/components/MemoryDetail/backgrounds/inkTextures.ts` | 36 | grainTexture |
| `src/lib/components/MemoryDetail/backgrounds/scene/SceneControls.svelte` | 233 |  |
| `src/lib/components/MemoryDetail/backgrounds/scene/controlsState.svelte.ts` | 2 | sceneControls |
| `src/lib/components/MemoryDetail/backgrounds/scene/host.ts` | 288 | NOTE_SCENE_PLACE, SceneSnapshot, SceneStats, SceneView, ScenePlace, SceneListener, SceneCatalogEntry, SceneWatch, SceneSteer, Rehearsal, SceneHandle, sceneSupported, attachScene |
| `src/lib/components/MemoryDetail/backgrounds/scene/pixelBudget.ts` | 19 | sceneRatio |
| `src/lib/components/MemoryDetail/backgrounds/scene/textRects.ts` | 102 | CHROME_SELECTOR, Origin, measureText, measureChrome |
| `src/lib/components/MemoryDetail/counter/CountdownTimeline.svelte` | 304 |  |
| `src/lib/components/MemoryDetail/counter/CounterAutomaticIncreaseView.svelte` | 90 |  |
| `src/lib/components/MemoryDetail/counter/CounterBottomToolbar.svelte` | 40 |  |
| `src/lib/components/MemoryDetail/counter/CounterCalendarSheet.svelte` | 128 |  |
| `src/lib/components/MemoryDetail/counter/CounterDayNote.svelte` | 410 |  |
| `src/lib/components/MemoryDetail/counter/CounterDayPanel.svelte` | 364 |  |
| `src/lib/components/MemoryDetail/counter/CounterDecreaseView.svelte` | 84 |  |
| `src/lib/components/MemoryDetail/counter/CounterDock.svelte` | 436 |  |
| `src/lib/components/MemoryDetail/counter/CounterManualIncreaseView.svelte` | 578 |  |
| `src/lib/components/MemoryDetail/counter/CounterValueHero.svelte` | 250 |  |
| `src/lib/components/MemoryDetail/counter/GardenNumber.svelte` | 151 |  |
| `src/lib/components/MemoryDetail/counter/LotusTally.svelte` | 316 |  |
| `src/lib/components/MemoryDetail/counter/MonthGlyph.svelte` | 57 |  |
| `src/lib/components/MemoryDetail/counter/SceneFace.svelte` | 134 |  |
| `src/lib/components/MemoryDetail/counter/SceneNumber.svelte` | 102 |  |
| `src/lib/components/MemoryDetail/counter/TimelineDayCell.svelte` | 104 |  |
| `src/lib/components/MemoryDetail/counter/TimelineMonthCell.svelte` | 93 |  |
| `src/lib/components/MemoryDetail/counter/TimelineYearPill.svelte` | 31 |  |
| `src/lib/components/MemoryDetail/counter/WeekActivityStrip.svelte` | 214 |  |
| `src/lib/components/MemoryDetail/counter/floorLine.ts` | 35 | NOTE_MAX_LENGTH, floorGrow, noteText, DockDateInput, dockDateLine |
| `src/lib/components/MemoryDetail/counter/monthGlyphs.ts` | 309 | MonthGlyph, MONTH_GLYPHS |
| `src/lib/components/MemoryDetail/counter/noteRoom.ts` | 11 | BOX_KEYBOARD_GAP, NoteRoomInput, noteBoxRoom |
| `src/lib/components/MemoryDetail/counter/stripGestures.ts` | 159 | GestureSource, StripGestures |
| `src/lib/components/MemoryDetail/counter/stripMotion.ts` | 115 | Easing, easeOutCubic, easeOutQuart, StripMotion |
| `src/lib/components/MemoryDetail/counter/timeline.ts` | 233 | CellState, DayZone, TimelineUnit, DayCell, DayPad, MonthCell, YearPill, TimelineEntry, TimelineRange, DAY_UNIT_MAX_DAYS_LEFT, SNAP_RADIUS_IN_CELLS, MAX_PAST_DAY_CELLS, MARGIN_DAYS, timelineUnit, halfCellsFor, dayZone, daySpan, buildDayEntries, buildMonthEntries, shouldSnapToToday, ScrollExtent, centeredScroll |
| `src/lib/components/MemoryDetail/edgeColors.ts` | 333 | Rgb, PaletteLight, Linear, EmitterBounds, Emitter, EDGE_TEXELS, DEFAULT_LIGHT, srgbToLinear, linearToSrgb, luminance, averageLight, emitterFromPixels, emitterFromPalette, meanEmission, contrastRing |
| `src/lib/components/MemoryDetail/glowGuards.ts` | 78 | chromeGuards |
| `src/lib/components/MemoryDetail/imageZoom.ts` | 308 | ImageZoomState, createImageZoom |
| `src/lib/components/MemoryDetail/lightPace.ts` | 66 | REST_GAP_MS, GLIDE_GAP_MS, GLIDE_ENTER, CALM_MS, LIGHT_SETTLED, LightPace |
| `src/lib/components/MemoryDetail/passingShadow.ts` | 91 | PassingShadowField, ShadowBlob, PassingShadow, passingShadow, shadowTransmittance, applyPassingShadow |
| `src/lib/components/MemoryDetail/pdfChrome/ArrowHeadFields.svelte` | 78 |  |
| `src/lib/components/MemoryDetail/pdfChrome/ChromeStatus.svelte` | 77 |  |
| `src/lib/components/MemoryDetail/pdfChrome/PdfDock.svelte` | 757 |  |
| `src/lib/components/MemoryDetail/pdfChrome/PdfRow.svelte` | 872 |  |
| `src/lib/components/MemoryDetail/pdfChrome/RowPopover.svelte` | 116 |  |
| `src/lib/components/MemoryDetail/pdfChrome/StyleFields.svelte` | 267 |  |
| `src/lib/components/MemoryDetail/pdfChrome/ToolButton.svelte` | 142 |  |
| `src/lib/components/MemoryDetail/pdfChrome/types.ts` | 74 | ChromeTool, ChromeShapeType, ChromeVersion, ChromeStatus, ChromeSelection, PdfChromeApi |
| `src/lib/components/MemoryDetail/radianceModel.ts` | 564 | RadianceRect, RadianceGeometry, Guard, Lobe, LOBES, LOBE_COUNT, MOD_TEXELS, EXPOSURE, RING_RANGE, INTERIOR_MARGIN, STATIC_TIME, DITHER_GATE, MAX_GUARDS, GUARD_PAD, GUARD_FEATHER, smoothstep, drift, strengthAt, reachAt, fillModulation, createModulation, RadianceScene, SceneShape, DEFAULT_SHAPE, LAYER_VALUES, ringLayers, composeScene, buildScene, radianceAt, ditherAt, toneMap, shadeSrgb, renderRadiance, linearLuminance |
| `src/lib/components/MemoryDetail/radianceRenderer.ts` | 584 | Radiance, GlRadiance, CanvasRadiance, createRadiance, createFallbackRadiance |
| `src/lib/components/MemoryDetail/readerInfo.svelte.ts` | 31 | readerInfo, claimReaderInfo |
| `src/lib/components/MemoryDetail/ringDistance.ts` | 10 | ringDistance |
| `src/lib/components/MemoryDetail/ringGlide.ts` | 88 | glideRing, ringSpeed, glideChange, LightGlide |
| `src/lib/components/MemoryDetail/sections/AboutMemory.svelte` | 266 |  |
| `src/lib/components/MemoryDetail/sections/CloudDescription.svelte` | 123 |  |
| `src/lib/components/MemoryDetail/sections/CounterConfigSection.svelte` | 247 |  |
| `src/lib/components/MemoryDetail/sections/CounterDateRow.svelte` | 76 |  |
| `src/lib/components/MemoryDetail/sections/DeviceSwitch.svelte` | 34 |  |
| `src/lib/components/MemoryDetail/sections/FactRow.svelte` | 23 |  |
| `src/lib/components/MemoryDetail/sections/ImageAnalysis.svelte` | 219 |  |
| `src/lib/components/MemoryDetail/sections/InfoTagsSection.svelte` | 162 |  |
| `src/lib/components/MemoryDetail/sections/MediaFileDetails.svelte` | 213 |  |
| `src/lib/components/MemoryDetail/sections/MemoryDateRow.svelte` | 120 |  |
| `src/lib/components/MemoryDetail/sections/MemoryDetailsSection.svelte` | 36 |  |
| `src/lib/components/MemoryDetail/sections/MemoryInfoHeader.svelte` | 72 |  |
| `src/lib/components/MemoryDetail/sections/counterFacts.ts` | 82 | counterFacts, counted |
| `src/lib/components/MemoryDetail/sections/infoMetadata.ts` | 116 | memoryDate, memoryDateLabel, dateSourceNote, localIsoDate, moveToLocalDay, detailDate, detailDateTime, fileFormat, fileFacts, PlaybackFacts, mediaLength, mediaSize, linkAddress, linkSite |
| `src/lib/components/MemoryDetail/tasks/Stepper.svelte` | 88 |  |
| `src/lib/components/MemoryDetail/tasks/TaskConfigSheet.svelte` | 727 |  |
| `src/lib/components/MemoryDetail/tasks/WeekdayChips.svelte` | 52 |  |
| `src/lib/components/MemoryDetail/videoFrameReader.ts` | 75 | FrameTainted, VideoFrameReader, createVideoFrameReader |
| `src/lib/components/MemoryDetail/videoFrameWorker.ts` | 30 | FrameReply |
| `src/lib/components/ModelDownloadBanner.svelte` | 116 |  |
| `src/lib/components/MonthCalendar.svelte` | 900 |  |
| `src/lib/components/Note/DateChipNode.svelte` | 33 |  |
| `src/lib/components/Note/DatePickerLayer.svelte` | 56 |  |
| `src/lib/components/Note/Editor.svelte` | 774 |  |
| `src/lib/components/Note/FileAttachmentExtension.svelte.ts` | 171 | FileInspectRequest, FileAttachmentAttributes, FileAttachmentExtension |
| `src/lib/components/Note/FileAttachmentNode.svelte` | 113 |  |
| `src/lib/components/Note/NoteBar.svelte` | 204 |  |
| `src/lib/components/Note/NoteDetails.svelte` | 494 |  |
| `src/lib/components/Note/NoteQuickMenu.svelte` | 137 |  |
| `src/lib/components/Note/NumberField.svelte` | 543 |  |
| `src/lib/components/Note/SuggestionMenu.svelte` | 280 |  |
| `src/lib/components/Note/TagAddField.svelte` | 323 |  |
| `src/lib/components/Note/TagChipNode.svelte` | 24 |  |
| `src/lib/components/Note/TaskItemNode.svelte` | 558 |  |
| `src/lib/components/Note/TaskItemNodeView.svelte.ts` | 150 | createTaskItemNodeView |
| `src/lib/components/Note/TaskSelectionBar.svelte` | 39 |  |
| `src/lib/components/Note/blocks/BlockInspect.svelte` | 496 |  |
| `src/lib/components/Note/blocks/blockGeometry.ts` | 170 | Box, Landing, boxOf, firstLineBounds, firstLineCentre, lineAbove, landingAt |
| `src/lib/components/Note/blocks/blockHandles.ts` | 701 | blockDragFor, scrollerOf, BlockHandles |
| `src/lib/components/Note/blocks/clickBelow.ts` | 44 | needsParagraphBelow, ClickBelow |
| `src/lib/components/Note/blocks/dragPreview.ts` | 86 | previewParts, createPreview |
| `src/lib/components/Note/blocks/fileFacts.ts` | 37 | FileGlyph, formatFileSize, fileGlyph, fileTypeLabel, playableKind |
| `src/lib/components/Note/blocks/holdToLift.ts` | 161 | HoldToLift, holdToLift |
| `src/lib/components/Note/blocks/moveBlock.ts` | 215 | BlockUnit, Slot, isContainer, isList, unitChain, outerAndInner, unitsAtSelection, containers, slotsOf, canDrop, isNoOp, moveBlock, historyBoundary |
| `src/lib/components/Note/blocks/noteImageView.ts` | 177 | MIN_IMAGE_WIDTH, ImageInspectRequest, clampImageWidth, noteImageView |
| `src/lib/components/Note/chords.ts` | 2 | HIGHLIGHT_CHORD |
| `src/lib/components/Note/dock/ColourPicker.svelte` | 365 |  |
| `src/lib/components/Note/dock/DockButton.svelte` | 183 |  |
| `src/lib/components/Note/dock/DockColourPanel.svelte` | 196 |  |
| `src/lib/components/Note/dock/DockLayoutPanel.svelte` | 163 |  |
| `src/lib/components/Note/dock/DockMenu.svelte` | 337 |  |
| `src/lib/components/Note/dock/DockScroller.svelte` | 94 |  |
| `src/lib/components/Note/dock/DockSizePanel.svelte` | 80 |  |
| `src/lib/components/Note/dock/EditorDock.svelte` | 1405 |  |
| `src/lib/components/Note/dock/NoteFigure.svelte` | 191 |  |
| `src/lib/components/Note/dock/commands.ts` | 438 | BlockKind, BLOCK_LABELS, BLOCK_KINDS, UploadSource, BlockHow, BlockChoice, BlockAvailability, blockChoices, ALIGNMENT_LABELS, CODE_LANGUAGES, ColumnLayout, columnLayouts, sameLayout, currentBlock, setBlock, inBlankBlock, openSlashMenu, canMoveListItem, ListActions, describeListActions, moveListItem, convertList, moveImageIntoColumns, normalizeUrl, pastedLinkTarget, linkForSelection, normalizeColour, canMoveBlock, moveBlock, canMoveUnit, moveUnit |
| `src/lib/components/Note/dock/dockContext.svelte.ts` | 28 | createDockContext |
| `src/lib/components/Note/dock/dockContext.ts` | 178 | DockLayer, ListKind, DockContext, describeDock, sameDock |
| `src/lib/components/Note/dock/dockEdge.ts` | 39 | DOCK_SELECTOR, CARET_DOCK_GAP, dockTopEdge, CaretScrollInput, caretScrollDelta, overlapUnderDock, scrollParentOf |
| `src/lib/components/Note/dock/editPreview.ts` | 87 | createEditPreview |
| `src/lib/components/Note/dock/icons.ts` | 130 | icons, IconName, tableIcons |
| `src/lib/components/Note/dock/plan.ts` | 277 | DockMetrics, MOUSE_METRICS, TOUCH_METRICS, DockGroupId, dockGroups, ToolId, DockRows, DockRowsInput, TABLE_GROUP_STARTS, dockRows, desktopTools |
| `src/lib/components/Note/dock/status.ts` | 34 | SaveState, PersistenceSnapshot, saveStateOf, saveLabel, NoteCounts |
| `src/lib/components/Note/dock/tableGlyphs.ts` | 41 | TableGlyph, tableGlyph |
| `src/lib/components/Note/dock/visibleArea.ts` | 114 | EDGE_INSET, MENU_GAP, TOP_GAP, MIN_ROOM, Area, Placement, PlaceInput, readArea, placeBox, outside |
| `src/lib/components/Note/editorContext.svelte.ts` | 46 | createEditorContext |
| `src/lib/components/Note/editorContextState.ts` | 132 | EditorContextKind, TableCellContext, EditorContext, describeEditorContext, sameEditorContext |
| `src/lib/components/Note/extensions/columns/commands.ts` | 377 | ColumnsCommand, insertColumns, addColumn, removeColumn, setColumnWidth, setColumnWidths, widthsTransaction, flattenedContent, unwrapColumns, moveToNextColumn, moveToPreviousColumn, goToColumn |
| `src/lib/components/Note/extensions/columns/context.ts` | 65 | COLUMNS_NODE, COLUMN_NODE, ColumnsLocation, ColumnsContext, locateColumns, columnsContext, columnOffset |
| `src/lib/components/Note/extensions/columns/extension.ts` | 154 | Column, Columns |
| `src/lib/components/Note/extensions/columns/index.ts` | 8 | columnsExtensions |
| `src/lib/components/Note/extensions/columns/nodeView.ts` | 344 | columnsNodeView |
| `src/lib/components/Note/extensions/columns/normalize.ts` | 93 | normalizeColumns, createColumnsNormalizer, createColumnsActivePlugin |
| `src/lib/components/Note/extensions/columns/reveal.ts` | 50 | reducedMotion, revealCaretColumn, createColumnsRevealPlugin |
| `src/lib/components/Note/extensions/columns/widths.ts` | 295 | MIN_COLUMNS, MAX_COLUMNS, MIN_WIDTH, MAX_WIDTH, COLUMN_FLOOR_PX, SNAP_DISTANCE, SNAP_DISTANCE_MANY, minWidthFor, snapDistanceFor, equalWidths, TWO_COLUMN_PRESETS, presetBoundaries, isValidColumnCount, normalizeWidths, widthsAfterRemoving, boundariesOf, boundaryLimits, dragBoundary, sameWidths, widthsTemplate, resizeColumn, widthsAfterAdding, parseWidthsAttribute |
| `src/lib/components/Note/extensions/spellMarks.ts` | 292 | Ranges, CheckTexts, errorKind, forgetMisspelling, recheckSpelling, SpellMarks |
| `src/lib/components/Note/extensions/table/scrollBar.ts` | 54 | FADE_LEFT_PX, FADE_RIGHT_PX, MIN_THUMB_PX, ScrollMetrics, scrollMetrics, fadesFor, scrollForPointer |
| `src/lib/components/Note/extensions/table/tableControls.ts` | 577 | tableControlsFor, TableControls |
| `src/lib/components/Note/extensions/table/tableMenu.ts` | 140 | TableMenuItem, OpenTableMenu, openTableMenu |
| `src/lib/components/Note/extensions/table/tableModel.ts` | 78 | TableAt, tableAt, selectRowOf, selectColumnOf, selectFirstCell, setPinFirstColumn, caretTableWrapper |
| `src/lib/components/Note/extensions/table/tableNode.ts` | 54 | PIN_FIRST_COLUMN_CLASS, NoteTable |
| `src/lib/components/Note/extensions/table/touchResize.ts` | 179 | TABLE_COLUMN_FLOOR_PX, TABLE_PREVIEW_MIN_PX, flooredWidth, TableTouchResize |
| `src/lib/components/Note/extensions/textStyle/cardFontSize.ts` | 27 | CardFontSize |
| `src/lib/components/Note/extensions/textStyle/clearFormatting.ts` | 74 | clearFormattingTransaction, ClearFormatting |
| `src/lib/components/Note/extensions/textStyle/colorMath.ts` | 131 | Rgb, normalizeHex, hexToRgb, rgbToHex, Colour, parseColour, blend, luminance, contrastRatio, hueOf, Hsv, rgbToHsv, hsvToRgb |
| `src/lib/components/Note/extensions/textStyle/defaultStyle.ts` | 217 | DefaultStyle, DefaultStyleKey, DefaultStylePatch, DEFAULT_STYLE_KEYS, TODAYS_LOOK, FULL_LINE_WIDTH, NOTE_PAGE_LINE_WIDTH, STYLE_LIMITS, sanitizeDefaultStyle, mergeDefaultStyle, isEmptyDefaultStyle, sameDefaultStyle, PropertyLayers, resolveProperty, resolveDefaultStyle, withLineWidthDefault, defaultStyleVars, defaultStyleCss, cardStyleCss, noteDefaultStyleOf |
| `src/lib/components/Note/extensions/textStyle/fonts.ts` | 168 | FontFaceFile, FontEntry, FONTS, SYSTEM_FONT_STACK, fontById, fontByStack, bundledFontFiles, installBundledFonts |
| `src/lib/components/Note/extensions/textStyle/highlight.ts` | 91 | PaletteHighlight |
| `src/lib/components/Note/extensions/textStyle/index.ts` | 106 | TEXT_ALIGNMENTS, TextAlignment, createTextStyleExtensions |
| `src/lib/components/Note/extensions/textStyle/noteDefaultStyle.ts` | 69 | getNoteDefaultStyle, NoteDefaultStyle |
| `src/lib/components/Note/extensions/textStyle/palette.ts` | 173 | TokenReader, PaletteGroup, PaletteColour, GROUND_TOKEN, SURFACE_TOKEN, INK_TONES, HUES, SIGNAL_TOKENS, TEXT_PRESET_IDS, HIGHLIGHT_PRESET_IDS, HIGHLIGHT_ALPHA, BASE_TEXT_ALPHA, readCssToken, groundRgb, surfaceRgb, resolvePalette, useTokenReader, palette, presetColours, paletteEntryFor, highlightFill, baseTextOnHighlight, highlightContrast, paletteHighlightContrast, isHexColour |
| `src/lib/components/Note/extensions/textStyle/sizes.ts` | 66 | SizeStep, SIZE_STEPS, CUSTOM_SIZE_PX, REFERENCE_SIZE_PX, clampCustomSize, customSizeValue, sizeStepFor, isCustomSize, sizePx, sizeRatio, cardSizeValue |
| `src/lib/components/Note/extensions/textStyle/writingOptions.ts` | 76 | WritingOption, WRITING_OPTIONS, optionIdFor, valueForOption |
| `src/lib/components/Note/extensions/veil/Veil.ts` | 53 | Veil |
| `src/lib/components/Note/extensions/veil/atomic.ts` | 94 | normalizeSelection, jumpOver, selectBeforeDelete, coveredSegment, isCovered |
| `src/lib/components/Note/extensions/veil/constants.ts` | 7 | VEIL_MARK, VEIL_DECOY_NODE, VEIL_MASK, HIDDEN_LABEL, HEAVY_GLITCH_CAP, DECOY_CLASS |
| `src/lib/components/Note/extensions/veil/decoy.ts` | 136 | DecoyKind, DecoyInput, DecoyOptions, hashString, randomFrom, wordWidthEm, wordWidths, textSeed, decoyKindOf, revealStyle, decoySpec |
| `src/lib/components/Note/extensions/veil/index.ts` | 12 | veilExtensions |
| `src/lib/components/Note/extensions/veil/noise.ts` | 39 | random, fillGrain, grainTile |
| `src/lib/components/Note/extensions/veil/plugin.ts` | 293 | VeilPluginState, veilKey, createVeilId, veilStateOf, revealMeta, revealVeil, freshenPastedIds, clipboardTextOf, handleVeilKey, createVeilPlugin |
| `src/lib/components/Note/extensions/veil/preview.ts` | 90 | maskVeilsInJson, concealVeilsForPreview, VeilPreviewMark, VeilDecoyNode |
| `src/lib/components/Note/extensions/veil/regions.ts` | 373 | Rect, Piece, Region, SAME_LINE_GAP, STACK_GAP, BRIDGE_GAP, BLOCK_GAP, PAD_X, PAD_Y, right, bottom, sameLine, linked, inflate, touches, VIEW_REACH, ViewInput, viewWindow, MAX_SETTLE_PASSES, settleStep, takeTouching, buildRegions, regionOf, coversPoint |
| `src/lib/components/Note/extensions/veil/segments.ts` | 43 | VeilSegment, veilIdOf, collectSegments, segmentsOf |
| `src/lib/components/Note/extensions/veil/signal.ts` | 685 | SignalLayer, createSignalLayer, trackDecoysIn, signalStats |
| `src/lib/components/Note/extensions/veil/toggle.ts` | 149 | applyVeilToggle |
| `src/lib/components/Note/keyboardShortcuts.ts` | 51 | KeyboardShortcutsOptions, keyboardShortcutsExtension |
| `src/lib/components/Note/menus/MenuGlyph.svelte` | 38 |  |
| `src/lib/components/Note/menus/chipNames.ts` | 3 | DATE_CHIP_NAME, TAG_CHIP_NAME |
| `src/lib/components/Note/menus/chipNodeViews.svelte.ts` | 140 | DateChipViewOptions, TagChipViewOptions, DateChipView, TagChipView |
| `src/lib/components/Note/menus/chipNodes.ts` | 84 | DateChip, TagChip |
| `src/lib/components/Note/menus/chipText.ts` | 29 | chipPlainText, chipStoredText |
| `src/lib/components/Note/menus/context.ts` | 11 | isSuggestionAllowed |
| `src/lib/components/Note/menus/copy.ts` | 25 | editorMenuCopy |
| `src/lib/components/Note/menus/dateMenu.ts` | 104 | DateMenuOptions, dateChipContent, DateMenu |
| `src/lib/components/Note/menus/dates.ts` | 166 | DateChoice, DateMenuItem, DATE_MENU_ITEMS, filterDateItems, dateMenuHint, readDateItems, toIsoDate, parseIsoDate, resolveRelativeDate, formatChipDate, formatChipDisplayDate, formatRelativeChipDate |
| `src/lib/components/Note/menus/dayClock.ts` | 35 | watchDay |
| `src/lib/components/Note/menus/menuGlyphs.ts` | 22 | menuGlyphs, MenuGlyphName, isMenuGlyph |
| `src/lib/components/Note/menus/menuKeys.ts` | 117 | NO_HIGHLIGHT, MenuKeyAction, resolveMenuKey, keepHighlight, MenuKeyOutcome, MenuController |
| `src/lib/components/Note/menus/menuPlacement.ts` | 61 | MENU_MAX_HEIGHT, VIEWPORT_PADDING, MENU_GAP, MIN_USEFUL_HEIGHT, MenuSide, MenuSpaceInput, MenuPlacement, placeMenu, clampLeft |
| `src/lib/components/Note/menus/safeAreaTop.ts` | 14 | safeAreaTop |
| `src/lib/components/Note/menus/suggestionRenderer.ts` | 287 | MenuAdapter, createMenuRenderer |
| `src/lib/components/Note/menus/tagBinding.ts` | 36 | MemoryTagStore, createTagBinding |
| `src/lib/components/Note/menus/tagMenu.ts` | 74 | TagMenuOptions, tagChipContent, TagMenu |
| `src/lib/components/Note/menus/tagNames.ts` | 16 | collectTagNamesFromJson |
| `src/lib/components/Note/menus/tagRow.ts` | 136 | ROW_NAME_LIMIT, SUGGESTION_LIMIT, PlainChip, TagSuggestion, cutTagName, rowSuggestions, plainTagChips, mapPlainChips, restoreTagChips, removalMessage, lineCount |
| `src/lib/components/Note/menus/tagSync.ts` | 68 | TagChange, collectTagNames, diffTagNames, createTagSyncPlugin, TagSyncOptions, TagChipSync |
| `src/lib/components/Note/menus/tags.ts` | 61 | TagRow, buildTagRows, tagsMatchingPrefix, tagRowEntry, tagMenuHint |
| `src/lib/components/Note/menus/titleFilter.ts` | 8 | filterByTitle |
| `src/lib/components/Note/menus/triggerGuards.ts` | 36 | MENU_PRIORITY, isTypingTransaction, createTriggerOptions |
| `src/lib/components/Note/menus/triggerRules.ts` | 88 | TriggerChar, TriggerMatch, ATOM_PLACEHOLDER, isDateQuery, isTriggerPrefix, findTriggerMatch, textBeforeCaret, createFindSuggestionMatch |
| `src/lib/components/Note/menus/types.ts` | 20 | MenuEntry, MenuViewState, DatePickRequest |
| `src/lib/components/Note/noteChrome.svelte.ts` | 118 | PanelClose, SpotRequest, noteChrome |
| `src/lib/components/Note/noteHeader.ts` | 143 | HEADER_EDGE_SLACK, BAR_FADE_PX, BarState, BarInput, initialBar, nextBar, barSettleTarget, barSettled, barSurfaceOpacity, barTitleOpacity, barCover, CaretBand, caretShift, ShrinkCoverInput, shrinkCoveredCaret, createShrinkWatch, HeaderAnchor, HeaderAnchorInput, headerAnchor, textTopInView, revealsBarAfterShow, HOLD_GAP_BARS, holdGapFor, holdGapCollapsible |
| `src/lib/components/Note/notePreview.ts` | 70 | renderNotePreview, sizePreviewImages |
| `src/lib/components/Note/noteScroll.ts` | 469 | NoteScrollOptions, createNoteScroll, NoteScroll |
| `src/lib/components/Note/numberEntry.ts` | 116 | NumberLimits, parseNumberDraft, clampNumber, roundTo, formatNumber, liveValue, committedValue, ScrubZone, ZONE_DISTANCES_PX, COARSE_FACTOR, FINE_FACTOR, smallestUnit, scrubZones, zoneIndexFor, advanceScrub, arrowStep, distanceFromBand |
| `src/lib/components/Note/panel/NotePanel.svelte` | 878 |  |
| `src/lib/components/Note/panel/NoteSection.svelte` | 455 |  |
| `src/lib/components/Note/panel/PageSection.svelte` | 325 |  |
| `src/lib/components/Note/panel/PanelButton.svelte` | 150 |  |
| `src/lib/components/Note/panel/PanelGroup.svelte` | 58 |  |
| `src/lib/components/Note/panel/editorFocus.ts` | 20 | caretIsInView, returnFocusToEditor |
| `src/lib/components/Note/panel/keyboardMemory.ts` | 4 | rememberedKeyboardHeight |
| `src/lib/components/Note/panel/panelState.ts` | 211 | PANEL_SECTIONS, PanelSection, DEFAULT_PANEL_SECTION, SECTION_LABELS, NoteSpot, PanelRequest, isPanelSection, requestForControl, sectionToShow, spotToShow, DEFAULT_PANEL_HEIGHT_PX, MIN_PANEL_HEIGHT_PX, PANEL_SCREEN_SHARE, PanelHeightInput, panelHeightFor, NOTE_STRIP_PX, EXPAND_SNAP_SHARE, EXPAND_FLING_PX_PER_MS, expandedPanelHeight, PanelDrag, clampPanelDrag, dragEndsExpanded, KEYBOARD_RETURN_SLACK_PX, KEYBOARD_RETURN_TIMEOUT_MS, KEYBOARD_SLIDE_MS, keyboardHasReplacedPanel, PanelPlacement, placementFor, SwapRule, swapRuleFor, LiftInput, isLifted, isTextEntry, pressKeepsFieldFocus, noteHasTasks, spotScrollTop, spotInView |
| `src/lib/components/Note/panel/phoneKeyboard.ts` | 83 | KeyboardHold, holdKeyboardDown, holdAlso, releaseKeyboard |
| `src/lib/components/Note/slashCommands.ts` | 108 | BlockInsertion, UploadHandlers, uploadHandlers, createSlashCommandsExtension |
| `src/lib/components/Note/taskCompletionTracker.ts` | 107 | TaskCompletionTracker, createTaskCompletionTracker |
| `src/lib/components/Note/taskControlTarget.ts` | 39 | nearestTaskControl, redirectTaskControl |
| `src/lib/components/Note/tiptapExtensions.ts` | 378 | PREVIEW_IMAGE_SOURCE, TaskItemState, createSharedNoteExtensions, createEditorImageExtension, StaticFileAttachmentExtension, createNotePreviewExtensions |
| `src/lib/components/Note/writingSpace.svelte.ts` | 115 | writingSpace |
| `src/lib/components/Note/writingSpace.ts` | 105 | CountMode, nextCountMode, CountParts, countParts, countLabel, SAVE_PULSE_MIN_MS, DockForm, DockState, DockAction, reduceDock, dockFormOf, FocusState, FOCUS_MODE, OPEN_PAGE, inFocusMode, FocusToggle, toggleFocus |
| `src/lib/components/Notice.svelte` | 265 |  |
| `src/lib/components/Opening/Opening.svelte` | 370 |  |
| `src/lib/components/Opening/launch.ts` | 47 | aimsAtDestination, shouldPlayOpening |
| `src/lib/components/Opening/lotusPaths.ts` | 12 | LOTUS_VIEWBOX, LOTUS_PATHS |
| `src/lib/components/Opening/state.svelte.ts` | 2 | opening |
| `src/lib/components/Palette/OverlayField.svelte` | 221 |  |
| `src/lib/components/Palette/Palette.svelte` | 168 |  |
| `src/lib/components/Palette/PaletteHost.svelte` | 43 |  |
| `src/lib/components/Palette/Results.svelte` | 79 |  |
| `src/lib/components/Palette/Row.svelte` | 184 |  |
| `src/lib/components/Palette/Toggle.svelte` | 48 |  |
| `src/lib/components/Palette/capturePlan.ts` | 24 | runsInPlace, captureIdFor, landsAfterIngest |
| `src/lib/components/Palette/composerReady.ts` | 21 | composerReady |
| `src/lib/components/Palette/paletteState.svelte.ts` | 428 | PaletteHost, palette |
| `src/lib/components/Palette/shortcut.ts` | 33 | ShortcutOwner, searchShortcutHint, isSearchShortcut, shortcutOwner |
| `src/lib/components/PinnedStrip.svelte` | 67 |  |
| `src/lib/components/Places/LibraryLink.svelte` | 17 |  |
| `src/lib/components/Places/Place.svelte` | 34 |  |
| `src/lib/components/Places/PlaceField.svelte` | 659 |  |
| `src/lib/components/Places/PlaceGlance.svelte` | 112 |  |
| `src/lib/components/Places/PlaceHead.svelte` | 23 |  |
| `src/lib/components/Places/PlaceIndex.svelte` | 156 |  |
| `src/lib/components/Places/PlacesFrame.svelte` | 369 |  |
| `src/lib/components/Places/SettingsLink.svelte` | 18 |  |
| `src/lib/components/Places/customSizeEntry.ts` | 17 | CUSTOM_SIZE_PAUSE_MS, typedCustomSize, sizeToApplyWhilePaused |
| `src/lib/components/Places/deep/DeepScene.svelte` | 100 |  |
| `src/lib/components/Places/deep/detect.ts` | 75 | AboutMark, Reading, Trigger, detectSurge |
| `src/lib/components/Places/deep/gaps.ts` | 22 | fieldShows |
| `src/lib/components/Places/deep/pose.ts` | 241 | DeepDeps, createDeepPose, surgeStack |
| `src/lib/components/Places/deep/surge.svelte.ts` | 81 | SurgeKind, Surge, SURGE_MS, surgeState, startSurge, holdSurge, releaseSurge, surgeEnvelope |
| `src/lib/components/Places/deep/veil.ts` | 33 | createVeil |
| `src/lib/components/Places/deep/zones.ts` | 104 | ZONE_SELECTOR, createClearZones, ClearZones |
| `src/lib/components/Places/display/DisplayTab.svelte` | 134 |  |
| `src/lib/components/Places/fx/AboutScene.svelte` | 156 |  |
| `src/lib/components/Places/fx/AnalysisFx.svelte` | 268 |  |
| `src/lib/components/Places/fx/AnalysisScene.svelte` | 83 |  |
| `src/lib/components/Places/fx/BackupLabel.svelte` | 68 |  |
| `src/lib/components/Places/fx/BackupScene.svelte` | 112 |  |
| `src/lib/components/Places/fx/DevicesFx.svelte` | 32 |  |
| `src/lib/components/Places/fx/DevicesLabel.svelte` | 50 |  |
| `src/lib/components/Places/fx/DevicesScene.svelte` | 304 |  |
| `src/lib/components/Places/fx/TrashFx.svelte` | 103 |  |
| `src/lib/components/Places/fx/TrashScene.svelte` | 87 |  |
| `src/lib/components/Places/fx/conflictIds.ts` | 3 | MINE_ID, THEIRS_ID |
| `src/lib/components/Places/fx/conflictPair.svelte.ts` | 90 | ConflictSide, ConflictView, conflictPair |
| `src/lib/components/Places/fx/poses.ts` | 409 | FieldPlace, AboutPhase, BackupMode, Light, World, SOON_DAYS, SYNC_WINDOW_MS, isWideRect, lightSpots, TRASH_AXIS, photoLike, affects, neutralPose, blend, createPoses |
| `src/lib/components/Places/fx/reads.svelte.ts` | 91 | StoredReads, storedReads, wordsOf, loadStoredReads, forgetStoredReads, memoriesWithStoredText |
| `src/lib/components/Places/fx/signals.svelte.ts` | 187 | ProducerId, DeviceFocus, TrashRow, Departure, ExportPhase, RestorePhase, placeSignals, previewProducer, previewReading, ARRIVAL_PULSE_MS, arrivalIsCurrent, noteModelArrival, noteSync, noteDeviceFocus, notePhrase, noteTrashRows, noteTrashHover, noteTrashConfirm, noteRestored, noteDeleted, noteBackupFocus, beginExport, endExport, beginVerify, endVerify, previewProducerRow, previewBackupRow, resetSignals |
| `src/lib/components/Places/fx/similarity.ts` | 54 | Grouping, groupBySimilarity |
| `src/lib/components/Places/fx/subject.svelte.ts` | 135 | Subject, Visual, visualOf, estimateSubject, ensureVisual |
| `src/lib/components/Places/fx/trashAxis.ts` | 222 | LIFE_DAYS, TrashEntry, AxisSlot, AxisGeometry, depthOf, cardScale, spreadOrder, layoutTrashAxis |
| `src/lib/components/Places/indexReturn.ts` | 38 | noteSettingsNavigation, replaceSettingsEntry, returnToSettingsIndex |
| `src/lib/components/Places/libraryReturn.ts` | 59 | rememberLibraryExit, leaveLibraryExit, goToLibrary |
| `src/lib/components/Places/openPlace.ts` | 9 | openPlace |
| `src/lib/components/Places/placeFocus.svelte.ts` | 64 | HOVER_REST_MS, TOUCH_HOLD_MS, placeFocus |
| `src/lib/components/Places/rovingFocus.ts` | 17 | rovingFocus |
| `src/lib/components/Places/ui/Btn.svelte` | 40 |  |
| `src/lib/components/Places/ui/Disclosure.svelte` | 21 |  |
| `src/lib/components/Places/ui/Field.svelte` | 32 |  |
| `src/lib/components/Places/ui/Group.svelte` | 23 |  |
| `src/lib/components/Places/ui/Notice.svelte` | 24 |  |
| `src/lib/components/Places/ui/Panel.svelte` | 18 |  |
| `src/lib/components/Places/ui/Row.svelte` | 92 |  |
| `src/lib/components/Places/ui/Seg.svelte` | 21 |  |
| `src/lib/components/Places/ui/SegmentedControl.svelte` | 42 |  |
| `src/lib/components/Places/ui/rowIds.ts` | 5 | RowIds |
| `src/lib/components/Places/writing/OpenPage.svelte` | 140 |  |
| `src/lib/components/Places/writing/WritingTab.svelte` | 162 |  |
| `src/lib/components/Places/writing/extract.ts` | 177 | VisibleNote, visibleNoteLength, extractVisibleNote |
| `src/lib/components/Places/writing/prose.ts` | 9 | DEFAULT_PARAGRAPHS |
| `src/lib/components/Places/writing/read.ts` | 13 | readOpenPage |
| `src/lib/components/Places/writing/session.ts` | 54 | OpenPageLoader, OpenPageSession |
| `src/lib/components/Places/writing/source.ts` | 211 | OPEN_PAGE_BATCH_SIZE, OPEN_PAGE_SOURCE_LIMIT, OPEN_PAGE_CHARACTER_LIMIT, SourceIdentity, SourceNote, OpenPageSelection, OpenPageDatabase, sourceIdentity, composeOpenPage, defaultOpenPage, selectOpenPage, selectedCharacterCount |
| `src/lib/components/Privacy/LocationPromptDialog.svelte` | 151 |  |
| `src/lib/components/Privacy/LocationPromptHost.svelte` | 18 |  |
| `src/lib/components/Protected/DeletedRecovery.svelte` | 167 |  |
| `src/lib/components/Protected/PendingRemoval.svelte` | 124 |  |
| `src/lib/components/Protected/ProtectedAutomaticBanner.svelte` | 178 |  |
| `src/lib/components/Protected/ProtectedComposer.svelte` | 238 |  |
| `src/lib/components/Protected/ProtectedFileResume.svelte` | 81 |  |
| `src/lib/components/Protected/ProtectedPlacement.svelte` | 49 |  |
| `src/lib/components/Protected/RestoringBanner.svelte` | 43 |  |
| `src/lib/components/Protected/SealedMedia.svelte` | 21 |  |
| `src/lib/components/Protected/VaultField.svelte` | 68 |  |
| `src/lib/components/Protected/protectedCopy.ts` | 22 | protectedCopy |
| `src/lib/components/RefreshSkeleton.svelte` | 61 |  |
| `src/lib/components/Shell/ActivityRow.svelte` | 239 |  |
| `src/lib/components/Shell/BulkActions.svelte` | 267 |  |
| `src/lib/components/Shell/CaptureHost.svelte` | 614 |  |
| `src/lib/components/Shell/CapturePanel.svelte` | 65 |  |
| `src/lib/components/Shell/DensityNote.svelte` | 43 |  |
| `src/lib/components/Shell/Dock.svelte` | 430 |  |
| `src/lib/components/Shell/Glyph.svelte` | 25 |  |
| `src/lib/components/Shell/Lotus.svelte` | 145 |  |
| `src/lib/components/Shell/LotusChip.svelte` | 82 |  |
| `src/lib/components/Shell/LotusPanel.svelte` | 711 |  |
| `src/lib/components/Shell/LotusSection.svelte` | 182 |  |
| `src/lib/components/Shell/NeedRow.svelte` | 145 |  |
| `src/lib/components/Shell/Popover.svelte` | 115 |  |
| `src/lib/components/Shell/QueryTokens.svelte` | 143 |  |
| `src/lib/components/Shell/QuietLine.svelte` | 162 |  |
| `src/lib/components/Shell/SaveLinkDialog.svelte` | 96 |  |
| `src/lib/components/Shell/ScopePill.svelte` | 148 |  |
| `src/lib/components/Shell/SearchBlock.svelte` | 146 |  |
| `src/lib/components/Shell/SearchDateMenu.svelte` | 302 |  |
| `src/lib/components/Shell/SearchDropdown.svelte` | 264 |  |
| `src/lib/components/Shell/SearchField.svelte` | 1103 |  |
| `src/lib/components/Shell/SearchSuggestions.svelte` | 98 |  |
| `src/lib/components/Shell/Shell.svelte` | 318 |  |
| `src/lib/components/Shell/SpaceTiles.svelte` | 312 |  |
| `src/lib/components/Shell/Stack.svelte` | 65 |  |
| `src/lib/components/Shell/StripGround.svelte` | 39 |  |
| `src/lib/components/Shell/TitleRow.svelte` | 305 |  |
| `src/lib/components/Shell/activityRows.ts` | 174 | ActivityFilter, ACTIVITY_FILTERS, FALLBACK_DETAIL, QUIET_LINES, ActivityRow, RowAction, ActivityCounts, mergeEvents, countEvents, filterEvents, startOfDay, buildRows, rowHeights, timeLabel, stateWord, metaLine, workLine, rowAction, unseenErrorIds |
| `src/lib/components/Shell/captureState.svelte.ts` | 36 | SealedCaptureTarget, captureHost |
| `src/lib/components/Shell/chrome.svelte.ts` | 84 | trackChrome |
| `src/lib/components/Shell/compose.ts` | 35 | COMPOSER_INPUT, registerComposerStart, startNote |
| `src/lib/components/Shell/dateLabel.ts` | 71 | dateBlockLabel |
| `src/lib/components/Shell/dateMenuModel.ts` | 568 | MONTH_ABBREVIATIONS, WEEKDAY_NAMES, DateFormatOptions, DateFormatter, MenuChoice, MenuSection, DateMenu, MenuCursor, plainDateFormatter, weekdayName, monthYearLabel, adjacentMonthText, normalizeTyped, buildDateMenu, menuSections, moveMenuCursor, choiceAt |
| `src/lib/components/Shell/density.svelte.ts` | 69 | setDensity, stepDensity, pinchDensity |
| `src/lib/components/Shell/density.ts` | 25 | DENSITY_ORDER, PINCH_STEP_RATIO, stepLayout, pinchDirection |
| `src/lib/components/Shell/dropdownModel.ts` | 283 | ValueKind, MenuVariant, RowAction, DropdownRow, DropdownMenu, DropdownContext, BlockStatus, NO_MEMORIES_WITH_TAG, DEFAULT_TAG_LIMIT, optionId, activeOptionId, rowAtCursor, dropdownContext, toggleExcludeText, mergeTagPool, blockNote, buildDropdown |
| `src/lib/components/Shell/focusKeeper.ts` | 117 | keepFocus |
| `src/lib/components/Shell/glyphs.ts` | 40 | GLYPHS, GlyphName |
| `src/lib/components/Shell/hold.ts` | 80 | hold |
| `src/lib/components/Shell/lotusLayout.ts` | 192 | SectionId, LOTUS_METRICS, FIXED_HEIGHT, SectionPlan, Allocation, allocateSections, extendedBody, panelBudget, sectionBodies, metricVars |
| `src/lib/components/Shell/lotusState.svelte.ts` | 15 | lotus |
| `src/lib/components/Shell/lotusView.ts` | 61 | LotusInput, LotusChip, LotusView, lotusView |
| `src/lib/components/Shell/motion.ts` | 86 | reducedMotion, motionMs, widen, rise, noticeFlight |
| `src/lib/components/Shell/openNeed.ts` | 20 | openNeed, fixNeed |
| `src/lib/components/Shell/panelState.svelte.ts` | 35 | shellUi, togglePanel, closePanel, revealDockSearch, foldDockSearch |
| `src/lib/components/Shell/recentStore.ts` | 54 | readRecents, rememberRecentSearch |
| `src/lib/components/Shell/recents.ts` | 32 | RECENT_SEARCH_LIMIT, rememberSearch, parseRecents |
| `src/lib/components/Shell/scrollIntent.ts` | 49 | CONDENSE_AFTER_PX, HIDE_AFTER_PX, DOWN_TRAVEL_PX, UP_TRAVEL_PX, END_ZONE_PX, ScrollIntent, ScrollSample, keyboardLift, nextScrollIntent |
| `src/lib/components/Shell/search.svelte.ts` | 554 | PUSH_DELAY_MS, SearchModel, search |
| `src/lib/components/Shell/searchKeyboard.ts` | 174 | IME_KEY_CODE, SUMMARY_LIMIT, SCROLL_EDGE, KeyAction, KeyState, KeyOutcome, ImeKeyEvent, EntryScroll, VisibleBlocks, blockDomId, selectionAnnouncement, isImeKey, visibleBlocks, firstSelectable, stepKey, entryScrollTarget, valueToRestore |
| `src/lib/components/Shell/searchMenu.ts` | 112 | TAG_POOL_LIMIT, TypedMenu, dateChunk, typedMenu, openedMenu, poolPrefixFor, choiceBlockText, stepMenuCursor, menuRows, blockStatusAt |
| `src/lib/components/Shell/spaceRows.ts` | 29 | matchSpaces, spaceItems, visibleSpaceCount, allRowVisible |
| `src/lib/components/Shell/trackWidth.svelte.ts` | 25 | trackWidth |
| `src/lib/components/Shell/types.ts` | 23 | ShellContext, PanelName, CAPTURE_STARTS, CaptureId, CaptureStarter |
| `src/lib/components/Spaces/AddToExistingSpaceSheet.svelte` | 251 |  |
| `src/lib/components/Spaces/AutomaticSpaceLabel.svelte` | 16 |  |
| `src/lib/components/Spaces/NameInPlace.svelte` | 90 |  |
| `src/lib/components/Spaces/QueryEditor.svelte` | 521 |  |
| `src/lib/components/Spaces/QueryPreviewGrid.svelte` | 62 |  |
| `src/lib/components/Spaces/SceneTiles.svelte` | 151 |  |
| `src/lib/components/Spaces/SpaceGlyph.svelte` | 22 |  |
| `src/lib/components/Spaces/SpaceIconPicker.svelte` | 120 |  |
| `src/lib/components/Spaces/SpaceNotice.svelte` | 55 |  |
| `src/lib/components/Spaces/SpacePage.svelte` | 752 |  |
| `src/lib/components/Spaces/SpacePanel.svelte` | 1215 |  |
| `src/lib/components/Spaces/SpacePickerPanel.svelte` | 299 |  |
| `src/lib/components/Spaces/SpaceScene.svelte` | 206 |  |
| `src/lib/components/Spaces/SpacesSection.svelte` | 543 |  |
| `src/lib/components/Switch.svelte` | 50 |  |
| `src/lib/components/SystemTagUI.svelte` | 38 |  |
| `src/lib/components/TagManager.svelte` | 231 |  |
| `src/lib/components/TemporalMemory.svelte` | 692 |  |
| `src/lib/components/Trash/EmptyTrashConfirm.svelte` | 43 |  |
| `src/lib/components/Trash/TrashConfirmSheet.svelte` | 63 |  |
| `src/lib/components/Trash/TrashRow.svelte` | 134 |  |
| `src/lib/components/UseMobileDataButton.svelte` | 27 |  |
| `src/lib/components/VoiceRecorderView.svelte` | 340 |  |
| `src/lib/components/VoiceWaveform.svelte` | 147 |  |
| `src/lib/components/cards/Countdown.svelte` | 61 |  |
| `src/lib/components/cards/CounterFace.svelte` | 297 |  |
| `src/lib/components/cards/CounterMemory.svelte` | 98 |  |
| `src/lib/components/cards/DaysSince.svelte` | 65 |  |
| `src/lib/components/cards/DocumentMemory.svelte` | 308 |  |
| `src/lib/components/cards/Icon.svelte` | 20 |  |
| `src/lib/components/cards/LinkMemory.svelte` | 1078 |  |
| `src/lib/components/cards/MemoryShell.svelte` | 206 |  |
| `src/lib/components/cards/NoteMemory.svelte` | 75 |  |
| `src/lib/components/cards/PhotoMemory.svelte` | 144 |  |
| `src/lib/components/cards/Streak.svelte` | 404 |  |
| `src/lib/components/cards/TodoMemory.svelte` | 246 |  |
| `src/lib/components/cards/VideoMemory.svelte` | 356 |  |
| `src/lib/components/cards/glyphs.ts` | 23 | documentGlyph, linkGlyph, externalGlyph, stackGlyph, starGlyph, leafGlyph, flameGlyph |
| `src/lib/components/index.ts` | 97 |  |
| `src/lib/components/links/LinkGlow.svelte` | 383 |  |
| `src/lib/components/links/LinkPlate.svelte` | 454 |  |
| `src/lib/components/links/shared/Screenshot.svelte` | 130 |  |
| `src/lib/components/links/shared/SiteMark.svelte` | 94 |  |
| `src/lib/components/links/shared/facts.ts` | 122 | compactNumber, fullNumber, keyFact, hasTrouble, statusLine, FactRow, factRows, chipList, domainHue, aspectOf, clampAspect, CAPTURE_CAPTION, originName |
| `src/lib/components/links/shared/types.ts` | 93 | LinkSite, CaptureState, MainImage, Language, GithubFacts, SteamFacts, AnimeFacts, WikipediaFacts, Screenshots, LinkView, CardProps, DetailProps |
| `src/lib/contextMenu/ContextMenu.svelte` | 249 |  |
| `src/lib/contextMenu/ContextMenuHost.svelte` | 148 |  |
| `src/lib/contextMenu/menuState.svelte.ts` | 61 | OpenMenu, EditorHost, contextMenu, registerEditorHost, usePageActions |
| `src/lib/contextMenu/model.ts` | 351 | BlockKind, Run, Item, Section, Spelling, Clipboard, TableActions, Block, PageActions, MenuContext, menuGroups |
| `src/lib/contextMenu/paste.ts` | 21 | PlainFallback, pasteWithFormatting |
| `src/lib/contextMenu/resolve.ts` | 562 | Point, editorAt, editorMenu, readonlyMenu |
| `src/lib/contextMenu/selection.ts` | 11 | meaningfulRange, keepPriorSelection |
| `src/lib/contextMenu/shell.ts` | 119 | MenuOrigin, MenuAnchor, placeMenu, menuItems, menuKeydown, watchDismiss |
| `src/lib/contextMenu/words.ts` | 21 | wordAt, matchApostrophes |
| `src/lib/counters/edits.ts` | 227 | CounterState, CounterMetaPatch, incremented, adjusted, withDayNote, withMeta, withKind, withContinueAsSince, convertedWhenDue |
| `src/lib/db/attachments/methods.ts` | 69 | getAttachment, getAttachmentByHash, deleteAttachment, listAttachments, getThumbsForAttachment, getAttachmentsForMemory, getMemoryTypeFromMime |
| `src/lib/db/attachments/sql.ts` | 40 | getAttachmentQuery, getAttachmentByHashQuery, deleteAttachmentQuery, listAttachmentsQuery, createThumbQuery, getThumbsForAttachmentQuery, deleteThumbsForAttachmentQuery, getAttachmentsForMemoryQuery |
| `src/lib/db/counters.ts` | 368 | localDateString, computeCounterValue, computeStreaks, createCounter, getCounterMeta, getCounterEntries, getCounterEntryForDate, incrementCounter, adjustCounterDayCount, setCounterDayNote, updateCounterMeta, isManualCounterKind |
| `src/lib/db/index.ts` | 117 | getDb, getDbLoadError |
| `src/lib/db/memories/methods.ts` | 162 | createMemory, updateMemory, getMemoryWithAttachments, listMemoriesWithAttachments, MemoryIndexRow, listMemoryIndex, listRecentMemoryCards, listMemoryCards |
| `src/lib/db/memories/sql.ts` | 167 | createMemoryQuery, updateMemoryQuery, getMemoryQuery, getMemoryWithAttachmentsQuery, listMemoriesWithAttachmentsQuery, listMemoryIndexQuery, CARD_NOTE_BLOCKS, cardBodyOf, voiceCardOf, cardPayloadOf, listMemoryCardsQuery, listRecentMemoryCardsQuery |
| `src/lib/db/spaces/methods.ts` | 246 | getSpaceSummaryById, listSpaces, createSpace, deleteSpace, updateSpaceMeta, updateSpaceVisuals, addMemoriesToSpace, listMemorySpaceIds, removeMemoryFromSpace, setLockedTags, getSpace, lockSpace, resolveLockedSpacesByPassword, addMemoriesToLockedSpace |
| `src/lib/db/spaces/sql.ts` | 277 | listSpacesQuery, getSpaceSummaryByIdQuery, getSpaceBySlugQuery, getSpaceLockedTagsQuery, getSpaceMemoriesQuery, getSpaceDetailBySlugQuery, deleteSpaceQuery, updateSpaceMetaQuery, updateSpaceVisualsQuery, updateSpaceTimestampQuery, validateAttachmentQuery, deleteLockedTagsQuery, insertLockedTagQuery, insertLockedTagsBulkQuery, listMemorySpaceIdsQuery |
| `src/lib/db/tags.ts` | 202 | TagMeta, TagPlacement, TagWithMeta, TagPoolEntry, orderedTagNames, automaticTagKeys, getTagMeta, setTagMeta, listTagPool, listTagsByPrefix, attachTags, applyTagBehaviours, detachTags, removeTagFromRow, getTagsForMemory, getTagsWithMeta, getAutoTagsForMemory |
| `src/lib/db/todos.ts` | 187 | TaskState, ResetTargetScope, ResetSource, TodoMeta, TodoResetEvent, TodoResetEventTask, TodoMemoryRow, TaskItemRow, ResetSummary, TodoMemoryFilter, TaskItemFilter, ensureTodoMeta, getTodoMeta, getTodoResetEvents, getTodoResetEventTasks, listTodoMemories, listTaskItems, listMemoryTaskItems |
| `src/lib/db/voiceNotes.ts` | 79 | getVoiceMeta, updateVoiceMeta, setVoiceTranscript |
| `src/lib/dev/LinkDesignProbe.svelte` | 34 |  |
| `src/lib/dev/agent.ts` | 846 | control, startAgent |
| `src/lib/dev/data.ts` | 217 | SOURCE_PREFIX, SEED_TAG, LOCK_PASSWORD, paragraph, documentBody, notes, links, media |
| `src/lib/dev/heavyInk.ts` | 179 | InkPlan, InkAnnotation, inkStrokes |
| `src/lib/dev/heavySeed.ts` | 468 | HEAVY_PREFIX, HeavyItem, seedHeavyBatch, heavyThumbnails |
| `src/lib/dev/linkCaptureProbe.ts` | 98 | navigate, notify, close, show, inspect |
| `src/lib/dev/linkCommandProbe.ts` | 51 | arm, afterReply, isWaiting, release |
| `src/lib/dev/scaleContent.ts` | 559 | CounterKind, ScaleContent, scaleContent |
| `src/lib/dev/scalePlan.ts` | 209 | ScaleKind, ScaleItem, SCALE_TAGS, FOLD_CARDS, scaleQuotas, scaleZones, scaleLayout, planScale |
| `src/lib/dev/scalePools.ts` | 861 | PLACES, TRAVEL_TOPICS, TRAVEL_QUALIFIERS, DISHES, DISH_STYLES, DISH_VERDICTS, READING_SUBJECTS, READING_FORMS, READING_PARTS, TRAVEL_SHORT, TRAVEL_OPEN, TRAVEL_DETAIL, TRAVEL_CLOSE, TRAVEL_PLAN_ITEMS, TRAVEL_CODE, RECIPE_SHORT, RECIPE_OPEN, RECIPE_DETAIL, RECIPE_CLOSE, INGREDIENTS, METHOD_STEPS, RECIPE_CODE, KITCHEN_RULES, READING_SHORT, READING_OPEN, READING_DETAIL, READING_CLOSE, HIGHLIGHTS, READING_QUESTIONS, READING_CODE, QUOTES, SMALL_TASKS, TODO_LEADS, IMAGE_SUBJECTS, IMAGE_LIGHTS, VIDEO_SUBJECTS, DOCUMENT_KINDS, DOCUMENT_EDITIONS, VOICE_TOPICS, FILE_TITLES, FILE_TEXTS, COUNTDOWN_LEADS, DAYS_SINCE_LEADS, HABITS, HABIT_SUFFIXES, GITHUB_OWNERS, GITHUB_REPOS, GITHUB_DESCRIPTIONS, WIKIPEDIA_FORMS, WIKIPEDIA_DESCRIPTIONS, ARTICLE_STYLES, ARTICLE_HOSTS, ARTICLE_DESCRIPTIONS, GAME_ADJECTIVES, GAME_NOUNS, GAME_DESCRIPTIONS, ANIME_LEADS, ANIME_NOUNS, ANIME_GENRES |
| `src/lib/dev/scaleRandom.ts` | 97 | Random, hashString, createRandom, compose, fill, upperFirst, lowerFirst, slug |
| `src/lib/dev/scaleSeed.ts` | 134 | ScaleHost, seedScale |
| `src/lib/diagnostics/DiagnosticsStatus.svelte` | 41 |  |
| `src/lib/diagnostics/crashCapture.ts` | 57 | CrashFrame, crashFrames, createCrashReporter, sendWebviewFailure |
| `src/lib/diagnostics/errorCapture.ts` | 99 | WebviewFailure, WEBVIEW_ERROR_LIMIT, WEBVIEW_ERROR_WINDOW_MS, describeFailure, createErrorReporter, installErrorCapture |
| `src/lib/diagnostics/navigationTimings.ts` | 74 | operationForNavigation, createNavigationTimings |
| `src/lib/diagnostics/traceMode.svelte.ts` | 37 | traceMode |
| `src/lib/ipc/tauriCore.ts` | 16 | invoke |
| `src/lib/library/library.svelte.ts` | 328 | library |
| `src/lib/library/refreshListSoon.ts` | 26 | refreshListSoon |
| `src/lib/links/captureState.ts` | 130 | platformSupportsCapture, linkFetchingLabel, captureSectionVisible, captureState |
| `src/lib/links/changes.svelte.ts` | 15 | linkRevision, linkChanged, linksReceived |
| `src/lib/links/clipboardUrl.ts` | 13 | clipboardUrl |
| `src/lib/links/draft.ts` | 33 | LinkDraft, linkDraft, rebaseLinkDraft |
| `src/lib/links/savableUrl.ts` | 15 | savableUrl |
| `src/lib/links/saveLink.ts` | 26 | saveLink |
| `src/lib/links/view.ts` | 176 | storedLinkDetails, linkView |
| `src/lib/memory/counterStrip.ts` | 214 | StripUnit, StripZone, StripKind, StripCell, CounterOrigin, daysBetween, dayText, originLine, stripUnit, sinceStrip, untilStrip, nearness, untilLabel, sinceLabel |
| `src/lib/memory/counters.ts` | 29 | DEMO_TODAY, streakHistory, trailingRun |
| `src/lib/memory/steam.ts` | 21 | SteamDetails, steamReviewTone |
| `src/lib/memory/wiki.ts` | 25 | WikiArticle, articleOf |
| `src/lib/memoryStore/channels.ts` | 613 | Gate, ChannelUse, SHARED_CHANNELS |
| `src/lib/memoryStore/context.ts` | 22 | setMemoryStore, onProtectedRoute, memoryStore |
| `src/lib/memoryStore/decisions.ts` | 103 | ProtectedDecision, PROTECTED_DECISIONS, ProtectedAction, protectedAllows |
| `src/lib/memoryStore/detailData.ts` | 18 | DetailData |
| `src/lib/memoryStore/index.ts` | 13 |  |
| `src/lib/memoryStore/noteFileIntake.ts` | 23 | receiveNoteFiles, deliverNoteFiles |
| `src/lib/memoryStore/plain.ts` | 277 | plainMemoryStore, plainSpaceStore |
| `src/lib/memoryStore/plainWriteGuard.ts` | 70 | PLAIN_WRITES, REFUSED_MESSAGE, refusedPlainWrite, refusePlainWrites, plainWritesRefused |
| `src/lib/memoryStore/protected.ts` | 321 | ProtectedMemorySource, createProtectedMemoryStore |
| `src/lib/memoryStore/protectedCreate.ts` | 161 | createProtectedNote, isFreshNote, isBlankNote, dropIfStillEmpty, sealFilesAsMemories, importProtectedMemories |
| `src/lib/memoryStore/protectedDetail.ts` | 35 | detailDataOfProtected |
| `src/lib/memoryStore/protectedPages.ts` | 229 | ProtectedPageContext, protectedMedia, protectedLinks, protectedFiles |
| `src/lib/memoryStore/protectedRescue.ts` | 81 | holdUnsaved, forgetSaved, hasUnsaved, HeldOutcome, saveHeldEdits |
| `src/lib/memoryStore/protectedSeen.ts` | 21 | protectedSeenStore, forgetProtectedSeen |
| `src/lib/memoryStore/sealedBody.ts` | 66 | SealedFile, bodyForEditor, bodyForSeal |
| `src/lib/memoryStore/sealedMaker.ts` | 65 | sealedMakerStore |
| `src/lib/memoryStore/spaceStore.ts` | 111 | SpaceDestination, SpaceStore, SpaceImport, SpaceProfileEdit, refuseSpaceAction, setSpaceStore, spaceStore |
| `src/lib/memoryStore/types.ts` | 121 | EmbedSource, EmbeddedFile, MemoryWriter, TagPlacement, TagWrites, CounterWrites, PlaybackSource, MediaSources, LinkStore, FileExports, MemoryStore |
| `src/lib/memoryStore/vaultSearch.svelte.ts` | 85 | SearchedSpace, createVaultSearch |
| `src/lib/memoryStore/vaultSearchHandoff.ts` | 26 | searchVaultNext, takeVaultSearch |
| `src/lib/memoryStore/vaultSpace.ts` | 197 | vaultSpaceDetail, vaultTagPool, createVaultSpaceStore |
| `src/lib/motion/activity.ts` | 30 | effectPageVisible, effectPageActive, observeEffectActivity |
| `src/lib/motion/prefs.svelte.ts` | 15 | motion, motionEnabled |
| `src/lib/network/copy.ts` | 7 | ONLY_ON_WIFI_LABEL, ONLY_ON_WIFI_NOTE, WAITING_FOR_WIFI |
| `src/lib/pdf/annotationPick.ts` | 217 | AnnotationKind, AnnotationRef, PickTarget, TAP_SLOP, pdfTargets, shapeTargets, pickAll, editorAt, sameRef, TapMemory, nextPick |
| `src/lib/pdf/annotations.ts` | 506 | PdfShape, PdfAnnotationTarget, PdfAnnotationLayer, PdfAnnotationState, isTerminalPdfSaveFailure, verifyPdfOriginalBytes, verifiedPdfOriginalSize, loadPdfAnnotationLayer, savePdfAnnotationLayer, base64Bytes, bytesBase64, layerDelta, joinPdfBytes, annotationDocumentBytes, PdfOpenedFrom, isIncrementalUpdate, capturePdfAnnotationLayer, exportPdfBytes, exportAnnotatedPdfBytes, countPdfMarks |
| `src/lib/pdf/chromeLayers.svelte.ts` | 88 | ColourSlot, createChromeLayers, ChromeLayers |
| `src/lib/pdf/chromePrefsModel.ts` | 16 | ArmableTool, Prefs, sanitizePrefs |
| `src/lib/pdf/closeDispatcher.ts` | 69 | CloseGuard, CloseTarget, createCloseDispatcher |
| `src/lib/pdf/closeGuard.ts` | 21 | registerCloseGuard |
| `src/lib/pdf/commitOpenEditors.ts` | 18 | commitOpenFreeText, hasUnfinishedFreeText |
| `src/lib/pdf/editorGesture.ts` | 103 | EditorGesture, beginEditorGesture, previewEditorGesture, clearEditorGesture, isReplay, commitEditorGesture |
| `src/lib/pdf/editorStyle.ts` | 109 | EditorParam, EditorStyleHost, editorParams, styleFromEditorParams, pushEditorStyle |
| `src/lib/pdf/history.ts` | 150 | HISTORY_STEPS, HistoryStep, EMPTY_LAYER, pdfFingerprint, createPdfHistory, PdfHistory |
| `src/lib/pdf/historyKeys.ts` | 23 | HistoryShortcut, TEXT_ENTRY, OTHER_LAYER, historyShortcut |
| `src/lib/pdf/inkEndPoint.ts` | 169 | extendToLastPoint, drawInkToLastPoint |
| `src/lib/pdf/isPdfReader.ts` | 30 | isPdfReader, readsPdfInline |
| `src/lib/pdf/loupePlacement.ts` | 35 | LOUPE_SIZE, LOUPE_ZOOM, placeLoupe |
| `src/lib/pdf/nativeOriginal.ts` | 65 | NATIVE_CHUNK_BYTES, readNativeOriginal |
| `src/lib/pdf/pdfChromePrefs.svelte.ts` | 59 | loadPdfChromePrefs, pdfChromePrefs |
| `src/lib/pdf/pdfCloseGuard.ts` | 51 | CloseContext, createPdfCloseGuard |
| `src/lib/pdf/pdfStyle.svelte.ts` | 60 | loadPdfStyles, pdfStyle |
| `src/lib/pdf/readerWorker.ts` | 21 | readerWorker, releaseReaderWorker |
| `src/lib/pdf/rowPlan.ts` | 210 | OptionsKind, RowInputs, RowPlan, ROW, optionsWidth, rowWidth, planRow |
| `src/lib/pdf/shapeEditing.ts` | 363 | TOUCH_REACH, MOUSE_REACH, HANDLE_SIZE, HANDLE_INSET, Point, Box, isFilled, polylineDistance, boxDistance, shapeCorners, shapeDistance, ARROWHEAD_LENGTH, ARROWHEAD_HALF_WIDTH, arrowHead, arrowOutline, paintedDistance, hitPdfShape, movePdfShape, ShapeHandle, ShapePart, shapeHandles, handlePoint, handleArea, PdfShapeEdit, beginPdfShapeEdit, editPdfShape, activePoint |
| `src/lib/pdf/shapeStyle.ts` | 128 | ShapeKind, ShapeStyle, ResolvedShapeStyle, SHAPE_DEFAULT_WIDTH, STROKE_MIN_OPACITY, FILL_TINT_OPACITY, isStroke, styleOfShape, shapeStyleFields, newShapeStyleFields, withFillTint, patchShapeStyle, resolveShapeStyle |
| `src/lib/pdf/styleModel.ts` | 189 | EditorTool, ShapeGroup, StyleTool, shapeGroup, TextStyle, PenStyle, HighlightStyle, StyleOf, PdfStyles, STYLE_LIMITS, COLOUR_PRESETS, HIGHLIGHT_PRESETS, defaultStyles, opacityLimits, sanitizeStyle, sanitizeStyles, mergeStyle |
| `src/lib/pdf/touchHighlight.ts` | 136 | startsOnBlankPage, caretAt, HighlightDrag, attachTouchHighlight |
| `src/lib/privacy/locationPrompt.svelte.ts` | 57 | LocationAnswer, locationPrompt |
| `src/lib/privacy/mediaLocationPermission.ts` | 21 | ensureMediaLocationPermission |
| `src/lib/privacy/protectedFiles.ts` | 11 | reviewProtectedFiles |
| `src/lib/privacy/reviewImport.ts` | 205 | ImportSources, ImportReview, needsMediaLocationPermission, reviewImport, applyReviewTo, earliestCaptureDate |
| `src/lib/runes/activity.svelte.ts` | 174 | activity, notice |
| `src/lib/runes/appStatus.svelte.ts` | 189 | appStatus |
| `src/lib/runes/backupProgress.svelte.ts` | 19 | backupProgress |
| `src/lib/runes/cardThumbnail.svelte.ts` | 113 | ThumbnailSource, createCardThumbnail, PosterSubject, CardPoster, createCardPoster |
| `src/lib/runes/conflicts.svelte.ts` | 357 | PreviewState, ConflictNotice, LoadPhase, CopyLink, UnlockState, conflictStore |
| `src/lib/runes/counterCalendar.svelte.ts` | 12 | counterCalendar, requestCounterCalendarDay, clearCounterCalendarRequest |
| `src/lib/runes/detailPanels.svelte.ts` | 50 | detailPanels |
| `src/lib/runes/elementWidth.svelte.ts` | 50 | watchWidth, createPeakWidth |
| `src/lib/runes/enrichment.svelte.ts` | 217 | EnrichmentError, enrichmentStore |
| `src/lib/runes/focusedField.svelte.ts` | 24 | focusedField |
| `src/lib/runes/formFactor.svelte.ts` | 30 | formFactor |
| `src/lib/runes/gridFocus.ts` | 130 | TileRect, FocusMove, visualOrder, neighbourOf, focusMoveFor |
| `src/lib/runes/heldResults.svelte.ts` | 44 | holdEmptyResults |
| `src/lib/runes/heldRows.ts` | 26 | Resolved, NO_ROWS, keptAfter, rowsToShow |
| `src/lib/runes/index.ts` | 36 |  |
| `src/lib/runes/keyboardInset.svelte.ts` | 24 | keyboardInset, holdWindowStill |
| `src/lib/runes/lastBackup.svelte.ts` | 45 | loadLastBackup, lastBackup |
| `src/lib/runes/layers.svelte.ts` | 33 | layers, useLayer, layerWhileAttached |
| `src/lib/runes/mediaPrefs.svelte.ts` | 66 | loadMediaPrefs, mediaPrefs |
| `src/lib/runes/memoryGrid.svelte.ts` | 246 | CardMenuState, memoryGridClass, memoryPageClass, MemoryGrid, setMemoryGrid, getMemoryGrid |
| `src/lib/runes/memoryLayout.svelte.ts` | 47 | loadMemoryLayout, memoryLayout |
| `src/lib/runes/memoryPaging.svelte.ts` | 201 | VaultPeek, PreloadedPage, MemoryPaging, pagerRegistry, consumePagingArrival, ownsArrowKeys, MemoryPagingOptions, createMemoryPaging |
| `src/lib/runes/memorySelection.svelte.ts` | 62 | MemorySelection |
| `src/lib/runes/modelDownloads.svelte.ts` | 226 | modelDownloads |
| `src/lib/runes/network.svelte.ts` | 81 | networkStore |
| `src/lib/runes/noteScenePrefs.svelte.ts` | 90 | NoteScenePace, parseNoteScenePace, loadNoteScenePrefs, noteScenePrefs |
| `src/lib/runes/progressiveCount.svelte.ts` | 70 | ProgressiveCountOptions, createProgressiveCount |
| `src/lib/runes/protectedFilePick.svelte.ts` | 139 | protectedFilePick |
| `src/lib/runes/protectedPoster.svelte.ts` | 79 | PosterSource, createProtectedPoster |
| `src/lib/runes/protectedScope.ts` | 17 | ProtectedScope, setProtectedScope, getProtectedScope |
| `src/lib/runes/restoring.svelte.ts` | 79 | restoringAttachments, unfinishedRemovals, askToFinishRemoval, finishRemovalLater, removalAsked, refreshRestoring, refreshRestoringQuietly, STILL_RESTORING, stillRestoring, deletedRecovery, offerRecovery, recoveryLater |
| `src/lib/runes/semanticSearch.svelte.ts` | 46 | semanticSearch |
| `src/lib/runes/shortcutDefaults.ts` | 15 | ShortcutConfig, SHORTCUT_DEFAULTS |
| `src/lib/runes/shortcuts.svelte.ts` | 43 | shortcutsStore |
| `src/lib/runes/spaces.svelte.ts` | 46 | sessionSpaces, sessionSpaceMemoryIds, spaceSettings |
| `src/lib/runes/sync.svelte.ts` | 240 | SyncPhase, syncStore |
| `src/lib/runes/taskSchedules.svelte.ts` | 77 | taskSchedulesStore |
| `src/lib/runes/taskSelection.svelte.ts` | 66 | taskSelection |
| `src/lib/runes/uiPreferences.svelte.ts` | 63 | loadUiPreferences, uiPreferences |
| `src/lib/runes/updates.svelte.ts` | 226 | AvailableUpdate, UpdateStatus, updateStore |
| `src/lib/runes/viewTransitionTarget.svelte.ts` | 18 | viewTransitionTarget |
| `src/lib/runes/viewportWindow.svelte.ts` | 60 | createViewportWindow |
| `src/lib/runes/virtualMasonry.svelte.ts` | 535 | VirtualEntry, PlacedTile, virtualMasonryFor, VirtualMasonry |
| `src/lib/runes/voiceRecorder.svelte.ts` | 165 | WAVEFORM_CAPACITY, voiceRecorder |
| `src/lib/runes/windowChrome.svelte.ts` | 27 | windowChrome, trackFullscreen |
| `src/lib/runes/writingDefaults.svelte.ts` | 50 | loadWritingDefaults, writingDefaults |
| `src/lib/scene/garden/depth.svelte.ts` | 56 | depthProof, setDepthSwitch, depthCues |
| `src/lib/scene/garden/depth.ts` | 58 | DEPTH_SWITCHES, DepthSwitch, DepthSwitches, TILT_MASTER_PX, noSwitches, cuesFrom, tiltFromAngles, tiltFromPointer |
| `src/lib/scene/garden/ducks.ts` | 112 | duckTracks, duckImage, Ducks |
| `src/lib/scene/garden/garden.ts` | 307 | GardenScene, GardenPhase, DuckClip, WAITING_BEFORE_LIGHT_SECONDS, smoothstep, lightWeight, mistAlpha, arrivalFrame, duckClip, eventFrames, gardenPhase, Ring, Drop, dripsAt, DuckRing, ringAspect, duckRingsAt, GardenFrame, GardenClock, stoneDigitSize |
| `src/lib/scene/garden/marksStill.ts` | 25 | markOverlay |
| `src/lib/scene/garden/pack/manifest.ts` | 164 | scene, framing, marks |
| `src/lib/scene/garden/pack.ts` | 243 | GARDEN, smallGardenStillUrl, gardenStillUrl, loadMarkPixels, loadGardenStatics, DuckEntry, DuckRingBirth, DuckWater, GardenStreams, loadGardenStreams, smallGardenStillOf |
| `src/lib/scene/garden/renderer.ts` | 584 | GardenStatics, ReedLayers, closeStatics, MarkLayers, DuckImage, GardenDraw, TEXTURE_UNITS, DepthCues, NO_DEPTH, STONE_DEPTH, GardenRenderer |
| `src/lib/scene/garden/schedule.ts` | 157 | PERIOD_DAYS, LEAD_SECONDS, CURTAIN, GardenState, Marks, Opening, monthsBetween, gardenState, ducksPeriod, marksOf, openingFor, openingStill, shownState, recordShown, curtainAt, crossFadeAt, curtainLength, YEAR_INDEX, shownWeights |
| `src/lib/scene/garden/shader.ts` | 513 | MAX_RINGS, MAX_DROPS, MAX_DUCKS, MAX_DUCK_RINGS, GUST_VECTORS, BAND_VECTORS, VERTEX, FRAGMENT |
| `src/lib/scene/garden/tier.ts` | 71 | CANVAS_TIERS, SLOW_FRAME_MS, TIER_SAMPLE_FRAMES, readTier, writeTier, judgedTier, TIER_WARMUP_FRAMES, CanvasTier, mipLevel |
| `src/lib/scene/hostedScene.ts` | 54 | HostedProps, HostedKind, SceneInsets, SceneClaim, HostedScene, hostedScene |
| `src/lib/scene/room/after-pack/manifest.ts` | 864 | scene, score, manifest |
| `src/lib/scene/room/after.ts` | 431 | AfterPose, AfterScene, AfterSegment, AfterScore, Affine, ShadowElement, loopTime, invert, breath, farSway, branchAngle, shadowElements, afterMotes |
| `src/lib/scene/room/ambience.ts` | 409 | LOOP_SECONDS, RainTable, RippleTable, AmbienceTables, mod, rainStreaks, rippleRings, SPOT_STRIDE, SPOT_GLINT, SPOT_STEAM, SPOT_MOTE, SPOT_DASH, SPOT_DRIP_GLINT, SpotBatch, joinSpots, glintSpots, STEAM_FADE_SECONDS, SteamStrength, SteamGate, steamSpots, moteSpots, dripSpots, LeafPose, leafPoses, lampFlicker, lanternFlicker, branchDegrees |
| `src/lib/scene/room/framing.ts` | 164 | Box, ViewSize, Framing, FramingBoxes, roomFraming, boxInView, TopChip, roomFramingClearOfChip |
| `src/lib/scene/room/interlude.ts` | 111 | BREATH_SECONDS, DARKEN_SECONDS, BLACK_SECONDS, FADE_SECONDS, InterludeStage, Veil, shadowAt, Interlude, curtainLevel |
| `src/lib/scene/room/lettering.ts` | 20 | PixelRect, labelLines, digitSize |
| `src/lib/scene/room/pack/manifest.ts` | 144 | scene, timing, manifest |
| `src/lib/scene/room/pack.ts` | 296 | ROOM, smallStillUrl, stillUrl, loadStatics, CastFrame, CastSource, loadCast, RestSource, loadRest, CellSource, loadCell, AfterSource, loadAfter, smallStillOf |
| `src/lib/scene/room/phase.ts` | 196 | RoomPhase, FPS, CELL_FRAMES, ARRIVAL_CELL_FRAME, OPENING_LOOP_SECONDS, START_DECODED_FRAMES, CAST_AHEAD_STARTING, CAST_AHEAD_PLAYING, castLookAhead, RoomTarget, RoomGoal, roomGoal, RoomStill, openingStill, ClockFeed, ClockFrame, cellFrameAt, RoomClock |
| `src/lib/scene/room/renderer.ts` | 1281 | Box, RoomStatics, Flicker, LightCrop, RoomVeil, RestStatics, CastEntry, RoomFrameInput, EDGE_FADE, edgeFade, gaussWeights, inverseTurn, roundHalfEven, grainField, RoomRenderer |
| `src/lib/scene/room/seen.ts` | 59 | SeenStore, arrivalSeen, recordArrivalSeen, forgetArrival, browserSeenStore, interludeSeen, recordInterludeSeen |
| `src/lib/scene/room/shaders.ts` | 486 | PLATE_VERTEX, PLATE_FRAGMENT, LIGHT_FRAGMENT, STREAK_VERTEX, STREAK_FRAGMENT, RING_VERTEX, RING_FRAGMENT, RAIN_FRAGMENT, SPOT_VERTEX, SPOT_FRAGMENT, TURN_VERTEX, TURN_FRAGMENT, FULL_VERTEX, UPSCALE_FRAGMENT, BLUR_FRAGMENT, SHARPEN_FRAGMENT, STIR_FRAGMENT, BREATH_FRAGMENT, VEIL_FRAGMENT, SHADOW_VERTEX, SHADOW_FRAGMENT, AFTER_FRAGMENT |
| `src/lib/scene/room/stream.ts` | 155 | StreamSlice, StreamOptions, Decode, decodeBitmap, FrameStream |
| `src/lib/scene/room/today.svelte.ts` | 26 | msToNextSecond, liveToday |
| `src/lib/scene/sceneHost.svelte.ts` | 36 | sceneHost, claimScene |
| `src/lib/scene/sceneSettings.svelte.ts` | 30 | sceneSettings |
| `src/lib/scene/sceneSettings.ts` | 29 | RoomSceneId, ROOM_SCENE, parseScene, MOTION_LEVELS, SceneSettingsValues, SCENE_SETTING_DEFAULTS, parseMotion |
| `src/lib/scene/stage.svelte.ts` | 125 | StageBox, sceneStage, StageView, provideStillStage, stageView, publishBox, publishFraming, publishGardenFraming, publishHeldCount, publishPhase, publishVeil, clearStage |
| `src/lib/scene/stageModules.ts` | 44 | loadRoomStage, loadGardenStage, lazyModule, loadDocumentDetail, loadedDocumentDetail |
| `src/lib/scene/stillCache.ts` | 242 | keepStill, stillDecoding, PaintedSize, KeptPictureLimits, keptPictures, keepSmallStill, paintSmallStill, keepThumbnail, warmThumbnail, forgetMissingThumbnail, paintThumbnail, thumbnailMissing |
| `src/lib/scene/types.ts` | 313 | SceneId, SceneAspect, TimeKey, MotionLevel, TimeMode, Vec2, Vec3, Size, Point, Rect, GradeWeights, KeyStops, PlateKeys, MaskSpec, PlateSpec, SkyView, OpenSky, WaterSpec, LightSpec, LightSet, WeatherKind, WeatherSpec, SpriteCue, FlutterBand, Flutter, SpriteCell, SwayKind, SwaySpecial, SwayMask, SheetSpec, TravellerSheet, FrameLoop, TravellerSprite, Waypoint, TravellerStage, Traveller, BeamSpec, BusWheel, BusEventSpec, LetteringKind, LetteringSpec, CameraGuard, SeasonPack, PackMotion, SceneSway, AspectMotion, SceneMotion, AspectPack, ScenePack |
| `src/lib/scene/warmStill.ts` | 177 | warmSceneStill, preloadSpeculatively, loadsSpeculatively, firstPicture, peekThumbnailOf, warmNeighbourPicture, warmGardenMarksFor |
| `src/lib/scene3d/solar.ts` | 283 | Season, Place, Horizontal, MoonState, latitudeForZone, standardOffsetHours, placeFromClock, sunPosition, moonPosition, seasonFor, localHours, viewDirection, displayAltitude |
| `src/lib/search/blocks.ts` | 158 | passwordDraftFrom, omitPendingPasswordPrefix, blockMark, blockParts, blockText, blocksText, blocksKey, dropBlock, tagBlock, chunksOf, lastChunk, SettledChunk, TypedSplit, composeText, adoptText, hasSeparator, splitTyped, settleParsed |
| `src/lib/search/commands.ts` | 583 | GO_TO_LIMIT, GO_TO_MIN_NEEDLE, COMMAND_MARK, ActionId, EntryKind, Entry, SpaceRef, MemoryRef, PaletteSection, PaletteMode, ACTIONS, searchTerm, commandTerm, paletteMode, goToEntries, enterTarget, paletteSections, flattenSections, stepCursor |
| `src/lib/settings/CloudModelPicker.svelte` | 151 |  |
| `src/lib/settings/SavedMark.svelte` | 19 |  |
| `src/lib/settings/analysisAvailability.svelte.ts` | 31 | analysisAvailability |
| `src/lib/settings/analysisStats.svelte.ts` | 47 | analysisStats |
| `src/lib/settings/catalog.ts` | 623 | SettingKind, SettingGroup, SettingOption, SettingDescriptor, SETTING_IDS, settingAvailable, producerSettingId, CATALOG, MATCH_TIER, Labelled, searchNeedle, matchTier, rankLabelled, rankSettings, settingHref, settingAnchor, movedSettingHref |
| `src/lib/settings/cloudKinds.ts` | 62 | CloudKindRow, CLOUD_KIND_ROWS |
| `src/lib/settings/cloudModelList.svelte.ts` | 38 | cloudModelList |
| `src/lib/settings/cloudModels.ts` | 107 | ListedModel, ModelInput, inputName, price, isFree, priceLabel, modelsFor, toCloudModel, ModelCheck, checkModelId |
| `src/lib/settings/cloudOffer.ts` | 51 | LibraryKind, estimateCost, costLabel |
| `src/lib/settings/crashReporting.svelte.ts` | 55 | crashReporting |
| `src/lib/settings/enrichmentSettings.svelte.ts` | 109 | enrichmentSettings |
| `src/lib/settings/jump.ts` | 156 | jumpToSetting |
| `src/lib/settings/linkCapture.svelte.ts` | 61 | linkCaptureSettings |
| `src/lib/settings/modelStatus.ts` | 39 | ModelStatusInput, progressPercent, modelStatusText |
| `src/lib/settings/needs.ts` | 70 | NeedId, StatusNeed, NeedsInput, buildNeeds |
| `src/lib/settings/options.ts` | 51 | ProducerInfo, PRODUCERS, CONCURRENCY_OPTIONS, SCENE_MOTION_OPTIONS, NOTE_SCENE_PACE_OPTIONS, PHOTO_LOCATION_OPTIONS |
| `src/lib/settings/places.ts` | 80 | PlaceId, Place, SETTINGS_INDEX, PLACES, placeById, placeHref |
| `src/lib/settings/privacySettings.svelte.ts` | 62 | privacySettings |
| `src/lib/settings/registry.ts` | 356 | ToggleAccessors, ChoiceAccessors, ToggleSetting, ChoiceSetting, PlainSetting, SettingEntry, SETTINGS, loadSettings, settingById, toggleById, choiceById, matchSettings |
| `src/lib/settings/saveFeedback.svelte.ts` | 42 | saveFeedback |
| `src/lib/settings/spelling.svelte.ts` | 74 | spelling |
| `src/lib/settings/spellingLanguage.ts` | 13 | spellingLanguageLabel |
| `src/lib/settings/statusLines.ts` | 141 | StatusLine, StatusLineInput, formatBackupDate, statusLines |
| `src/lib/settings/updateStatusText.ts` | 29 | UpdateTextInput, updateStatusText |
| `src/lib/sourceCode.ts` | 15 | SOURCE_CODE_URL, SOURCE_LICENSE_NOTE, openSourceCode |
| `src/lib/spaces/actions.ts` | 38 | removeFromSpace |
| `src/lib/spaces/backdrops.ts` | 15 | SPACE_BACKDROPS, SpaceBackdrop, spaceBackdrop |
| `src/lib/spaces/deleteSummary.ts` | 11 | protectedDeleteSummary |
| `src/lib/spaces/editorDraft.ts` | 16 | SpaceEditorDraft, keepSpaceEditorDraft, takeSpaceEditorDraft |
| `src/lib/spaces/notice.svelte.ts` | 33 | spaceNotice |
| `src/lib/spaces/query.ts` | 49 | savedSpaceQuery, remapPinnedDates, pinnedDateLabel |
| `src/lib/spaces/saveSearch.ts` | 13 | saveSearchAndLand |
| `src/lib/spaces/scene.ts` | 18 | SPACE_SCENE_PLACE, SPACE_SCENE_GAIN, CARD_FIELD_REST_FPS, ScrollingMode, scrollingMode |
| `src/lib/sync/conflictView.ts` | 290 | THIS_DEVICE_LABEL, ANOTHER_DEVICE_LABEL, LOCKED_SPACE_LABEL, STALE_NOTICE, RELOCKED_NOTICE, RESOLVED_ELSEWHERE_NOTICE, OpenEntry, ChoiceOption, LockedGroup, ConflictLists, isOpenEntry, splitConflicts, lockedGroupLabel, lockedCountLabel, deviceReference, isMemoryConflict, resourceLabel, conflictHeadline, choiceOptions, branchDeviceLine, deletionNote, formatChangeTime, exactChangeTime, localChangeTime, summaryFacts, missingFilesNote, summaryTitle, resolvedNotice, protectedSpaceName, conflictCountLabel |
| `src/lib/sync/scanCode.ts` | 25 | scanQrCode, cancelScan |
| `src/lib/sync/secretsCopy.ts` | 28 | SyncSecretsNotice, syncSecretsNotice, canStartSync |
| `src/lib/sync/view.ts` | 325 | PROTECTED_SPACES_NOTE, RUN_YOUR_OWN_RELAY_URL, CONFLICTS_ROUTE, BOTH_APPS_OPEN_NOTE, OFFLINE_PAIRED_NOTE, OFFLINE_PAIRED_RELAY_NOTE, OFFLINE_FIRST_PAIRING_NOTE, OFFLINE_FIRST_PAIRING_RELAY_NOTE, SyncTone, SyncView, SyncProgressView, syncProgressView, syncView, rosterSignature, isSyncRunning, formatRelativeTime, DeviceConnection, deviceConnection, pathLabel, describeDeviceConnection, devicePlatformLabel, DeviceKind, deviceKind, currentDeviceFirst, snapshotTitle, safetyCopyQuestion, ACCOUNT_MISMATCH_WINDOW_MS, ACCOUNT_MISMATCH_NOTE, showsAccountMismatch, JOIN_SEARCH_MS, JoinSearch, joinSearch, relayFromDraft, relayUrlOf |
| `src/lib/trash/actions.ts` | 78 | refreshMemoryViews, moveMemoriesToTrash, restoreFromTrash, deleteForGood, emptyTrashForGood |
| `src/lib/trash/copy.ts` | 113 | TRASH_RETENTION_DAYS, daysLeft, daysLeftText, daysLeftLabel, trashCopy |
| `src/lib/trash/protectedActions.ts` | 88 | refreshProtectedViews, trashProtectedMemories, moveProtectedMemoriesOut, moveProtectedMemoriesBetween |
| `src/lib/trash/typeIcon.ts` | 13 | trashTypeIcon |
| `src/lib/types/attachments.ts` | 54 | Attachment, AttachmentThumb, CreateAttachmentInput, IngestResult, IngestInput |
| `src/lib/types/counters.ts` | 44 | CounterKind, CounterMeta, CounterEntry, CreateCounterInput |
| `src/lib/types/editor.ts` | 8 | SlashCommandItem |
| `src/lib/types/errors.ts` | 14 | FileUploadErrorCode, FileUploadError |
| `src/lib/types/index.ts` | 80 |  |
| `src/lib/types/linkBrowser.ts` | 68 | BrowserSessionKey, BrowserNetworkScope, BrowserSiteInventory, SavedLocalHttpSupport, BrowserCapabilities, BrowserPageState, BrowserSessionPhase, BrowserSessionStatus, BrowserError, CookiePresence, BrowserSiteScope, BrowserSiteSummary, BrowserSiteData |
| `src/lib/types/links.ts` | 76 | LinkJobState, LinkDisabledReason, ScreenshotRole, LinkImage, ScreenshotReference, LinkDetails, LinkJob, LinkMemory, CreateLinkInput, UpdateLinkInput |
| `src/lib/types/memories.ts` | 97 | MemoryColor, MemoryType, MemoryAttachment, MemoryCounter, MemoryDateSource, Memory, VoiceCardMeta, CreateMemoryInput, UpdateMemoryInput, MemoryDetailProps, CounterDockActions, CounterDetailProps |
| `src/lib/types/protected.ts` | 247 | ProtectedSessionSummary, ProtectedAttachment, ProtectedCounter, ProtectedVoice, ProtectedMemoryCard, ProtectedSpaceView, ProtectedTagDescriptor, ProtectedTrashedMemory, ProtectedSearchHit, ProtectedTaskItem, ProtectedCounterEntry, ProtectedMemoryRecord, ProtectedFileRecord, ProtectedAggregate, ProtectedMemoryDetail, ProtectedUpload, ProtectedNewCounter, ProtectedNewMemory, ProtectedWriteResult, ProtectedMovedMemory |
| `src/lib/types/schedules.ts` | 109 | ScheduleKind, ScheduleMode, ScheduleFreq, ScheduleTimeMode, DaySection, ContentMode, OccurrenceStatus, ScheduleTargetScope, RepeatUnit, MonthlyMode, EndMode, ScheduleDayInput, UpsertMemoryScheduleInput, MemorySchedule, ScheduleOccurrence, ResetSummary |
| `src/lib/types/search.ts` | 35 | BlockKind, Block, DateGranularity, DateReading, BlockReading, ParsedBlock, ParsedSearchText, BlockMatch |
| `src/lib/types/spaces.ts` | 57 | SpaceMemory, Space, SpaceSummary, SpaceDetail, CreateSpaceInput, LockedSpaceCandidate |
| `src/lib/types/uiPreferences.ts` | 34 | UiPosterFailure, UiPreferences, UiPreferenceKey, LEGACY_UI_PREFERENCE_KEYS |
| `src/lib/types/voice.ts` | 19 | VoiceCodec, VoiceSource, TranscriptStatus, VoiceMeta |
| `src/lib/utils/afterPaint.ts` | 13 | afterPaint |
| `src/lib/utils/androidDocuments.ts` | 149 | PickedDocument, androidPickerActive, handledProtectedFilePick, pickedDocument, importFileSize, ProtectedDocumentPick, installDocumentPicker |
| `src/lib/utils/attachmentUrl.ts` | 36 | attachmentUrl, attachmentThumbnailUrl, noteImageSrc, loadVoicePlayback |
| `src/lib/utils/backNavigation.ts` | 63 | BackNavigationHost, TrackedNavigation, createBackNavigator |
| `src/lib/utils/backOrder.ts` | 31 | BackStep, BackOrderOptions, createBackOrder, editableHoldingKeyboard |
| `src/lib/utils/backupProgress.ts` | 61 | BackupStage, BackupProgress, PROTECTED_SPACES_NEED_PASSWORD, stageLabel, stagesFor, percentOf, describeProgress, exportFailureNeedsPassword |
| `src/lib/utils/blurRelock.ts` | 47 | createBlurRelock |
| `src/lib/utils/cameraPermission.ts` | 27 | requestCameraAccess |
| `src/lib/utils/canvasJpeg.ts` | 11 | canvasToJpegBase64 |
| `src/lib/utils/cardThumbnails.ts` | 56 | cardThumbnails |
| `src/lib/utils/claimDestination.ts` | 12 | claimDestination |
| `src/lib/utils/clipboard.ts` | 75 | rgbaToFile, ClipboardContent, fileUrlToPath, pathBasename, readClipboardContent |
| `src/lib/utils/composerFocus.ts` | 18 | COMPOSER_HANDOFF_MS, holdComposerFocus, releaseComposerFocus, takeComposerFocus |
| `src/lib/utils/composerRoom.ts` | 64 | COMPOSER_MIN_LINES, COMPOSER_MAX_LINES, COMPOSER_COMPACT_LINES, restingComposerLines, rememberComposerLines, CardBox, ComposerRoomInput, composerHasContent, composerLinesFor, firstRowOf, firstRowReserve |
| `src/lib/utils/confirmedPastDays.ts` | 19 | isPastDayConfirmed, confirmPastDay |
| `src/lib/utils/counterColors.ts` | 38 | ColorPreset, COUNTER_COLOR_PRESETS, DEFAULT_TEXT_COLOR, DEFAULT_GLOW_COLOR, AUTO_TEXT_COLOR, resolveTextColor, resolveGlowColor |
| `src/lib/utils/counterDays.ts` | 159 | TAPS_PER_LOTUS, LOTUSES_PER_EMBER, EMBERS_PER_CRIMSON, TAPS_PER_EMBER, TAPS_PER_CRIMSON, HIGH_ACTIVITY_TAPS, LOTUS_ROW_SLOTS, DENSE_ROW_SLOTS, LOTUS_ROWS, LotusTier, TallyIcon, TapBreakdown, TallyLayout, TIER_ICON, tapBreakdown, tallyLabel, tallyLayout, parseIso, toIso, addDaysIso, lastDaysEnding, MonthCell, monthCells, shiftMonth, addMonthsIso, monthIndex, formatDay |
| `src/lib/utils/counterLabel.ts` | 6 | DaysDirection, daysLabel |
| `src/lib/utils/counterNoteDrafts.ts` | 24 | getNoteDraft, keepNoteDraft, dropNoteDraft |
| `src/lib/utils/counterOrigin.ts` | 30 | countdownOriginLine |
| `src/lib/utils/counterSnapshots.ts` | 26 | keepCounterSnapshot, takeCounterSnapshot |
| `src/lib/utils/dashboardMemories.ts` | 11 | dashboardMemories |
| `src/lib/utils/dashboardRestore.ts` | 114 | DashboardRestoreSnapshot, DashboardExit, DASHBOARD_RESTORE_TTL_MS, clearDashboardRestoreSnapshot, writeDashboardRestoreSnapshot, readDashboardRestoreSnapshot, snapshotForHistoryReturn, pointDashboardRestoreAt, pointDashboardRestoreAtScroll |
| `src/lib/utils/developerRoutes.ts` | 15 | isDeveloperRoute, denyDeveloperRoute |
| `src/lib/utils/dragGesture.ts` | 35 | rubberBand, shouldDismiss, createDragVelocity |
| `src/lib/utils/droppedTap.ts` | 170 | replayDroppedTaps |
| `src/lib/utils/edgeSwipe.ts` | 216 | createEdgeSwipe |
| `src/lib/utils/emptyState.ts` | 11 | SEMANTIC_PENDING, NO_RESULTS, isPhonePlatform |
| `src/lib/utils/errorDetails.ts` | 4 | errorDetails |
| `src/lib/utils/errors.ts` | 174 | MAX_FILE_SIZE, MAX_FILE_SIZE_MB, ALLOWED_IMAGE_TYPES, ALLOWED_VIDEO_TYPES, ALLOWED_AUDIO_TYPES, ALLOWED_DOCUMENT_TYPES, ALL_ALLOWED_TYPES, createError, validateFile, validateFiles, parseInvokeError, formatErrorMessage, formatFileSize, getFileTypeDescription, isDisplayableImage, isDisplayableVideo |
| `src/lib/utils/externalLinks.ts` | 62 | openExternalUrl, installExternalLinks |
| `src/lib/utils/extractDominantColors.ts` | 77 | extractDominantColors |
| `src/lib/utils/fileDrop.ts` | 118 | DropPoint, FileDropHandler, refusePendingFileDrop, registerFileDropHandler, observeFileDrag |
| `src/lib/utils/fitInto.ts` | 41 | Box, SCREEN_MARGIN, fitInto |
| `src/lib/utils/focus.ts` | 45 | isTextEntry, focusedTextEntry, tabbableWithin, cycleTab |
| `src/lib/utils/focusEvents.ts` | 12 | afterFocusChange, outsideReaction |
| `src/lib/utils/formFactor.ts` | 14 | COMPACT_BELOW_PX, COMPACT_HYSTERESIS_PX, nextCompact, SHORT_BELOW_PX, isShortViewport |
| `src/lib/utils/formatDate.ts` | 53 | FormatDateOptions, formatDate |
| `src/lib/utils/formatDateTime.ts` | 15 | formatDateTime |
| `src/lib/utils/hexColor.ts` | 17 | normalizeHex, isCompleteTypedHex |
| `src/lib/utils/imageDerivative.ts` | 86 | DerivativeFit, DERIVATIVE_STEP, SMALLEST_DERIVED_EDGE, derivativesEnabled, roundUpToStep, derivativeUrl, hasDerivatives, devicePixels, noteImageAttachmentId, noteImageDisplaySrc |
| `src/lib/utils/imageWarmup.ts` | 125 | WARM_MAX_PIXELS, ENTRY_QUIET_MS, DECODE_GIVE_UP_MS, warmable, attachDelay, createPointerTracker, keepFullSizeDecoded |
| `src/lib/utils/importBytes.ts` | 50 | readImportBytes |
| `src/lib/utils/index.ts` | 19 |  |
| `src/lib/utils/keyboardInset.ts` | 48 | KeyboardMeasureInput, KeyboardMeasure, NativeInsets, measureKeyboard, parseNativeInsets |
| `src/lib/utils/layerStack.ts` | 136 | LAYER_ORDER, LayerKind, createLayerStack, LayerStack, layerStack, EscapeKeyEvent, EscapeKeyOptions, createEscapeKeyHandler |
| `src/lib/utils/layoutTop.ts` | 13 | translateYOf, layoutTop, layoutTopOf |
| `src/lib/utils/libraryLinkPaste.ts` | 45 | LibraryLinkPasteOptions, installLibraryLinkPaste |
| `src/lib/utils/lockedSpaceAuth.svelte.ts` | 90 | createLockedSpaceAuth |
| `src/lib/utils/memoryLayout.ts` | 45 | MemoryLayout, CardVariant, DEFAULT_MEMORY_LAYOUT, MEMORY_LAYOUTS, STANDARD_MIN_COLUMN_WIDTH, COMPOSER_FULL_ROW_MAX_COLUMNS, parseMemoryLayout, cardVariantFor, readColumnTracks, composerSpansFullRow |
| `src/lib/utils/memoryListContext.ts` | 50 | rememberMemoryList, recallMemoryList, forgetMemoryList, listUrlFor |
| `src/lib/utils/memoryNeighbours.ts` | 61 | ListSource, MemoryList, Direction, Neighbours, neighbourOf, LIST_SOURCES_OF_PLAIN_MEMORIES, dashboardList, resolveMemoryList, neighboursIn |
| `src/lib/utils/memoryPersistence.svelte.ts` | 218 | MemoryPersistenceController |
| `src/lib/utils/memoryPin.ts` | 13 | setMemoryPinAndRefresh |
| `src/lib/utils/memoryRows.svelte.ts` | 54 | publishMemoryRow, refreshMemoryRow, withPublishedRows, dropRowsOlderThan |
| `src/lib/utils/memoryTypeLabel.ts` | 24 | memoryTypeLabel, memoryDisplayTitle |
| `src/lib/utils/memoryWrites.ts` | 15 | trackMemoryWrite, settleMemoryWrites |
| `src/lib/utils/navigationHistory.ts` | 36 | recordNavigation, forgetBackStack, goBack, replaceCurrentEntry, backClickHandler |
| `src/lib/utils/noise.ts` | 83 | noise2D, fbm |
| `src/lib/utils/noticePlacement.ts` | 118 | noticeKeepout, noticeLift, avoidNoticeOverlap |
| `src/lib/utils/pagerGesture.ts` | 50 | SWIPE_SLOP_PX, SCREEN_EDGE_GUARD_PX, PAGE_COMMIT_FRACTION, SwipeAxis, classifyAxis, startsNearScreenEdge, directionOfSwipe, pageOffset, commitsPage |
| `src/lib/utils/pagerSwipe.ts` | 354 | PagerHost, ROUTE_SETTLED, ownsHorizontalGesture, createPagerSwipe |
| `src/lib/utils/parentRoute.ts` | 17 | parentRoute |
| `src/lib/utils/passwordInput.ts` | 96 | PasswordInputEdit, passwordMask, interceptPasswordInsertion, readPasswordInput, syncPasswordInput |
| `src/lib/utils/pdfFirstPage.ts` | 137 | renderPdfFirstPage |
| `src/lib/utils/pdfPrefetch.ts` | 118 | prefetchPdf, consumePrefetch |
| `src/lib/utils/pdfPrefetchBudget.ts` | 31 | PREFETCH_MAX_BYTES, PREFETCH_MAX_ENTRIES, PREFETCH_TTL_MS, HOVER_DWELL_MS, withinPrefetchBudget, oldestOverflow, createDwell |
| `src/lib/utils/pdfRangeTransport.ts` | 200 | PDF_RANGE_CHUNK_SIZE, rangeHeaderValue, totalLengthFromContentRange, openPdfRangeTransport, readPdfSourceBytes |
| `src/lib/utils/playbackBudget.svelte.ts` | 248 | createPlaybackSlot |
| `src/lib/utils/playbackQueue.ts` | 263 | DESKTOP_PLAYBACK_LIMIT, PLAYBACK_FAILURE_CEILING, PLAYBACK_LOOP_CEILING, PLAYBACK_MIN_HOLD_SECONDS, playbackLimit, PlaybackMedia, playbackCost, playbackStruggling, createPlaybackPressure, isWindowActive, PlaybackListener, createPlaybackQueue |
| `src/lib/utils/posterFailures.ts` | 54 | PosterFailures, createPosterFailures |
| `src/lib/utils/posterQueue.ts` | 73 | PosterRequest, createPosterQueue |
| `src/lib/utils/progressiveMount.ts` | 46 | FIRST_MOUNT_MIN, ROW_ESTIMATE_PX, RESTORE_MARGIN, FIRST_CHUNK, CHUNK_BUDGET_MS, CHUNK_MIN, CHUNK_MAX, CHUNK_SHARE, firstMountCount, nextChunkSize, followTotal |
| `src/lib/utils/protectedBody.ts` | 39 | isPlainBody, bodyFromPlainText |
| `src/lib/utils/protectedFlush.ts` | 40 | registerProtectedFlush, flushProtectedEdits |
| `src/lib/utils/protectedMedia.ts` | 45 | onProtectedWipe, protectedWipeCount, PROTECTED_MEDIA_ATTRIBUTE, PROTECTED_GRID_ATTRIBUTE, trackProtectedObjectUrl, releaseProtectedObjectUrl, wipeProtectedMedia |
| `src/lib/utils/protectedMemory.ts` | 67 | memoryOfProtectedCard |
| `src/lib/utils/protectedPosters.ts` | 67 | PosterJob, posterKindOf, protectedPosters |
| `src/lib/utils/protectedText.ts` | 50 | plainTextOfBody, protectedMemoryTitle |
| `src/lib/utils/protectedVideoSource.ts` | 17 | ProtectedVideoTarget, loadProtectedVideoSource |
| `src/lib/utils/reminderNavigation.ts` | 31 | installReminderNavigation |
| `src/lib/utils/retiredSpaces.ts` | 60 | forgetRetiredSpaces, RetiredMatch, retiredMatchNotice, showRetiredMatch |
| `src/lib/utils/sealedAttachment.ts` | 19 | isSealed, heldAttachmentUrl |
| `src/lib/utils/searchQuery.ts` | 42 | SEARCH_PARAM, REMEMBERED_SEARCHES, searchToken, urlBlockTexts |
| `src/lib/utils/searchUrl.ts` | 18 | SPACE_PARAM, buildSearchUrl |
| `src/lib/utils/sensitiveClipboard.ts` | 115 | installSensitiveClipboard |
| `src/lib/utils/spaces.ts` | 48 | SpaceLike, getSpaceLabel, getSpaceInitial, spaceGlyph, getSpaceImageUrl |
| `src/lib/utils/tagName.ts` | 17 | normalizeTagName, tagKey, uniqueTagsByKey |
| `src/lib/utils/temporalDraft.svelte.ts` | 204 | TemporalDraftController |
| `src/lib/utils/thumbnailLoader.ts` | 118 | ThumbnailKind, ThumbnailJob, createThumbnailLoader |
| `src/lib/utils/thumbnailSize.ts` | 22 | pdfThumbnailScale, pdfThumbnailWidth |
| `src/lib/utils/titlebar.ts` | 4 | overlayTitlebar |
| `src/lib/utils/uiPreferencePersistence.ts` | 145 | UiPreferencePersistenceDependencies, createUiPreferencePersistence |
| `src/lib/utils/unlockedPrivacy.ts` | 11 | applyUnlockedPrivacy |
| `src/lib/utils/vaultField.ts` | 62 | carriesMedia, textOnlyBody, vaultFieldMemories |
| `src/lib/utils/videoDecodeError.ts` | 7 | VideoDecodeError |
| `src/lib/utils/videoFailure.ts` | 43 | classifyVideoError |
| `src/lib/utils/videoPoster.ts` | 137 | captureVideoPoster, captureVideoFrames |
| `src/lib/utils/videoSource.ts` | 244 | loadVideoSource, bindVideoSource, watchVideoProgress, bindDetailVideoSource |
| `src/lib/utils/videoStartWatch.ts` | 39 | VIDEO_START_TIMEOUT_MS, watchVideoStart |
| `src/lib/utils/viewport.ts` | 4 | viewportForPlatform |
| `src/lib/utils/virtualEntry.ts` | 33 | virtualEntryOf, virtualEntryOfIndexRow |
| `src/lib/utils/voice.ts` | 61 | DISCARD_CONFIRM_THRESHOLD_MS, formatDuration, needsDiscardConfirmation, parseWaveform, fallbackWaveform, resampleWaveform, pushLevel |
| `src/lib/utils/windowHold.ts` | 16 | createWindowHold |
| `src/lib/utils/zoomGestures.ts` | 472 | ZoomChange, ZoomGestureSink, ZoomGestureOptions, ZoomKey, DOUBLE_TAP_MS, DOUBLE_TAP_SLOP, zoomKey, panKey, wheelDelta, wheelRatio, attachZoomGestures |
| `src/lib/utils/zoomMotion.ts` | 257 | ZoomView, ZoomFrame, ZoomAnchor, AxisMotion, FIT, FIT_SNAP, MIN_SCALE_FLOOR, MAX_SCALE_CEILING, TOGGLE_CEILING, clamp, maxScaleFor, panLimit, softEdge, hardenEdge, softScale, hardenScale, anchorAt, anchoredView, viewAround, settledView, isOutside, coverScale, toggleScale, toggledView, steppedView, easeOut, blendViews, stepAxis |
| `src/routes/+layout.svelte` | 902 |  |
| `src/routes/+layout.ts` | 155 | ssr, load |
| `src/routes/+page.svelte` | 696 |  |
| `src/routes/+page.ts` | 34 | load |
| `src/routes/[id]/+page.svelte` | 11 |  |
| `src/routes/[id]/+page.ts` | 94 | load |
| `src/routes/[id]/MemoryDetailView.svelte` | 749 |  |
| `src/routes/dev-counter-cards/+page.svelte` | 338 |  |
| `src/routes/dev-counters/+page.svelte` | 137 |  |
| `src/routes/dev-counters/+page.ts` | 2 | ssr |
| `src/routes/dev-counters/FrameProbe.svelte` | 66 |  |
| `src/routes/dev-field/+layout.svelte` | 27 |  |
| `src/routes/dev-field/+page.svelte` | 179 |  |
| `src/routes/dev-field/library/+page.svelte` | 78 |  |
| `src/routes/dev-field/meter.ts` | 76 | Sample, recordFrameGap, recordScript, mark, percentile, summarise, scriptSummary, installMeter |
| `src/routes/dev-garden/+page.svelte` | 124 |  |
| `src/routes/dev-garden/+page.ts` | 2 | ssr |
| `src/routes/dev-note-scene/+page.svelte` | 117 |  |
| `src/routes/dev-note-scene/notes.ts` | 38 | NOTES |
| `src/routes/dev-scene/+page.svelte` | 128 |  |
| `src/routes/dev-scene/+page.ts` | 2 | ssr |
| `src/routes/new/counter/+page.svelte` | 7 |  |
| `src/routes/settings/+layout.svelte` | 99 |  |
| `src/routes/settings/+page.svelte` | 1 |  |
| `src/routes/settings/about/+page.svelte` | 162 |  |
| `src/routes/settings/analysis/+page.svelte` | 716 |  |
| `src/routes/settings/backup/+page.svelte` | 272 |  |
| `src/routes/settings/backup/SafetyCopies.svelte` | 112 |  |
| `src/routes/settings/devices/+page.svelte` | 63 |  |
| `src/routes/settings/devices/AddDevice.svelte` | 256 |  |
| `src/routes/settings/devices/DuplicateReview.svelte` | 220 |  |
| `src/routes/settings/devices/IdentitySetup.svelte` | 439 |  |
| `src/routes/settings/devices/NetworkSection.svelte` | 37 |  |
| `src/routes/settings/devices/SeedPhraseInput.svelte` | 39 |  |
| `src/routes/settings/devices/SyncDevices.svelte` | 231 |  |
| `src/routes/settings/devices/SyncKeyringNotice.svelte` | 12 |  |
| `src/routes/settings/devices/SyncRelayField.svelte` | 83 |  |
| `src/routes/settings/devices/SyncSecretsRecovery.svelte` | 64 |  |
| `src/routes/settings/devices/SyncSection.svelte` | 249 |  |
| `src/routes/settings/devices/devicesPlace.svelte.ts` | 68 | devicesPlace |
| `src/routes/settings/display/+page.svelte` | 6 |  |
| `src/routes/settings/privacy/+page.svelte` | 141 |  |
| `src/routes/settings/scene/+page.svelte` | 2 |  |
| `src/routes/settings/trash/+page.svelte` | 143 |  |
| `src/routes/settings/trash/+page.ts` | 15 | load |
| `src/routes/settings/writing/+page.svelte` | 6 |  |
| `src/routes/spaces/[slug]/+page.svelte` | 14 |  |
| `src/routes/spaces/[slug]/+page.ts` | 24 | load |
| `src/routes/sync/conflicts/+page.svelte` | 194 |  |
| `src/routes/sync/conflicts/ConflictBranch.svelte` | 114 |  |
| `src/routes/sync/conflicts/ConflictCard.svelte` | 176 |  |
| `src/routes/sync/conflicts/LockedConflicts.svelte` | 95 |  |
| `src/routes/vault/[spaceId]/+layout.svelte` | 9 |  |
| `src/routes/vault/[spaceId]/+page.svelte` | 15 |  |
| `src/routes/vault/[spaceId]/+page.ts` | 21 | load |
| `src/routes/vault/[spaceId]/[memoryId]/+page.svelte` | 20 |  |
| `src/routes/vault/[spaceId]/[memoryId]/+page.ts` | 47 | load |
| `src/routes/vault/[spaceId]/[memoryId]/ProtectedConflict.svelte` | 125 |  |
| `src/routes/vault/[spaceId]/[memoryId]/ProtectedDetailPage.svelte` | 111 |  |
| `src/routes/vault/[spaceId]/new/counter/+page.svelte` | 45 |  |
| `src/routes/vault/[spaceId]/new/counter/+page.ts` | 13 | load |
| `src/routes/vault/[spaceId]/trash/+page.svelte` | 171 |  |
| `src/routes/vault/[spaceId]/trash/+page.ts` | 24 | load |
| `src-tauri/src/aggregate/apply.rs` | 946 | ApplyReport, apply_memory_aggregate, apply_outgoing_links, apply_space_descriptor, apply_tag_descriptor |
| `src-tauri/src/aggregate/codec.rs` | 83 | PACKAGE_FORMAT, MAX_ENCODED_BYTES, Package |
| `src-tauri/src/aggregate/columns.rs` | 568 | Carrier, ColumnClass, ColumnRule, TableRule, SCHEMA_RULES, UnclassifiedColumn, column_names, unclassified_columns |
| `src-tauri/src/aggregate/error.rs` | 71 | AggregateError |
| `src-tauri/src/aggregate/mod.rs` | 26 |  |
| `src-tauri/src/aggregate/model.rs` | 481 | MemoryRecord, TagRecord, RemovedTagRecord, FileThumbnailRecord, FileRecord, AttachmentRecord, PdfAnnotationRecord, VoiceRecord, ColorRecord, SignalRecord, TodoRecord, TaskItemRecord, CounterRecord, CounterEntryRecord, ScheduleDayRecord, ScheduleTargetRecord, OccurrenceRecord, ScheduleRecord, ResetEventTaskRecord, ResetEventRecord, LinkRecord, SpaceMembershipRecord, SpaceLayoutRecord, SpaceRemovalRecord, MemoryAggregateV1, SpaceDescriptorV1, TagDescriptorV1 |
| `src-tauri/src/aggregate/package.rs` | 423 | MAX_ITEMS_PER_LIST, EMBEDDING_SIGNAL_TYPE, is_content_hash |
| `src-tauri/src/aggregate/read.rs` | 840 | read_memory_aggregate, read_file_by_attachment_id, read_space_descriptor, read_tag_descriptor |
| `src-tauri/src/aggregate/tests/apply_cases.rs` | 403 |  |
| `src-tauri/src/aggregate/tests/classification.rs` | 135 |  |
| `src-tauri/src/aggregate/tests/codec_cases.rs` | 442 |  |
| `src-tauri/src/aggregate/tests/fixture.rs` | 394 | MEMORY_IDS, SPACE_ID, TAG_NAME, hash_of, Library |
| `src-tauri/src/aggregate/tests/mod.rs` | 6 |  |
| `src-tauri/src/aggregate/tests/roundtrip.rs` | 302 | compared_columns, dump_synced_columns |
| `src-tauri/src/android_jni.rs` | 121 | with_env, verify_shared_jni_context, load_app_class, package_name, open_file |
| `src-tauri/src/android_link_share.rs` | 132 | start, SharedLink, pending, acknowledge |
| `src-tauri/src/app_meta.rs` | 23 | read_meta, write_meta |
| `src-tauri/src/attachment_protocol.rs` | 606 | locked_response, RESTORING_MESSAGE, handle |
| `src-tauri/src/attachment_url.rs` | 106 | attachment_id_from_url, rewrite_attachment_refs |
| `src-tauri/src/audio/android.rs` | 236 | PERMISSION_DENIED_MESSAGE, list_input_devices, start |
| `src-tauri/src/audio/commands.rs` | 218 | SealedRecording, cancel_sealed_recording, list_audio_input_devices, start_voice_recording, pause_voice_recording, resume_voice_recording, stop_voice_recording, cancel_voice_recording |
| `src-tauri/src/audio/desktop.rs` | 162 | DesktopRecorder, start |
| `src-tauri/src/audio/encoder.rs` | 300 | OpusOggEncoder |
| `src-tauri/src/audio/mod.rs` | 36 | commands, session, waveform, playback, stub |
| `src-tauri/src/audio/playback.rs` | 168 | ogg_opus_to_wav |
| `src-tauri/src/audio/resample.rs` | 57 | TARGET_SAMPLE_RATE, to_mono_48k |
| `src-tauri/src/audio/session.rs` | 225 | LEVEL_EVENT, Reading, RecordingSink, RecordedOutput, SealedTarget, RecordedFile, Recorder, FinishedRecording, RecordingSession, RecordingManagedState |
| `src-tauri/src/audio/source.rs` | 235 | AudioFormat, PcmFrame, MicCaptureHandle, list_input_devices, FrameReceiver |
| `src-tauri/src/audio/stub.rs` | 60 | RecordingManagedState, list_audio_input_devices, cancel_sealed_recording, start_voice_recording, pause_voice_recording, resume_voice_recording, stop_voice_recording, cancel_voice_recording |
| `src-tauri/src/audio/waveform.rs` | 58 | WAVEFORM_BARS, summarize |
| `src-tauri/src/automatic_spaces/boundary_tests.rs` | 206 |  |
| `src-tauri/src/automatic_spaces/engine.rs` | 245 | QueryPreview, matches, load, members, preview, preview_restoring, enqueue_space, enqueue_all, recompute_space, recompute_memory |
| `src-tauri/src/automatic_spaces/memory_queue.rs` | 145 |  |
| `src-tauri/src/automatic_spaces/mod.rs` | 15 | engine, protected, query, runtime, tests |
| `src-tauri/src/automatic_spaces/protected.rs` | 314 | Mismatch, Review, ordinary_review, fingerprint, review, review_projection, QueryPreview, preview_query, open_space, open_prepared, library_revision |
| `src-tauri/src/automatic_spaces/protected_filters.rs` | 63 |  |
| `src-tauri/src/automatic_spaces/protected_tests.rs` | 1295 |  |
| `src-tauri/src/automatic_spaces/query.rs` | 97 | SpaceQuery, SavedQuery |
| `src-tauri/src/automatic_spaces/runtime.rs` | 222 | AutomaticSpaces, wake, query_embedding, flush, start |
| `src-tauri/src/automatic_spaces/tests.rs` | 689 | removed |
| `src-tauri/src/bench.rs` | 91 | IDENTIFIER, guard, bench_plan, bench_progress, bench_finish |
| `src-tauri/src/byte_range.rs` | 388 | OPEN_SPAN_BYTES, MAX_SPAN_BYTES, RangeOutcome, parse_range, cap_range, parse_bounded_range, read_file_span |
| `src-tauri/src/commands/activity.rs` | 260 | Action, ActivityEvent, ActivityHistory, RunningAnalysis, list_running_activity, load_activity_history, save_activity_history |
| `src-tauri/src/commands/attachments.rs` | 318 | OPEN_CACHE_DIR, original_name, attachments_open, attachments_reveal, attachments_copy_image |
| `src-tauri/src/commands/backup/archive.rs` | 295 | Entry, Manifest, safe_relpath, create, create_reporting, extract, extract_reporting |
| `src-tauri/src/commands/backup/crypto.rs` | 159 | WRONG_PASSWORD_MESSAGE, encrypt, decrypt, is_encrypted |
| `src-tauri/src/commands/backup/mod.rs` | 631 | crypto, restore, has_pending_restore, snapshot_pool, schema_version, attachment_paths, choose_save, private_workdir, fingerprint, build_archive, open_archive, PROTECTED_SPACES_NEED_PASSWORD, export_needs_password, cancel_export, export_archive, import_archive |
| `src-tauri/src/commands/backup/progress.rs` | 168 | CANCELLED, Stage, Progress, Report, Silent, ExportControl, EventReport, Counting |
| `src-tauri/src/commands/backup/restore.rs` | 386 | CARRY_FILES, apply_at, apply_pending, pending_exists, pending_exists_at, stage, stage_at |
| `src-tauri/src/commands/backup/roundtrip_tests.rs` | 712 |  |
| `src-tauri/src/commands/backup/tests.rs` | 460 |  |
| `src-tauri/src/commands/clipboard.rs` | 135 | copy_sensitive |
| `src-tauri/src/commands/conflicts.rs` | 114 | list_sync_conflicts, preview_sync_conflict, resolve_sync_conflict |
| `src-tauri/src/commands/dialog_owner.rs` | 23 | owned_by_main_window, owned_by_main_window |
| `src-tauri/src/commands/document_files/android.rs` | 244 | ExportLocation, export_picker_plugin, pick_export_folder, create_export_document, DocumentReader, open_reader, write_document, delete_created_document |
| `src-tauri/src/commands/document_files.rs` | 91 | EMPTY_DOCUMENT, DocumentChunk, read_document_chunk, read_all |
| `src-tauri/src/commands/enrichment.rs` | 350 | enrich_memory_manual, process_pending_enrichments, get_analysis_enabled, get_enrichment_status, cancel_enrichment, get_memory_signals, memory_signals, get_memory_auto_tags, memory_auto_tags, ImageAnalysisStep, ImageAnalysisDetails, CloudDescription, cloud_description, cloud_videos_awaiting_frames, save_cloud_video_frames, fail_cloud_video_frames, remove_cloud_description, image_analysis_details |
| `src-tauri/src/commands/ingest.rs` | 2303 | MAX_PATH_INGEST_BYTES, StoredAttachment, PreparedAttachment, is_thumbnail_supported, memory_type_for_mime, compute_hash, thumbnail_from_image, generate_thumbnail, prepare_attachment, AttachmentSource, CreatedFiles, ingest_file, ingest_path, ingest_document, SourceFile, read_source_file, mime_type_from_extension, find_attachment, StagedRestore, finish_attachment_restore, AttachmentWrite, store_attachment, store_import, link_memory_attachment, replace_attachment_bytes, replace_bytes, VoiceRecordingMeta, SavedVoiceRecording, finalize_voice_recording, get_attachment_info, attachment_info, replace_memory_media |
| `src-tauri/src/commands/launch.rs` | 26 | claim_opening |
| `src-tauri/src/commands/links.rs` | 97 | create_link_memory, get_link_memory, update_link_memory, request_link_capture, get_link_fetching_enabled, set_link_fetching_enabled, set_link_capture_context, protected_link_capabilities, capture_protected_link |
| `src-tauri/src/commands/media_details.rs` | 123 | AttachmentDetails, HeldOriginal, attachment_media_details, remove_attachment_metadata |
| `src-tauri/src/commands/memories/dates.rs` | 168 | set_memory_date |
| `src-tauri/src/commands/memories/drafts.rs` | 323 | create_note_from_draft |
| `src-tauri/src/commands/memories.rs` | 91 | dates, drafts, set_memory_pinned |
| `src-tauri/src/commands/mod.rs` | 33 | activity, attachments, backup, clipboard, conflicts, dialog_owner, enrichment, ingest, launch, links, media_details, memories, models, native_picker, pairing, network, pdf_annotations, privacy, save_copy, search, settings, share, spaces, sync, thumbnails, trash, ui_preferences, updates, document_files, spelling |
| `src-tauri/src/commands/models/download.rs` | 680 | Integrity, DownloadProgress, sibling, partial_progress, download_with_retry |
| `src-tauri/src/commands/models/manifest.rs` | 216 | ModelFile, ModelGroup, EMBEDDING_GROUP, OCR_GROUP, CAPTION_GROUP, GROUPS, GROUPS, GROUPS, GROUPS |
| `src-tauri/src/commands/models.rs` | 340 | ModelDownloads, ModelDownloadStatus, get_model_download_state, ModelFileStatus, ModelGroupStatus, embedding_model_dir, ocr_model_dir, caption_model_dir, cancel_model_download, ensure_models, get_model_status, force_redownload_models |
| `src-tauri/src/commands/native_picker.rs` | 301 | native_picker_active |
| `src-tauri/src/commands/network.rs` | 64 | HeldTransfers, get_network_state, set_only_on_wifi, use_mobile_data_once, acquire_transfer, release_transfer |
| `src-tauri/src/commands/pairing.rs` | 416 | NEEDS_PHRASE, PairingInvite, welcome_for, has_account_key, unlock_account_key, create_pairing_invite, cancel_pairing_invite, answer_pairing_request, join_with_pairing_code, adopt_welcome |
| `src-tauri/src/commands/pdf_annotations/original.rs` | 268 | MAX_PDF_CHUNK_BYTES, PdfOriginalChunk, read_original_chunk, PdfOriginalCheck, verify_original |
| `src-tauri/src/commands/pdf_annotations.rs` | 456 | PdfAnnotationTarget, PdfAnnotationState, read_pdf_original_chunk, verify_pdf_original, load_pdf_annotation_layer, load_layer, save_pdf_annotation_layer, session_save_pdf_annotation_layer, save_plain_layer, sweep_orphans |
| `src-tauri/src/commands/privacy.rs` | 73 | get_privacy_settings, save_privacy_settings, photo_carries_location, photo_capture_date, paths_carrying_location, treat_photo_for_import |
| `src-tauri/src/commands/save_copy.rs` | 716 | SavedCopy, ExportGuard, KEEPS_EXISTING, WriteStop, write_while_open, write_new_file, save_file_copy, decode_copy_bytes, MAX_STORED_COPY_BYTES, PickedTarget, attachments_save_copy, save_through_dialog, pick_protected_target, write_picked |
| `src-tauri/src/commands/search.rs` | 446 | SEMANTIC_SETTLED_EVENT, exclude_content_locked, query_embedding, automatic_query_fingerprint, parse_search_text, prepare_search_text, search_memories, search_by_color_hex, semantic_search, find_similar, similar_to, ocr_source_relpath, extract_text_ocr |
| `src-tauri/src/commands/settings.rs` | 295 | get_enrichment_settings, save_enrichment_settings, cloud_library_offer, analyse_existing_library, stop_library_analysis, ListedModel, list_cloud_models, clear_openrouter_api_key |
| `src-tauri/src/commands/share.rs` | 120 | attachments_share |
| `src-tauri/src/commands/spaces/attempts.rs` | 176 | MAX_FAILURES, COOLDOWN_MS, AttemptState, init_attempt_state, AttemptTicket, begin_attempt |
| `src-tauri/src/commands/spaces/automatic.rs` | 317 | AutomaticSpaceSummary, save_search_as_space, save, preview_space_query, update_space_query, update, update_restoring, add_space_memories_by_hand, remove_space_memories_by_hand, HandEdit, hand_edit, hand_edit_in, RemovedSpaceMemory, list_removed_space_memories, restore_removed_space_memory, refresh_automatic_spaces |
| `src-tauri/src/commands/spaces/dashboard.rs` | 112 | set_space_dashboard_visibility, set_visibility, list_dashboard_hidden_memory_ids, hidden_memory_ids |
| `src-tauri/src/commands/spaces/mod.rs` | 47 | automatic, dashboard, ordinary, protect, protected_automatic, session_commands, vault_commands, collect_attachment_ids_from_json_value |
| `src-tauri/src/commands/spaces/ordinary.rs` | 167 | validate_backdrop, create_space, create, set_space_backdrop, space_id_for_slug, id_for_slug, opaque_slug |
| `src-tauri/src/commands/spaces/protect/command.rs` | 63 | dirs_for, local_device_id, recover_interrupted_protections |
| `src-tauri/src/commands/spaces/protect/commit.rs` | 301 | commit_protection, remove_loose_memories |
| `src-tauri/src/commands/spaces/protect/error.rs` | 112 | ProtectError, ProtectResult, ProtectFailure |
| `src-tauri/src/commands/spaces/protect/finish.rs` | 218 | recover, recover_observed, finish_pending |
| `src-tauri/src/commands/spaces/protect/mod.rs` | 177 | command, commit, sealing, source, tests, finish_after_commit, Stage, Fault, Dirs, SpaceReport, ProtectRequest, protect_space, protect_space_observed, protect_space_borrowing, require_existing_space |
| `src-tauri/src/commands/spaces/protect/privacy.rs` | 73 | ProtectionConflict, external_history_ids, require_resolved |
| `src-tauri/src/commands/spaces/protect/sealing.rs` | 551 | SealSettings, Revision, StagedObject, SealedSpace, seal_space, read_revisions, is_still_unchanged |
| `src-tauri/src/commands/spaces/protect/source.rs` | 108 | owned_memory_ids, load_memory, attachment_source, read_if_present |
| `src-tauri/src/commands/spaces/protect/tests/crash_cases.rs` | 200 |  |
| `src-tauri/src/commands/spaces/protect/tests/fixture.rs` | 759 | SENTINEL, VAULT_PASSWORD, PLAIN_SPACE_ID, HEX_SPACE_ID, UNPROTECTED_TITLE, s, cheap_kdf, World, sentinel_hits_under, SeededFile, Seeded, Opened, open_vault, only_vault_space |
| `src-tauri/src/commands/spaces/protect/tests/mod.rs` | 5 | fixture |
| `src-tauri/src/commands/spaces/protect/tests/recovery_cases.rs` | 21 |  |
| `src-tauri/src/commands/spaces/protect/tests/seal_cases.rs` | 544 |  |
| `src-tauri/src/commands/spaces/protected_automatic.rs` | 170 | session_open_automatic_space, session_automatic_space_review, session_keep_automatic_member, session_preview_space_query, session_save_space_query |
| `src-tauri/src/commands/spaces/session_commands.rs` | 374 | verify_locked_password, unlock_space, session_media_url, session_save_copy, session_media_details, session_save_export, session_relock_space, session_relock_all, session_unlocked_spaces, session_space_view, IgnoredFilterView, SessionSearchView, session_search, session_memory_detail, session_trash_list |
| `src-tauri/src/commands/spaces/types.rs` | 12 | LockedSpaceCandidate |
| `src-tauri/src/commands/spaces/upload_chunk.rs` | 69 |  |
| `src-tauri/src/commands/spaces/vault_commands.rs` | 1741 | forget_vectors, repair_plain_files, WriteResult, MovedMemory, NewMemoryInput, NewCounter, UploadedFile, UploadReceipt, require_open_session, session_patch_space_profile, seal_voice_note, GarbageReport, session_collect_garbage, age_trash_for_dev, collect_garbage_after_unlock, session_upload_begin, session_upload_document, session_upload_chunk, session_upload_finish, session_upload_path, session_upload_cancel, session_create_memory, session_save_memory, session_patch_memory, session_trash_memories, session_restore_memories, session_delete_trashed, PosterReceipt, session_set_poster, session_move_in, session_move_out, session_move_to_space, session_move_to_locked_space, RemovedProtectionView, RetiredMatch, salvage_on_this_device, PendingRemoval, pending_removals, RestoringAttachment, restoring_attachments, ResumedRemoval, resume_removal, session_remove_protection, DeletePreview, session_delete_preview, SurvivorItem, deleted_space_survivors, recover_deleted_space, session_delete_protected_space, lock_space, resolve_locked_spaces_by_password, add_memories_to_locked_space, blank_for_tests |
| `src-tauri/src/commands/spelling.rs` | 876 | SpellingPreferences, SpellingSettings, get_spelling_settings, set_spelling_settings, WordCheck, spelling_check_word, Ranges, spelling_misspellings, spelling_learn_word, spelling_ignore_word |
| `src-tauri/src/commands/sync.rs` | 417 | SECRET_STORE_TIMEOUT, within_secret_store_timeout, sync_secrets_status, recover_sync_secrets, generate_seed_phrase, initialize_device, phrase_join_pending, get_inviting_device, finish_phrase_join, has_device_identity, get_device_info, get_linked_devices, remove_device, get_removed_devices, allow_removed_device, start_sync, resume_sync_if_enabled, stop_running_engine, stop_sync, get_sync_status, get_sync_relay, set_sync_relay, trigger_sync, list_sync_snapshots, delete_sync_snapshots, restore_sync_snapshot, sync_without_safety_copy, forget_unpaired_identity, list_duplicates, merge_duplicate_memories, merge_duplicate_spaces, finish_duplicate_review |
| `src-tauri/src/commands/thumbnails.rs` | 400 | StoredThumbnail, thumbnail_relpath, jpeg_dimensions, store_card_thumbnail, remove_card_thumbnail, thumbnail_location, thumbnail_response, save_attachment_thumbnail |
| `src-tauri/src/commands/trash.rs` | 71 | trash_memories, restore_memories, delete_memories_permanently, empty_trash, list_trash, trash_count |
| `src-tauri/src/commands/ui_preferences/mod.rs` | 181 | get_ui_preferences, initialize_ui_preferences, save_ui_preference, initialize |
| `src-tauri/src/commands/ui_preferences/tests.rs` | 286 |  |
| `src-tauri/src/commands/ui_preferences/validation.rs` | 158 |  |
| `src-tauri/src/commands/updates.rs` | 150 | update_bundle_type, ManualRelease, newer_manual_release |
| `src-tauri/src/counters/tests.rs` | 587 |  |
| `src-tauri/src/counters.rs` | 226 | CONVERTED_EVENT, convert_due_counters, change_counter_kind, set_continue_as_since, convert_on_start, convert_and_announce, set_counter_kind, set_counter_continue_as_since, convert_due_counters_now |
| `src-tauri/src/db.rs` | 109 | DbState, create_pool, get_pool, get_db_path, get_local_data_dir, get_attachments_dir |
| `src-tauri/src/dev_isolation.rs` | 249 | configure, plugin, secret_store |
| `src-tauri/src/dev_seed.rs` | 274 | SOURCE_PREFIX, dev_seed_control |
| `src-tauri/src/diagnostics/archive.rs` | 143 |  |
| `src-tauri/src/diagnostics/budgets.rs` | 164 | Operation, app_started, record, BudgetGuard, record_frontend_timing |
| `src-tauri/src/diagnostics/crash_reports.rs` | 161 | CrashReports, setup, get_crash_reporting, set_crash_reporting, WebviewFrame, report_webview_failure, diagnostics_test_native_crash |
| `src-tauri/src/diagnostics/logging.rs` | 145 | plugin |
| `src-tauri/src/diagnostics/mod.rs` | 194 | crash_reports, budgets, trace_commands, MAX_FILE_BYTES, MAX_FILES, LaunchHeader, Diagnostics, save_diagnostics, open_logs_folder, diagnostics_test_panic |
| `src-tauri/src/diagnostics/recorder.rs` | 180 | BUFFER_BYTES, FAILURE_WINDOW, TRACE_DURATION, EXTRA_FILES, TraceStatus |
| `src-tauri/src/diagnostics/recorder_tests.rs` | 285 |  |
| `src-tauri/src/diagnostics/tests.rs` | 236 |  |
| `src-tauri/src/diagnostics/trace_commands.rs` | 79 | get_trace_status, set_trace_mode, diagnostics_test_recorder |
| `src-tauri/src/diagnostics/tracing_layer.rs` | 172 |  |
| `src-tauri/src/diagnostics/webview_crashes.rs` | 125 | watch |
| `src-tauri/src/enrichment/background.rs` | 666 | EnrichmentRunner, start, enqueue_missing, enqueue_edited_links |
| `src-tauri/src/enrichment/cloud/tests.rs` | 470 |  |
| `src-tauri/src/enrichment/cloud.rs` | 751 | CLOUD_PRODUCER_PREFIX, kind_of, enqueue, cancel_unwanted, LibraryKind, library_offer, include_library, stop_library, changed_terms, waits_for_frames, AwaitingVideo, videos_awaiting_frames, save_video_frames, fail_video_frames, sweep_frames |
| `src-tauri/src/enrichment/cloud_pause.rs` | 90 | pause, current, clear, count_failure, reset_failures, settings_generation |
| `src-tauri/src/enrichment/links/input.rs` | 170 |  |
| `src-tauri/src/enrichment/links/mod.rs` | 247 | images_ready, run |
| `src-tauri/src/enrichment/links/persist.rs` | 61 |  |
| `src-tauri/src/enrichment/links/tests.rs` | 419 |  |
| `src-tauri/src/enrichment/mod.rs` | 179 | background, cloud, cloud_pause, persist, queue, worker, ANALYSIS_OFF_MESSAGE, analysis_enabled, defers_for_network, job_waits, producer_enabled, job_types_for_import |
| `src-tauri/src/enrichment/persist.rs` | 374 | AutoTagRecord, store_signal, store_signal_on, store_color_index, clear_auto_tags_by_source_prefix, clear_signals_by_producer_prefix, store_auto_tags, store_auto_tags_on, get_memory_file_path, get_memory_thumb_path, remove_other_producers, remove_embeddings, EmbeddingSource, embedding_source |
| `src-tauri/src/enrichment/queue.rs` | 146 | create_jobs, get_jobs_by_ids, get_pending, get_stats, cancel_jobs_for_memory, load_settings, store_settings |
| `src-tauri/src/enrichment/worker.rs` | 703 | EnrichmentWorker |
| `src-tauri/src/identity/keys.rs` | 97 | derive_master_keypair, derive_x25519_keypair, derive_device_keypair, derive_paired_device_keypair, derive_sync_enc_key, sign_device_cert, verify_device_cert |
| `src-tauri/src/identity/mod.rs` | 290 | keys, recovery, seed, initialize_identity, fresh_device_index, create_identity, AccountKeys, create_paired_identity, now_millis, get_device_identity, has_identity, get_platform, PHRASE_JOIN_PENDING, forget_unpaired_identity |
| `src-tauri/src/identity/recovery.rs` | 464 | RecoveryError, recover_sync_secrets, unlock_account_key |
| `src-tauri/src/identity/seed.rs` | 46 | generate_seed_phrase, validate_seed_phrase, mnemonic_to_seed |
| `src-tauri/src/lib.rs` | 794 | aggregate, links, sync_probe_main, run |
| `src-tauri/src/link_details.rs` | 126 | extract_rendered, PageFetchSession |
| `src-tauri/src/links/android.rs` | 239 | AndroidCaptureAdapter, start |
| `src-tauri/src/links/browser/admission.rs` | 270 |  |
| `src-tauri/src/links/browser/availability.rs` | 299 | AppAvailabilityEpoch, AppAvailabilitySource |
| `src-tauri/src/links/browser/availability_tests.rs` | 123 |  |
| `src-tauri/src/links/browser/commit_hold.rs` | 260 |  |
| `src-tauri/src/links/browser/contract.rs` | 389 | BROWSER_DIRECTORY, BROWSER_PROFILE_FILE, BROWSER_SITES_FILE, MAX_LOGIN_CHILDREN, BROWSER_TEARDOWN_SECONDS, BROWSER_PAUSE_SECONDS, BrowserSessionKey, BrowserProfileKey, BrowserStorage, BrowserSiteInventory, SavedLocalHttpSupport, BrowserCapabilities, BrowserSessionRequest, AutomaticBrowserStorage, AutomaticCapturePolicy, BrowserPageState, BrowserSessionPhase, BrowserSessionStatus, BrowserAction, BrowserObserver, BrowserPairRequest, BrowserPairOutput, BrowserError, CookiePresence, BrowserSiteSummary, BrowserProfileState, BrowserSiteData, NativeSiteTarget, NativeBrowserSite, BrowserAdapter |
| `src-tauri/src/links/browser/deadline.rs` | 185 |  |
| `src-tauri/src/links/browser/finalization.rs` | 240 |  |
| `src-tauri/src/links/browser/finalization_tests.rs` | 569 |  |
| `src-tauri/src/links/browser/hold_tests.rs` | 326 |  |
| `src-tauri/src/links/browser/mod.rs` | 20 | profile, settings, sites, native_hold |
| `src-tauri/src/links/browser/native_hold.rs` | 171 | Library, library, Harness |
| `src-tauri/src/links/browser/observer.rs` | 333 |  |
| `src-tauri/src/links/browser/observer_tests.rs` | 281 |  |
| `src-tauri/src/links/browser/profile/files.rs` | 80 | lock, read, write |
| `src-tauri/src/links/browser/profile/mod.rs` | 278 | BrowserProfileStore |
| `src-tauri/src/links/browser/profile/model.rs` | 168 | MAX_LEDGER_BYTES, MAX_PROFILE_BYTES, MAX_SITES, MAX_ORIGINS, MAX_ERASE_ORIGINS, ProfileError, EraseTarget, ProfileState, ProfileDocument, SiteRecord, SitesDocument |
| `src-tauri/src/links/browser/profile/tests.rs` | 383 |  |
| `src-tauri/src/links/browser/settings.rs` | 291 | project |
| `src-tauri/src/links/browser/sink_tests.rs` | 111 |  |
| `src-tauri/src/links/browser/sites.rs` | 2 |  |
| `src-tauri/src/links/capture.rs` | 244 | platform_supports_capture, CaptureTarget, CaptureRequest, CapturedScreenshot, RenderedPage, CaptureOutput, CaptureCancellation, CaptureAvailability, CaptureAdapter |
| `src-tauri/src/links/files.rs` | 137 |  |
| `src-tauri/src/links/http_tests.rs` | 600 |  |
| `src-tauri/src/links/images.rs` | 114 |  |
| `src-tauri/src/links/linux/admission.rs` | 47 |  |
| `src-tauri/src/links/linux/browser/mod.rs` | 172 |  |
| `src-tauri/src/links/linux/browser/session/chrome.rs` | 260 |  |
| `src-tauri/src/links/linux/browser/session/pair.rs` | 169 |  |
| `src-tauri/src/links/linux/browser/session/tests.rs` | 649 |  |
| `src-tauri/src/links/linux/browser/session.rs` | 357 |  |
| `src-tauri/src/links/linux/browser/storage.rs` | 192 |  |
| `src-tauri/src/links/linux/filter.rs` | 114 |  |
| `src-tauri/src/links/linux/lifetime/logind.rs` | 354 |  |
| `src-tauri/src/links/linux/lifetime/state.rs` | 382 |  |
| `src-tauri/src/links/linux/lifetime/state_tests.rs` | 179 |  |
| `src-tauri/src/links/linux/lifetime.rs` | 283 | NativeHoldMonitor |
| `src-tauri/src/links/linux/mod.rs` | 94 | start, stop, LinuxCaptureAdapter |
| `src-tauri/src/links/linux/native.rs` | 318 | capture_fixture_origin |
| `src-tauri/src/links/linux/native_tests.rs` | 386 |  |
| `src-tauri/src/links/linux/policy.rs` | 233 |  |
| `src-tauri/src/links/macos/browser.rs` | 736 | MacOsBrowserAdapter |
| `src-tauri/src/links/macos/site_match.rs` | 117 |  |
| `src-tauri/src/links/macos.rs` | 324 | browser, MacOsCaptureAdapter, probe |
| `src-tauri/src/links/media.rs` | 381 | MAX_DOWNLOAD_BYTES, sniff |
| `src-tauri/src/links/media_hardening_tests.rs` | 665 |  |
| `src-tauri/src/links/media_tests.rs` | 719 |  |
| `src-tauri/src/links/mod.rs` | 36 | browser, capture, linux, macos, model, protected, settings, share_receipts, store, validation, worker, android |
| `src-tauri/src/links/model.rs` | 172 | LinkJobState, LinkDisabledReason, CaptureMode, ScreenshotRole, LinkImage, ScreenshotReference, LinkDetails, LinkJob, LinkMemory, CreateLinkInput, UpdateLinkInput |
| `src-tauri/src/links/process/fallback_tests.rs` | 117 |  |
| `src-tauri/src/links/process/runtime.rs` | 96 |  |
| `src-tauri/src/links/process.rs` | 536 |  |
| `src-tauri/src/links/protected/analysis.rs` | 365 |  |
| `src-tauri/src/links/protected/images.rs` | 219 |  |
| `src-tauri/src/links/protected/mod.rs` | 767 | ProtectedLinkCapabilities, capabilities, CaptureResult, FailureKind, CaptureFailure, capture |
| `src-tauri/src/links/protected/pending.rs` | 47 |  |
| `src-tauri/src/links/queue.rs` | 389 |  |
| `src-tauri/src/links/settings.rs` | 47 | enabled, set_enabled, enabled_on |
| `src-tauri/src/links/share_receipts.rs` | 103 | committed |
| `src-tauri/src/links/shared_tests.rs` | 563 |  |
| `src-tauri/src/links/sink.rs` | 407 |  |
| `src-tauri/src/links/source.rs` | 112 |  |
| `src-tauri/src/links/source_tests.rs` | 513 |  |
| `src-tauri/src/links/store.rs` | 312 | FETCH_ENABLED_KEY, create, get, update, request_capture, queue_new_generation, completion_matches, received_capture |
| `src-tauri/src/links/tests.rs` | 483 |  |
| `src-tauri/src/links/validation.rs` | 81 | MAX_URL_BYTES, MAX_READABLE_TEXT_BYTES, MAX_NATIVE_IMAGE_BYTES, page_url, html_mime, native_image_mime, details |
| `src-tauri/src/links/worker/producer.rs` | 178 | ProducerError, ManualReservation |
| `src-tauri/src/links/worker/producer_tests.rs` | 332 |  |
| `src-tauri/src/links/worker.rs` | 476 | LinkCaptureRunner, start, changed |
| `src-tauri/src/local_media/tests.rs` | 337 |  |
| `src-tauri/src/local_media.rs` | 264 | LocalMediaServer, local_media_base_url |
| `src-tauri/src/macos_fixture/mod.rs` | 298 | enter, configure, follow_app_lifecycle, plugin, fixture_reply |
| `src-tauri/src/macos_fixture/paths.rs` | 195 | ROOT_VARIABLE, MARKER, IDENTIFIER, Fixture, owner_home |
| `src-tauri/src/macos_fixture/tests.rs` | 286 |  |
| `src-tauri/src/main.rs` | 16 |  |
| `src-tauri/src/media/audio_strip/m4a.rs` | 277 |  |
| `src-tauri/src/media/audio_strip/tests.rs` | 741 |  |
| `src-tauri/src/media/audio_strip.rs` | 406 | check, sent_format, strip |
| `src-tauri/src/media/capture_date/tests.rs` | 340 |  |
| `src-tauri/src/media/capture_date.rs` | 99 | CaptureTime, capture_date_ms_in, capture_date_ms |
| `src-tauri/src/media/color.rs` | 284 | ColorExtractor, rgb_to_lab, hex_to_rgb, named_color_to_rgb, quantize_lab, lab_distance |
| `src-tauri/src/media/derived/build.rs` | 571 | Priority, foreground_waiting, ensure, discard, pause_for_foreground |
| `src-tauri/src/media/derived/mod.rs` | 302 | EDGES, LARGE_EDGE, may_derive, edges_below, Fit, Want, Source, Derived, Manifest, cache_relpaths, Pick, pick, pick_built, settle |
| `src-tauri/src/media/derived/tests.rs` | 588 |  |
| `src-tauri/src/media/derived/worker.rs` | 299 | Job, enqueue, ask, note_activity, start, long_edge, is_plain |
| `src-tauri/src/media/display/android.rs` | 69 | WEBVIEW_LACKS_AVIF, decode_container |
| `src-tauri/src/media/display/apple.rs` | 179 | WEBVIEW_LACKS_AVIF, decode_container |
| `src-tauri/src/media/display/colour.rs` | 410 | SourceColour, into_srgb |
| `src-tauri/src/media/display/linux.rs` | 283 | WEBVIEW_LACKS_AVIF, decode_container |
| `src-tauri/src/media/display/mod.rs` | 120 | DISPLAY_JPEG_QUALITY, DisplayCopy, Pixels, Decoded, is_container_format, needs_display_copy, decode, large_image_limits, encode_jpeg, prepare |
| `src-tauri/src/media/display/store.rs` | 97 | hold_builds, copy_path, write_copy, ensure_copy, open_for_analysis |
| `src-tauri/src/media/display/unavailable.rs` | 2 |  |
| `src-tauri/src/media/display/windows.rs` | 103 | WEBVIEW_LACKS_AVIF, decode_container |
| `src-tauri/src/media/document_text.rs` | 94 | document_text |
| `src-tauri/src/media/document_tokens.rs` | 319 | MAX_TEXT_TOKENS, DOCUMENT_PREFIX, MAX_MEMORY_CONTENT_TOKENS, MAX_MEMORY_TEXT_BATCHES, TextPriority, DocumentInput, plan_documents, tests |
| `src-tauri/src/media/embeddings.rs` | 793 | EMBEDDING_MODEL_KEY, MODEL_VERSION, EMBEDDING_DIM, IMAGE_MATCH_FLOOR, TEXT_MATCH_FLOOR, TEXT_MODEL_FILE, TEXT_MODEL_DATA_FILE, VISION_MODEL_FILE, VISION_MODEL_DATA_FILE, TOKENIZER_FILE, TextRole, EmbeddingGemmaEncoder, mean_embeddings, embedding_signal, cosine |
| `src-tauri/src/media/ephemeral.rs` | 43 | EphemeralPixels |
| `src-tauri/src/media/lfm2_vl.rs` | 665 | MODEL_VERSION, Lfm2VlOutput, Lfm2Vl |
| `src-tauri/src/media/location/details.rs` | 224 | MediaMetadata, inspect, clean |
| `src-tauri/src/media/location/gif.rs` | 56 |  |
| `src-tauri/src/media/location/isobmff.rs` | 358 | AVIF_BRANDS, HEIC_BRANDS, HEIF_BRANDS, is_isobmff_image, carries_location, capture_time, movie_created_at_unix_seconds, remove_location, strip_all |
| `src-tauri/src/media/location/jpeg.rs` | 221 | carries_location, capture_time, remove_location, strip_all |
| `src-tauri/src/media/location/matroska.rs` | 222 |  |
| `src-tauri/src/media/location/mod.rs` | 115 | Treatment, carries_location, capture_time, movie_created_at_unix_seconds, treat |
| `src-tauri/src/media/location/movie.rs` | 286 |  |
| `src-tauri/src/media/location/png.rs` | 165 | carries_location, capture_time, remove_location, strip_all |
| `src-tauri/src/media/location/tests.rs` | 361 |  |
| `src-tauri/src/media/location/tiff.rs` | 396 | TAG_ORIENTATION, is_tiff, carries_location, capture_time, orientation, minimal_orientation, remove_gps, keep_structure_only |
| `src-tauri/src/media/location/webp.rs` | 139 | carries_location, capture_time, remove_location, strip_all |
| `src-tauri/src/media/location/xmp.rs` | 117 | carries_location, blank_location |
| `src-tauri/src/media/measurement.rs` | 156 |  |
| `src-tauri/src/media/mime.rs` | 74 | resolve_mime_type |
| `src-tauri/src/media/mod.rs` | 47 | capture_date, color, derived, display, audio_strip, document_text, document_tokens, embeddings, ephemeral, lfm2_vl, location, mime, ocr, ort_runtime, tags, types, vlm_tagging, is_embeddable_image, mime_to_job_types |
| `src-tauri/src/media/ocr/apple.rs` | 213 | REQUIRES_MODEL_FILES, PRODUCER, MODEL_VERSION, recognize_lines |
| `src-tauri/src/media/ocr/mod.rs` | 198 | OCR_PRODUCER, OCR_MODEL_VERSION, DETECTOR_FILE, RECOGNIZER_FILE, ModelFiles, RecognizedLine, read_text, ocr_signal |
| `src-tauri/src/media/ocr/ppocr.rs` | 342 | REQUIRES_MODEL_FILES, PRODUCER, MODEL_VERSION, recognize_lines |
| `src-tauri/src/media/ort_runtime.rs` | 74 | environment, session_builder |
| `src-tauri/src/media/tags.rs` | 202 | TAG_SOURCE, ScoredTag, VocabularyTagData, vocabulary_vectors, top_tags, tag_signal |
| `src-tauri/src/media/types.rs` | 239 | SignalType, Signal, SignalProducer, ColorPaletteData, ColorInfo, EmbeddingData, OCRData, OCRRegion, CaptionData, VlmTagData, VlmTag |
| `src-tauri/src/media/vlm_tagging.rs` | 791 | CloudAnalysis, CloudFailure, CloudRequest, CloudInput, analyse, unreachable_pause, classify_failure |
| `src-tauri/src/migrations/upgrade_tests.rs` | 427 |  |
| `src-tauri/src/migrations.rs` | 348 | MigrationSpec, REGISTRY, LATEST_VERSION, OLDEST_VERSION, plugin_migrations, sqlx_migrator |
| `src-tauri/src/navigation.rs` | 216 | create_main_window, plugin |
| `src-tauri/src/network/android.rs` | 41 | start |
| `src-tauri/src/network/debug_override.rs` | 30 | start |
| `src-tauri/src/network/gate.rs` | 83 | both |
| `src-tauri/src/network/http.rs` | 16 | client_builder |
| `src-tauri/src/network/kind.rs` | 84 | NetworkKind |
| `src-tauri/src/network/linux.rs` | 191 | kind_of_connection_type, kind_under_a_tunnel, start |
| `src-tauri/src/network/mod.rs` | 91 | gate, http, kind, policy, preferences, transfer, install |
| `src-tauri/src/network/policy.rs` | 253 | NetworkState, NetworkPolicy |
| `src-tauri/src/network/preferences.rs` | 64 | default_only_on_wifi, only_on_wifi, set_only_on_wifi |
| `src-tauri/src/network/transfer.rs` | 186 | TransferKind, Transfer |
| `src-tauri/src/pdf_annotations/tests.rs` | 518 | PDF_ORIGINAL, layer, seed_pdf, target |
| `src-tauri/src/pdf_annotations.rs` | 267 | LAYER_MIME, MAX_LAYER_BYTES, MAX_STROKE_WIDTH, MAX_HEAD_SIZE, STALE_LAYER, PdfAnnotationLayer, PdfShape, ShapeKind, hash, revision, update_aggregate, layer_file, tests, bind_layer, decode_bound_layer, preserve_layers |
| `src-tauri/src/privacy.rs` | 275 | DECISION_REQUIRED, PhotoLocationPolicy, LocationChoice, PrivacySettings, load, save, treatment_for, prepare_for_storage, carries_location |
| `src-tauri/src/scheduler/alarm_payload.rs` | 85 |  |
| `src-tauri/src/scheduler/android_alarms.rs` | 144 | AndroidAlarms, show_now |
| `src-tauri/src/scheduler/commands.rs` | 480 | upsert_memory_schedule, delete_memory_schedule, set_schedule_enabled, list_memory_schedules, list_occurrences_in_range, trigger_todo_reset |
| `src-tauri/src/scheduler/delivery.rs` | 704 | DueReminder, AlarmView, Delivery, classify, summarise_missed, Deliverer, load_due_reminders |
| `src-tauri/src/scheduler/engine.rs` | 515 | OccurrenceContext, insert_pending_occurrences, SchedulerEngine, load_schedule_targets, SchedulerManagedState, start_scheduler, bump_attempt, mark_occurrence_status, now_millis |
| `src-tauri/src/scheduler/mod.rs` | 45 | android_alarms, commands, delivery, engine, notifications, os_alarms, recurrence, sync_os_alarms, sync_os_alarms_for_new_schedule |
| `src-tauri/src/scheduler/notifications.rs` | 281 | CHANNEL_REMINDERS, CHANNEL_TODO_RESET, init_channels, NotificationContent, OutgoingNotification, NotificationSink, AppSink, channel_for_reminder, first_attachment_thumb_relpath, build_content, send_notification, send_todo_reset_success |
| `src-tauri/src/scheduler/os_alarms.rs` | 863 | MAX_OS_ALARMS, OS_ALARM_GRACE_MS, OsAlarm, AlarmBackend, ReconcileReport, OsAlarms, testing |
| `src-tauri/src/scheduler/recurrence.rs` | 426 | HORIZON_DAYS, ScheduleRule, day_section_range, generate_occurrences |
| `src-tauri/src/search/blocks.rs` | 536 | PDF_MIME, BlockKind, Block, Granularity, DateReading, Reading, TypeName, HasName, block_text, blocks_text |
| `src-tauri/src/search/date_reader.rs` | 95 | LocalDates |
| `src-tauri/src/search/dates/named.rs` | 85 |  |
| `src-tauri/src/search/dates/numeric.rs` | 202 |  |
| `src-tauri/src/search/dates/tests.rs` | 661 |  |
| `src-tauri/src/search/dates.rs` | 288 | Granularity, DateReading, Expected, DateError, DateParse, Span, Outcome, days_in_month, parse_date_value_local, parse_date_value |
| `src-tauri/src/search/db.rs` | 188 | search_by_color, TextTerm, ExactWordSql, exact_word_sql, fts_match_expression, fts_exact_word_expression |
| `src-tauri/src/search/grammar.rs` | 901 | DateOutcome, DateReader, UnreadDates, ParsedBlock, ParsedSearchText, parse_search_text, parse_search_text_with, parse_block_text |
| `src-tauri/src/search/memory_search.rs` | 2808 | COLOR_TOLERANCE, RESULT_CARDS, is_semantic_match, SemanticQuery, BlockStatus, SearchOutcome, semantic_words, PinnedDate, validate_membership_query, matching_memory_ids, active_memory_ids, search_memories, search_memories_while_embedding, lexical_ids_for, hydrate_ids, CARD_NOTE_BLOCKS |
| `src-tauri/src/search/mod.rs` | 16 | blocks, date_reader, dates, db, grammar, memory_search, query_embeddings, semantic_readiness |
| `src-tauri/src/search/query_embeddings.rs` | 138 | QueryEmbeddings, shell, Ticket, Preparation |
| `src-tauri/src/search/scale_bench.rs` | 1302 | bench_pool |
| `src-tauri/src/search/semantic_readiness.rs` | 225 | ModelFingerprint, Verdict, SemanticReadiness |
| `src-tauri/src/search/semantic_tests.rs` | 181 |  |
| `src-tauri/src/secrets/android_store.rs` | 237 | AndroidKeystoreStore |
| `src-tauri/src/secrets/keyring_store.rs` | 91 | KeyringStore |
| `src-tauri/src/secrets/mod.rs` | 120 | OPENROUTER_API_KEY, SecretError, SecretStore, app_store, app_store, app_store, openrouter_api_key, set_openrouter_api_key, clear_openrouter_api_key, testing |
| `src-tauri/src/shutdown_log.rs` | 140 | plugin |
| `src-tauri/src/single_instance_linux.rs` | 67 | dbus_id |
| `src-tauri/src/storage_paths.rs` | 93 | extension_for_mime, attachment_relpath, thumbnail_relpath, display_relpath, derived_relpath, derived_marker_relpath |
| `src-tauri/src/structs/enrichment.rs` | 67 | JobType, EnrichmentJob, EnrichmentStats |
| `src-tauri/src/structs/ingest.rs` | 26 | IngestInput, IngestResult |
| `src-tauri/src/structs/mod.rs` | 18 | enrichment, ingest, scheduler, search, settings, ui_preferences, sync |
| `src-tauri/src/structs/scheduler.rs` | 112 | ScheduleDayInput, UpsertMemoryScheduleInput, MemoryScheduleRow, ScheduleOccurrenceRow, AudioDeviceInfo, VoiceRecordingResult |
| `src-tauri/src/structs/search.rs` | 40 | SearchResultItem, ColorSearchResult, SearchedMemory |
| `src-tauri/src/structs/settings.rs` | 248 | CloudModel, CloudKind, CloudKindSetting, CloudAiConfig, EnrichmentSettings, EnrichmentSettingsView |
| `src-tauri/src/structs/sync.rs` | 25 | DeviceIdentityResponse, LinkedDeviceResponse |
| `src-tauri/src/structs/ui_preferences.rs` | 90 | UiPreferenceKey, WritingSpacePreferences, PosterFailurePreference, UiPreferences |
| `src-tauri/src/sync/capture/table_cases.rs` | 368 | Stage, TableCase, all, assert_cases_cover_the_inventory |
| `src-tauri/src/sync/capture/tests.rs` | 713 |  |
| `src-tauri/src/sync/capture.rs` | 150 | ResourceKind, ResourceRef, DirtyResource, dirty_resources, mark_committed, ReceiveTransaction |
| `src-tauri/src/sync/devices.rs` | 516 | INVITER_KEY, RemovedDevice, clean_name, clean_platform, InvitingDevice, remember_inviter, inviting_device, name_inviter, removed_devices, is_removed, display_name, note_authenticated_peer, note_profile, remember_removed, remove_remote_device, allow_removed_device |
| `src-tauri/src/sync/duplicates/mod.rs` | 395 | MemoryCopy, MemoryPair, SpaceCopy, SpacePair, DuplicateReview, review, pending, finish, memory_pairs, space_pairs, combine_into, merge_spaces |
| `src-tauri/src/sync/duplicates/tests.rs` | 406 |  |
| `src-tauri/src/sync/engine.rs` | 969 | DEFAULT_CYCLE_INTERVAL, DISCOVERY_GRACE, count_unsynced_resources, count_open_conflicts, local_device_id, EngineHost, SyncEngine |
| `src-tauri/src/sync/exchange/ancestry/tests.rs` | 152 |  |
| `src-tauri/src/sync/exchange/ancestry.rs` | 782 |  |
| `src-tauri/src/sync/exchange/ancestry_provider.rs` | 209 |  |
| `src-tauri/src/sync/exchange/context.rs` | 151 | DEFAULT_IDLE_TIMEOUT, OpenedBlob, VaultSessions, AllSpacesLocked, FaultPoint, Faults, NoFaults, PullObserver, NoObserver, PullProgress, SyncContext, PeerIdentity |
| `src-tauri/src/sync/exchange/disk.rs` | 60 | MIN_FREE_AFTER_TRANSFER, DiskSpace, HostDisk, require_room |
| `src-tauri/src/sync/exchange/durability.rs` | 28 | require_full_synchronous, restore_synchronous |
| `src-tauri/src/sync/exchange/fetch.rs` | 177 |  |
| `src-tauri/src/sync/exchange/files.rs` | 179 | safe_join, resolve_inside, ensure_no_symlinks, partial_dir, open_regular_for_reading, StagedFile, publish, file_exists_with_len |
| `src-tauri/src/sync/exchange/garbage.rs` | 437 | GRACE_PERIOD, UNLINKED_ROW_GRACE_PERIOD, PARTIAL_MAX_AGE, PARTIAL_MAX_TOTAL_BYTES, GarbagePolicy, GarbageReport, collect_garbage, open_conflict_files, library_files |
| `src-tauri/src/sync/exchange/manifest.rs` | 292 | Page, build_page |
| `src-tauri/src/sync/exchange/mod.rs` | 43 | disk, tests |
| `src-tauri/src/sync/exchange/partial.rs` | 129 | ResumePoint, partial_path, prepare_resume, hash_prefix, remove_quietly, is_partial_name |
| `src-tauri/src/sync/exchange/provider.rs` | 510 | local_hello, check_hello, check_private_membership_compatibility, check_automatic_spaces_compatibility, check_dashboard_compatibility, serve |
| `src-tauri/src/sync/exchange/puller.rs` | 240 | MAX_MANIFEST_ENTRIES, ManifestCursor, Pull, pull |
| `src-tauri/src/sync/exchange/receive_files.rs` | 237 | MAX_TRANSFER_FILE_BYTES |
| `src-tauri/src/sync/exchange/receive_plain.rs` | 749 | Offered, Decoded, Prepared, decode, apply_decoded, delete_resource, distinct_hashes |
| `src-tauri/src/sync/exchange/receive_vault.rs` | 605 |  |
| `src-tauri/src/sync/exchange/references.rs` | 152 | record, clear, repair |
| `src-tauri/src/sync/exchange/report.rs` | 80 | Rejection, PullReport |
| `src-tauri/src/sync/exchange/session.rs` | 64 | peer_identity, pull_from_peer, serve_connection |
| `src-tauri/src/sync/exchange/tests/ancestry.rs` | 109 | head, offline_pair |
| `src-tauri/src/sync/exchange/tests/ancestry_contract.rs` | 632 |  |
| `src-tauri/src/sync/exchange/tests/ancestry_outcomes.rs` | 442 |  |
| `src-tauri/src/sync/exchange/tests/ancestry_round_limit.rs` | 241 |  |
| `src-tauri/src/sync/exchange/tests/automatic.rs` | 963 |  |
| `src-tauri/src/sync/exchange/tests/conflicts.rs` | 119 |  |
| `src-tauri/src/sync/exchange/tests/convergence.rs` | 164 |  |
| `src-tauri/src/sync/exchange/tests/crash.rs` | 139 |  |
| `src-tauri/src/sync/exchange/tests/dashboard.rs` | 107 |  |
| `src-tauri/src/sync/exchange/tests/files.rs` | 307 |  |
| `src-tauri/src/sync/exchange/tests/fixture.rs` | 356 | IO_TIMEOUT, Peer, device, pull_between, pull_contexts, sync_both, settle, FailAt |
| `src-tauri/src/sync/exchange/tests/hostile.rs` | 570 |  |
| `src-tauri/src/sync/exchange/tests/join_convergence.rs` | 267 |  |
| `src-tauri/src/sync/exchange/tests/mod.rs` | 21 | ancestry, fixture |
| `src-tauri/src/sync/exchange/tests/protect_race.rs` | 165 |  |
| `src-tauri/src/sync/exchange/tests/references.rs` | 81 |  |
| `src-tauri/src/sync/exchange/tests/status.rs` | 112 |  |
| `src-tauri/src/sync/exchange/tests/tag_case.rs` | 83 |  |
| `src-tauri/src/sync/exchange/tests/tag_spelling.rs` | 267 |  |
| `src-tauri/src/sync/exchange/tests/transfer.rs` | 530 |  |
| `src-tauri/src/sync/exchange/tests/vault.rs` | 647 |  |
| `src-tauri/src/sync/exchange/transfer.rs` | 283 | Source, Sink, Received, sha256_hex, send_blob, send_blob_from, receive_blob |
| `src-tauri/src/sync/foreground.rs` | 85 | AppForeground, follow_app_lifecycle |
| `src-tauri/src/sync/keystore.rs` | 252 | SyncSecretsStatus, SealedSecrets, StoredSecrets, assess_secrets, load_stored_secrets, sync_secrets_status, seal_device_secrets, persist_sealed_secrets, store_device_secrets, load_device_signing_key, load_master_signing_key, store_master_signing_key, load_sync_enc_key |
| `src-tauri/src/sync/mod.rs` | 24 | capture, devices, duplicates, engine, exchange, foreground, keystore, preferences, probe, protocol, resolution, session_vaults, pairing, snapshots, state, transport, versions |
| `src-tauri/src/sync/pairing/code.rs` | 206 | PREFIX, PairingCode, InvalidCode |
| `src-tauri/src/sync/pairing/frames.rs` | 41 | write_frame, read_frame |
| `src-tauri/src/sync/pairing/invites.rs` | 157 | INVITE_LIFETIME, Refusal, Invite, Invites |
| `src-tauri/src/sync/pairing/mod.rs` | 453 | code, invites, ALPN, INVITES, JoinRequest, Welcome, InviterHost, proof, proof_matches, keying_material, check_code, EXPORTED_CHECKS, check_digits, seen_addresses, serve, Peer, answer, Joined, confirm_over, JoinError, join, ask |
| `src-tauri/src/sync/pairing/tests.rs` | 202 |  |
| `src-tauri/src/sync/preferences.rs` | 79 | is_enabled, set_enabled, load_last_synced_at, save_last_synced_at |
| `src-tauri/src/sync/probe/android.rs` | 75 | take_over_startup |
| `src-tauri/src/sync/probe/args.rs` | 55 | Args |
| `src-tauri/src/sync/probe/corrupt.rs` | 96 | run |
| `src-tauri/src/sync/probe/identity.rs` | 57 | ProbeIdentity, load |
| `src-tauri/src/sync/probe/library.rs` | 111 | open, edit, delete, tag, lock_tag |
| `src-tauri/src/sync/probe/mod.rs` | 54 | main |
| `src-tauri/src/sync/probe/output.rs` | 54 | append_events_to, follow_app_foreground, foreground, event |
| `src-tauri/src/sync/probe/report.rs` | 288 | run |
| `src-tauri/src/sync/probe/resolve.rs` | 63 | run |
| `src-tauri/src/sync/probe/run.rs` | 283 | run |
| `src-tauri/src/sync/probe/seed.rs` | 318 | SENTINEL, run |
| `src-tauri/src/sync/probe/sessions.rs` | 116 | PasswordSessions |
| `src-tauri/src/sync/probe/vault.rs` | 328 | protect, create, edit, delete, resolve, state |
| `src-tauri/src/sync/probe/verify.rs` | 48 | run |
| `src-tauri/src/sync/protocol/codec.rs` | 123 | FrameIo |
| `src-tauri/src/sync/protocol/error.rs` | 54 | ProtocolError |
| `src-tauri/src/sync/protocol/frames.rs` | 239 | PROTOCOL_VERSION, CHUNK_BYTES, MAX_META_BYTES, MAX_FRAME_BYTES, MANIFEST_PAGE_ENTRIES, MANIFEST_PAGE_BYTES, MAX_NEED_ITEMS, MAX_ACK_ENTRIES, ManifestScope, Formats, DeviceProfile, HelloFrame, BlobKey, is_opaque_id, ManifestEntry, AckEntry, AncestryRequest, AncestorEntry, Frame |
| `src-tauri/src/sync/protocol/mod.rs` | 14 |  |
| `src-tauri/src/sync/protocol/wire.rs` | 66 | WireVersion |
| `src-tauri/src/sync/resolution/error.rs` | 77 | ResolutionError, ResolutionResult |
| `src-tauri/src/sync/resolution/labels.rs` | 22 | THIS_DEVICE, UNKNOWN_DEVICE, device_label |
| `src-tauri/src/sync/resolution/mod.rs` | 15 |  |
| `src-tauri/src/sync/resolution/model.rs` | 144 | Choice, Pick, ConflictKind, BranchMeta, ConflictEntry, PROTECTED_LABEL, PLAIN_LABEL, ContentSummary, BranchPreview, ConflictPreview, Resolution, Refresh, Outcome |
| `src-tauri/src/sync/resolution/plain.rs` | 338 | list_plain, open_conflict_entries_for, preview_plain, resolve_plain |
| `src-tauri/src/sync/resolution/summary.rs` | 144 | summarize |
| `src-tauri/src/sync/resolution/tests/choices.rs` | 194 |  |
| `src-tauri/src/sync/resolution/tests/copies.rs` | 208 |  |
| `src-tauri/src/sync/resolution/tests/deletes.rs` | 238 |  |
| `src-tauri/src/sync/resolution/tests/fixture.rs` | 116 | TODO_GRAPH, shared_pair, pair_with_both_edits, exchange_both_ways, only_conflict, current, header, choose, resolved, head_of, exists |
| `src-tauri/src/sync/resolution/tests/mod.rs` | 7 |  |
| `src-tauri/src/sync/resolution/tests/propagation.rs` | 78 |  |
| `src-tauri/src/sync/resolution/tests/stale.rs` | 114 |  |
| `src-tauri/src/sync/session_vaults.rs` | 28 | SessionVaults |
| `src-tauri/src/sync/snapshots/holds.rs` | 198 | file_key, is_held, path_is_held, held_between, let_go_of, all_relpaths |
| `src-tauri/src/sync/snapshots/mod.rs` | 651 | holds, KEEP_FOR_MS, FOLDER, KEEP_ATTACHMENTS, Readiness, SnapshotEntry, SnapshotPlace, now_millis, merge_recorded, before_first_pull, skip, expect_duplicate_review, inviting, note_merged, list, prune, delete_all, prepare_restore, carry_snapshot_list |
| `src-tauri/src/sync/snapshots/tests.rs` | 569 |  |
| `src-tauri/src/sync/state.rs` | 94 | SyncManagedState, PeerConnectionStatus, SyncProgress, RejectedPeer, SafetyCopyQuestion, SyncStatusResponse |
| `src-tauri/src/sync/transport/android_multicast.rs` | 74 | AndroidMulticast |
| `src-tauri/src/sync/transport/certificate.rs` | 359 | EndpointCertificate, CertificateError, VerifiedPeer, SyncCredentials, testing |
| `src-tauri/src/sync/transport/config.rs` | 291 | RELAY_URL_ENV, RelayConfig, ConfigError, TransportConfig |
| `src-tauri/src/sync/transport/connection_kind.rs` | 23 | ConnectionKind, connection_kind |
| `src-tauri/src/sync/transport/endpoint_key.rs` | 86 | load_or_create_endpoint_key |
| `src-tauri/src/sync/transport/handshake.rs` | 698 | ALPN, PROTOCOL_VERSION, CLOSE_AUTH_FAILED, CLOSE_COOLING_DOWN, HandshakeLimits, Role, RejectReason, HandshakeError, exchange, AuthenticatedConnection, authenticate |
| `src-tauri/src/sync/transport/host.rs` | 513 | StartedTransport, TransportFactory, HostEvent, TransportHost |
| `src-tauri/src/sync/transport/iroh_transport.rs` | 1104 | DiscoveryMode, TransportOptions, TransportEvent, TransportError, IrohTransport, merge_addresses, bind_pairing_endpoint |
| `src-tauri/src/sync/transport/local_identity.rs` | 202 | load_sync_credentials |
| `src-tauri/src/sync/transport/mod.rs` | 18 | android_multicast, certificate, config, connection_kind, endpoint_key, handshake, host, iroh_transport, local_identity, peer_book, persisted, radio, roster |
| `src-tauri/src/sync/transport/peer_book.rs` | 247 | PeerBook |
| `src-tauri/src/sync/transport/persisted.rs` | 222 | PEER_ADDRESSES_KEY, LISTEN_PORT_KEY, load_stored_config, save_config, load_known_peers, load_peer_addresses, remember_peer_addresses, load_pinned_peers, load_listen_port, save_listen_port, forget_known_peer, remember_known_peer |
| `src-tauri/src/sync/transport/radio.rs` | 59 | RadioHold, DiscoveryRadio, NoRadioHold, platform_radio, platform_radio, check_platform_ready, check_platform_ready |
| `src-tauri/src/sync/transport/relay_tests.rs` | 424 |  |
| `src-tauri/src/sync/transport/roster.rs` | 141 | PeerRoster |
| `src-tauri/src/sync/versions/automatic.rs` | 296 | MAX_ANCESTORS, AutomaticWinner, MissingHeader, ProofNeeds, ProofLimit, AutomaticDecision, projection_reservation, projection, plan |
| `src-tauri/src/sync/versions/conflicts.rs` | 294 | ConflictReason, Conflict, conflict, open_conflicts, ensure_current |
| `src-tauri/src/sync/versions/error.rs` | 58 | VersionError |
| `src-tauri/src/sync/versions/floor.rs` | 153 | persist_issued, persist_issued_for, forget_in_memory, floor_for, raise, load, after_restore, store |
| `src-tauri/src/sync/versions/history.rs` | 99 | ProofOverlay, ProofReads, History, persist_proof |
| `src-tauri/src/sync/versions/local.rs` | 154 | Committed, CommitReport, commit_dirty, commit_resource, settle_tombstones, settle_tombstones_on |
| `src-tauri/src/sync/versions/mod.rs` | 36 | automatic, floor, history |
| `src-tauri/src/sync/versions/model.rs` | 192 | MAX_PARENTS, VERSION_ID_LEN, new_version_id, is_version_id, VersionHeader, VersionBundle |
| `src-tauri/src/sync/versions/payload.rs` | 78 | Snapshot, content_hash, snapshot, validate_bundle |
| `src-tauri/src/sync/versions/peers.rs` | 104 | record_peer_holds, record_peer_acknowledged, peer_heads, versions_to_send |
| `src-tauri/src/sync/versions/prune.rs` | 21 | prune_payloads |
| `src-tauri/src/sync/versions/receive.rs` | 193 | Received, accept_remote |
| `src-tauri/src/sync/versions/remap.rs` | 70 | remap_memory_ids |
| `src-tauri/src/sync/versions/resolve.rs` | 48 | record_resolution |
| `src-tauri/src/sync/versions/spelling.rs` | 59 |  |
| `src-tauri/src/sync/versions/store.rs` | 201 | load_header, require_header, load_payload, load_bundle, insert_header, insert_payload, local_head, set_local_head |
| `src-tauri/src/sync/versions/tests/automatic_analysis.rs` | 478 |  |
| `src-tauri/src/sync/versions/tests/classification.rs` | 328 |  |
| `src-tauri/src/sync/versions/tests/conflict_storage.rs` | 343 |  |
| `src-tauri/src/sync/versions/tests/join_contract.rs` | 233 |  |
| `src-tauri/src/sync/versions/tests/join_fixture.rs` | 96 | changed, event, joined, renamed, remember, install |
| `src-tauri/src/sync/versions/tests/join_payloads.rs` | 177 |  |
| `src-tauri/src/sync/versions/tests/local_commits.rs` | 167 |  |
| `src-tauri/src/sync/versions/tests/merge_quiet.rs` | 132 |  |
| `src-tauri/src/sync/versions/tests/mod.rs` | 16 |  |
| `src-tauri/src/sync/versions/tests/node.rs` | 279 | TODO_GRAPH, Node, device, memory, space_ref, tag_ref, apply_bundle |
| `src-tauri/src/sync/versions/tests/peers.rs` | 129 |  |
| `src-tauri/src/sync/versions/tests/remap_fixture.rs` | 140 |  |
| `src-tauri/src/sync/versions/tests/restart.rs` | 173 |  |
| `src-tauri/src/sync/versions/tests/restore_counters.rs` | 73 |  |
| `src-tauri/src/sync/versions/tests/validation.rs` | 130 |  |
| `src-tauri/src/sync/versions/vector.rs` | 133 | MAX_VECTOR_ENTRIES, MAX_DEVICE_ID_LEN, DeviceId, Causality, VersionVector |
| `src-tauri/src/tags/pool.rs` | 186 | TagPoolEntry, pool_entries, TagPlacement, add_tag, remove_tag, list_tag_pool, add_memory_tag, remove_memory_tag |
| `src-tauri/src/tags/pool_tests.rs` | 246 |  |
| `src-tauri/src/tags/spelling_tests.rs` | 78 |  |
| `src-tauri/src/tags.rs` | 78 | pool, tag_key, normalize_tag_key |
| `src-tauri/src/testing.rs` | 231 | open_pool, apply_migrations, migrated_pool, record_applied_migrations, migrated_pool_with_history, insert_memory, insert_signal, insert_embedding, launch_vector, add_tag, soft_delete, create_space_with, png_of, FILE_MAGICS, fixture_probe, magics_and, is_sealed_object_frame, leak_kinds, magic_hits |
| `src-tauri/src/thumbnail_hash.rs` | 6 | of_bytes |
| `src-tauri/src/todos.rs` | 699 | TaskItem, TaskItemInspection, ResetSummary, extract_task_items, inspect_task_items, normalize_task_body, sync_memory_tasks_inner, sync_memory_tasks, reset_todo_targets, reset_todo_memory, reset_todo_tasks |
| `src-tauri/src/trash.rs` | 1694 | RETENTION_DAYS, RETENTION_MS, Clock, SystemClock, TrashEnv, Selection, DeleteReport, RestoreReport, TrashedMemory, trash_memories, restore_memories, trash_count, list_trash, purge_expired, delete_permanently, unreferenced_attachments, storage_paths, delete_attachment_rows, PURGE_INTERVAL, run_purge_loop |
| `src-tauri/src/vault/blob.rs` | 314 | BLOB_MAGIC, BLOB_FORMAT, OUTER_HEADER_LEN, MAX_BLOB_LEN, OuterHeader, SealedMemory, SealedBlob, inspect_blob, seal_memory, open_memory |
| `src-tauri/src/vault/chunk_cipher.rs` | 53 |  |
| `src-tauri/src/vault/conflict_seal.rs` | 30 | seal_conflict_record, open_conflict_record |
| `src-tauri/src/vault/descriptor.rs` | 243 | DESCRIPTOR_MAGIC, DESCRIPTOR_FORMAT, NONCE_LEN, TAG_LEN, DESCRIPTOR_LEN, SpaceKeyDescriptor |
| `src-tauri/src/vault/error.rs` | 92 | VaultError |
| `src-tauri/src/vault/gc.rs` | 136 | GC_MAGIC, GC_FORMAT, MAX_GC_BLOB_IDS, GcList, GcSigner |
| `src-tauri/src/vault/header.rs` | 175 | HEADER_FORMAT, MAX_OBJECT_REFS, MAX_ENCODED_HEADER_BYTES, ObjectRole, ObjectRef, SealedHeaderV1 |
| `src-tauri/src/vault/ids.rs` | 70 | ID_LEN |
| `src-tauri/src/vault/kdf.rs` | 83 | KDF_ARGON2ID_V13, SALT_LEN, MAX_PASSWORD_BYTES, MEMORY_KIB_RANGE, ITERATIONS_RANGE, PARALLELISM_RANGE, KdfParams |
| `src-tauri/src/vault/keys.rs` | 82 | KEY_LEN, SpaceKey, UnlockedSpace |
| `src-tauri/src/vault/mod.rs` | 45 | private_membership, profile |
| `src-tauri/src/vault/object.rs` | 430 | OBJECT_MAGIC, OBJECT_FORMAT, OBJECT_SALT_LEN, CHUNK_PLAIN_LEN, MAX_OBJECT_PLAINTEXT, OBJECT_HEADER_LEN, ObjectHeader, ObjectDigest, ciphertext_len_for, inspect_object_header, seal_object, open_object, seal_object_bytes, open_object_bytes |
| `src-tauri/src/vault/object_range.rs` | 96 | ObjectRange, open_object_range |
| `src-tauri/src/vault/padding.rs` | 18 | MIN_BUCKET, BUCKET_CAP, CHUNK_BUCKET, padded_len, is_bucket |
| `src-tauri/src/vault/private_membership.rs` | 77 | PrivateMembership |
| `src-tauri/src/vault/profile.rs` | 385 | PROFILE_FORMAT, SealedProfile, seal_profile, open_profile, merge_profiles |
| `src-tauri/src/vault/store.rs` | 224 | Stored, ObjectManifestEntry, put_descriptor, replace_descriptor_after_rewrap, get_descriptor, put_blob, get_blob, blob_ids, apply_signed_gc_list, put_object_manifest, object_manifest |
| `src-tauri/src/vault/tests/blob_cases.rs` | 297 |  |
| `src-tauri/src/vault/tests/descriptor_cases.rs` | 224 |  |
| `src-tauri/src/vault/tests/fixture.rs` | 134 | PASSWORD, SENTINEL, MEMORY_ID, VERSION_ID, PARENT_ID, DEVICE, VERSION_CREATED_AT, MEMORY_UPDATED_AT, cheap_kdf, space_with_key, space, aggregate, live_header, live_memory, sentinel_memory, tombstone_memory, object_ref, contains, pattern |
| `src-tauri/src/vault/tests/gc_cases.rs` | 135 |  |
| `src-tauri/src/vault/tests/mod.rs` | 11 |  |
| `src-tauri/src/vault/tests/object_cases.rs` | 315 |  |
| `src-tauri/src/vault/tests/object_range_cases.rs` | 193 |  |
| `src-tauri/src/vault/tests/padding_cases.rs` | 42 |  |
| `src-tauri/src/vault/tests/profile_cases.rs` | 193 |  |
| `src-tauri/src/vault/tests/store_cases.rs` | 361 |  |
| `src-tauri/src/vault/tests/vectors.rs` | 171 |  |
| `src-tauri/src/vault_conflicts/heads.rs` | 85 | Identity, identity_of, VersionsByMemory, load_versions, heads, pick_mine, class_representative |
| `src-tauri/src/vault_conflicts/list.rs` | 105 | generic_entry, open_entry, list_protected, entries_for_memory |
| `src-tauri/src/vault_conflicts/mod.rs` | 14 |  |
| `src-tauri/src/vault_conflicts/preview.rs` | 72 | preview_protected |
| `src-tauri/src/vault_conflicts/record.rs` | 133 | RECORD_FORMAT, ConflictRecord, StoredRow, seal_record, open_record, rows_of_space, all_rows, row_by_id, put_row, delete_row |
| `src-tauri/src/vault_conflicts/scan.rs` | 167 | ScanReport, scan_space, scan_with |
| `src-tauri/src/vault_conflicts/unlock.rs` | 85 | detect_on_unlock, refresh_unlocked, Refreshed, refresh_unlocked_reporting |
| `src-tauri/src/vault_files.rs` | 265 | object_relpath, staged_path, upload_path, claim_upload, clear_uploads, object_path, staging_dir, write_durably, publish_staged, staged_object_ids, published_object_ids, remove_file_and_empty_parents, create_for_writing, sync_parent, restore_dir, restore_path, restore_thumb_path, restore_candidates, restore_thumb_candidates, place_restored_thumb, place_restored |
| `src-tauri/src/vault_locks/guard.rs` | 146 | LOCKED_MESSAGE, Lock, open_session_for, attachment_lock, hash_lock, held_inside_memory, memory_shows_held_sql, memory_lock, is_sealed_resource, ensure_attachment_open, ensure_memory_open, has_plain_reference |
| `src-tauri/src/vault_locks/hold.rs` | 228 | sealed_digest, remember_sealed, simulate_legacy_hold, release_held_attachments, is_held_by_any_vault, HeldFile, files_held_by, drop_hold, forget_scheduled_scrub, repoint_holds |
| `src-tauri/src/vault_locks/mod.rs` | 26 |  |
| `src-tauri/src/vault_locks/placeholder.rs` | 18 | SEALED_PLACEHOLDER_MIME, sealed_placeholder |
| `src-tauri/src/vault_locks/reconcile.rs` | 96 | memories_touching_vault, repair_plain_files_of_session, repair_present_plain_files |
| `src-tauri/src/vault_locks/route.rs` | 48 | Route, route_attachment |
| `src-tauri/src/vault_locks/tests/command_cases.rs` | 102 |  |
| `src-tauri/src/vault_locks/tests/fixture.rs` | 145 | SHARED_CONTENT_MARKER, SHARED_MEMORY, PLAIN_MEMORY, Shared, bytes_appear_under |
| `src-tauri/src/vault_locks/tests/guard_cases.rs` | 128 |  |
| `src-tauri/src/vault_locks/tests/mod.rs` | 7 |  |
| `src-tauri/src/vault_locks/tests/reconcile_cases.rs` | 64 |  |
| `src-tauri/src/vault_locks/tests/route_cases.rs` | 76 |  |
| `src-tauri/src/vault_locks/tests/search_cases.rs` | 191 |  |
| `src-tauri/src/vault_session/error.rs` | 67 | SessionError, SessionResult |
| `src-tauri/src/vault_session/http_media.rs` | 370 | LOOPBACK, MediaServer, Request, Reply, read_request, plain, preflight, media_reply, write_reply, write_reply_while |
| `src-tauri/src/vault_session/index.rs` | 462 | SearchIndex, Hit, IgnoredBlock, VaultQuery, matchable_fingerprint |
| `src-tauri/src/vault_session/load_sealed.rs` | 276 | load_sealed, project_space, thumbnail_of, project_single_head, latest_profile |
| `src-tauri/src/vault_session/media.rs` | 256 | MAX_RANGE_BYTES, MAX_WHOLE_BYTES, MediaContext, Delivery, MediaSlice, OriginalCopy, slice_in_memory |
| `src-tauri/src/vault_session/mod.rs` | 44 |  |
| `src-tauri/src/vault_session/projection.rs` | 205 | ProjectedSpace, MediaEntry, MediaTable, Lineage, VaultSearch, ProjectedMemory, ProjectionInput, Projection |
| `src-tauri/src/vault_session/protocol.rs` | 198 | respond |
| `src-tauri/src/vault_session/session.rs` | 241 | SessionEpoch, Session, Sessions, SESSIONS |
| `src-tauri/src/vault_session/tests/http_media_cases.rs` | 326 |  |
| `src-tauri/src/vault_session/tests/leak_cases.rs` | 124 |  |
| `src-tauri/src/vault_session/tests/media_cases.rs` | 118 |  |
| `src-tauri/src/vault_session/tests/mod.rs` | 9 |  |
| `src-tauri/src/vault_session/tests/projection_cases.rs` | 236 |  |
| `src-tauri/src/vault_session/tests/search_cases.rs` | 266 |  |
| `src-tauri/src/vault_session/tests/session_cases.rs` | 142 |  |
| `src-tauri/src/vault_session/tests/version_cases.rs` | 298 |  |
| `src-tauri/src/vault_session/tests/world.rs` | 126 | Fixture, tree_fingerprint |
| `src-tauri/src/vault_session/text.rs` | 137 | plain_text_of_body, tokenize |
| `src-tauri/src/vault_session/unlock.rs` | 135 | unlock_with_password, retired_with_password, retired_key, unlock_space, unlock_key_only |
| `src-tauri/src/vault_session/view.rs` | 278 | SessionSummary, AttachmentView, ColorView, MemoryCardView, SpaceView, TrashedMemoryView, SearchHitView, MemoryDetailView, summary, space_view, trashed_views, card_view, detail_view |
| `src-tauri/src/vault_stream/hashing.rs` | 30 | HashingReader |
| `src-tauri/src/vault_stream/image.rs` | 69 | THUMBNAIL_SOURCE_LIMIT, ImageThumbnail, ImageDescription, describe_image, wants_thumbnail |
| `src-tauri/src/vault_stream/mod.rs` | 18 |  |
| `src-tauri/src/vault_stream/pipe.rs` | 111 | PIPE_SLOTS, PIPE_MESSAGE_LEN, Message, PipeWriter, PipeReader, pipe, channel |
| `src-tauri/src/vault_stream/seal.rs` | 100 | SealedFile, seal_source_to_file, seal_reader_to_file |
| `src-tauri/src/vault_stream/source.rs` | 132 | OriginalSource |
| `src-tauri/src/vault_stream/tests/mod.rs` | 21 | space, pattern |
| `src-tauri/src/vault_stream/tests/pipe_cases.rs` | 43 |  |
| `src-tauri/src/vault_stream/tests/seal_cases.rs` | 215 |  |
| `src-tauri/src/vault_stream/tests/upload_cases.rs` | 156 |  |
| `src-tauri/src/vault_stream/upload.rs` | 363 | MAX_PENDING_UPLOADS, UploadRequest, SealedPart, SealedThumbnail, FinishedUpload, UploadSummary, UploadBook |
| `src-tauri/src/vault_write/borrow.rs` | 112 | HELD_FILE_LOCKED_MESSAGE, BorrowedFile, HeldLookup, find_held_original |
| `src-tauri/src/vault_write/commit.rs` | 96 | Prepared, begin_immediate, settle, store, publish_staged, discard_staged |
| `src-tauri/src/vault_write/conflict.rs` | 339 | resolve_protected |
| `src-tauri/src/vault_write/context.rs` | 19 | WriteContext |
| `src-tauri/src/vault_write/delete_protected.rs` | 106 | delete_protected_space, delete_protected_space_observed, confirmation_of |
| `src-tauri/src/vault_write/files.rs` | 354 | StagedPart, PresealedFile, Original, PortableFile, normalized_mime, verify_hash, seal_original, seal_thumbnail, seal_portable, sealed_source, open_sealed_thumbnail, write_plain_copy, presealed_file, staged_object_ids, discard_staged_ids |
| `src-tauri/src/vault_write/garbage.rs` | 420 | ORPHAN_FILE_MIN_AGE, GarbagePlan, Collected, Retention, plan_garbage, collect_garbage, collect_garbage_aged, sweep_orphan_objects |
| `src-tauri/src/vault_write/header.rs` | 84 | Content, successor_header, require_lineage |
| `src-tauri/src/vault_write/library.rs` | 103 | LibraryMemory, read_library_memory |
| `src-tauri/src/vault_write/link_capture.rs` | 484 | LinkCaptureContent, LinkCaptureReplacement, apply_link_capture, apply_link_capture_guarded, link_analysis_fingerprint |
| `src-tauri/src/vault_write/mod.rs` | 96 | restore_journal, now_ms, fresh_id |
| `src-tauri/src/vault_write/move_between.rs` | 304 | move_between_spaces, move_to_locked_space |
| `src-tauri/src/vault_write/move_in.rs` | 446 | MovedIn, move_in_with_key, move_in_with_session, move_in_checked, AutomaticMoved, move_in_automatic_at, move_in_automatic_observed |
| `src-tauri/src/vault_write/move_out.rs` | 572 | MoveOutcome, move_out_to_library, move_out_to_space |
| `src-tauri/src/vault_write/patch.rs` | 344 | MemoryPatch, TagEdit, TagPlacement, patch_memory, apply_patch, apply_tag_edit, explicit_among |
| `src-tauri/src/vault_write/poster.rs` | 128 | PosterOutcome, attach_poster |
| `src-tauri/src/vault_write/private_membership.rs` | 139 | keep_automatic_member, save_automatic_query |
| `src-tauri/src/vault_write/profile.rs` | 281 | SpaceProfilePatch, SpaceCover, patch_space_profile, ProfileUpdate, profile_adding |
| `src-tauri/src/vault_write/remove_protection.rs` | 526 | RemovedProtection, remove_protection, remove_protection_observed, remove_protection_on |
| `src-tauri/src/vault_write/restore.rs` | 376 | reconcile_session_holds |
| `src-tauri/src/vault_write/restore_journal.rs` | 735 | RESTORE_RESERVE, Drained, NOT_ON_WINDOWS, require_supported_platform, require_room, readable_size, drain, resume, run_open, remaining, restore_pending_for, part_path, recover_restores |
| `src-tauri/src/vault_write/salvage.rs` | 631 | Salvaged, salvage_retired, SurvivorView, deleted_survivors, recover_deleted, recover_deleted_observed, settle_pending_links |
| `src-tauri/src/vault_write/save.rs` | 627 | MemoryDraft, WriteOutcome, save_memory, create_memory, save_pdf_layer |
| `src-tauri/src/vault_write/seal.rs` | 128 | Draft, SealedVersion, seal_version, seal_aggregate, seal_tombstone, invalid |
| `src-tauri/src/vault_write/tests/bounded_ram_cases.rs` | 598 |  |
| `src-tauri/src/vault_write/tests/conflict_cases.rs` | 714 |  |
| `src-tauri/src/vault_write/tests/crash_cases.rs` | 167 |  |
| `src-tauri/src/vault_write/tests/create_cases.rs` | 141 |  |
| `src-tauri/src/vault_write/tests/delete_protected_cases.rs` | 875 |  |
| `src-tauri/src/vault_write/tests/edit_cases.rs` | 289 |  |
| `src-tauri/src/vault_write/tests/garbage_cases.rs` | 575 |  |
| `src-tauri/src/vault_write/tests/guard_cases.rs` | 128 |  |
| `src-tauri/src/vault_write/tests/hold_cases.rs` | 1506 |  |
| `src-tauri/src/vault_write/tests/lab.rs` | 395 | KINDS, Lab, memory_in, file_of, edited, blank, with_file, created_draft, file_sizes, empty_prepared_with_blob, commit_after_relock, plain_bytes, second_vault, upload_file, portable_record, delete_for_good |
| `src-tauri/src/vault_write/tests/link_capture_cases.rs` | 1151 |  |
| `src-tauri/src/vault_write/tests/media_cases.rs` | 809 |  |
| `src-tauri/src/vault_write/tests/mod.rs` | 25 |  |
| `src-tauri/src/vault_write/tests/move_cases.rs` | 445 |  |
| `src-tauri/src/vault_write/tests/patch_cases.rs` | 401 |  |
| `src-tauri/src/vault_write/tests/pdf_cases.rs` | 429 |  |
| `src-tauri/src/vault_write/tests/poster_cases.rs` | 666 |  |
| `src-tauri/src/vault_write/tests/profile_cases.rs` | 128 |  |
| `src-tauri/src/vault_write/tests/protect_cases.rs` | 65 |  |
| `src-tauri/src/vault_write/tests/reminder_cases.rs` | 208 |  |
| `src-tauri/src/vault_write/tests/remove_protection_cases.rs` | 2713 |  |
| `src-tauri/src/vault_write/tests/tag_cases.rs` | 101 |  |
| `src-tauri/src/vault_write/tests/trash_cases.rs` | 517 |  |
| `src-tauri/src/vault_write/tests/trio.rs` | 243 | Replica, Trio |
| `src-tauri/src/vault_write/trash.rs` | 270 | TRASH_RETENTION_MS, trash_memories, restore_memories, delete_trashed, purge_expired, age_trash_for_dev, Tidied, tidy_after_unlock, is_expired |
| `src-tauri/src/vectors/mod.rs` | 707 | StoredVector, Modality, VectorHit, relevant_similarity, VectorIndex |
| `src-tauri/src/vectors/query_reference.rs` | 523 | MODEL_VERSION, WORDS, MEAN |
| `src-tauri/src/vectors/relevance_tests.rs` | 149 |  |
| `src-tauri/src/vectors/stored_tests.rs` | 354 |  |
| `src-tauri/src/veil.rs` | 82 | MASK, is_veiled, mask_body |
| `src-tauri/src/webview_history.rs` | 169 | remember, forget_soon, forget_main |
