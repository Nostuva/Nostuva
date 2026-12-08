use tauri::Manager;

pub mod aggregate;
#[cfg(target_os = "android")]
mod android_jni;
#[cfg(target_os = "android")]
mod android_link_share;
mod app_meta;
mod attachment_protocol;
mod attachment_url;
mod audio;
mod automatic_spaces;
#[cfg(feature = "bench")]
mod bench;
mod byte_range;
mod commands;
mod counters;
mod db;
#[cfg(all(desktop, debug_assertions))]
mod dev_isolation;
mod dev_seed;
mod diagnostics;
mod enrichment;
mod identity;
mod link_details;
pub mod links;
mod local_media;
#[cfg(feature = "macos-fixture")]
mod macos_fixture;
mod media;
mod migrations;
mod navigation;
mod network;
mod pdf_annotations;
mod privacy;
mod scheduler;
mod search;
mod secrets;
mod shutdown_log;
#[cfg(target_os = "linux")]
mod single_instance_linux;
mod storage_paths;
mod structs;
mod sync;
mod tags;
#[cfg(test)]
mod testing;
mod thumbnail_hash;
mod todos;
mod trash;
#[allow(dead_code, unused_imports)]
mod vault;
mod vault_conflicts;
mod vault_files;
mod vault_locks;
mod vault_session;
mod vault_stream;
mod vault_write;
mod vectors;
mod veil;
mod webview_history;

#[cfg(all(
    any(desktop, target_os = "ios"),
    any(debug_assertions, feature = "diagnostics-test")
))]
const DEV_IDENTIFIER: &str = "com.nostuva.app.dev";

#[cfg(feature = "sync-probe")]
pub fn sync_probe_main() {
    sync::probe::main()
}

#[cfg(all(
    desktop,
    any(test, not(any(debug_assertions, feature = "diagnostics-test")))
))]
fn updater_enabled(config: &tauri::Config) -> bool {
    !config
        .plugins
        .0
        .get("updater")
        .and_then(|updater| updater.get("endpoints"))
        .and_then(serde_json::Value::as_array)
        .is_some_and(Vec::is_empty)
}

// Windows keeps "main" hidden until its first page loads and shows it then.
#[cfg(all(desktop, not(feature = "macos-fixture")))]
fn focus_main_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if let Err(error) = window.unminimize().and_then(|_| window.set_focus()) {
        log::warn!("Could not focus the running window for a second launch: {error}");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(feature = "macos-fixture")]
    macos_fixture::enter();
    diagnostics::budgets::app_started();
    // rustls is compiled with multiple crypto providers (ring via QUIC, aws-lc-rs via
    // transitive deps), so it has no unambiguous automatic default. reqwest's TLS client
    // then panics ("No rustls crypto provider is configured") on first use, which aborts
    // the process on Android. Install a process-wide default before any client is built.
    if rustls::crypto::ring::default_provider()
        .install_default()
        .is_err()
    {
        log::debug!("rustls crypto provider already installed");
    }

    let migrations = migrations::plugin_migrations();

    #[cfg(all(
        any(desktop, target_os = "ios"),
        any(debug_assertions, feature = "diagnostics-test")
    ))]
    let context = {
        let mut context = tauri::generate_context!();
        context.config_mut().identifier = DEV_IDENTIFIER.to_string();
        #[cfg(desktop)]
        if let Err(error) = dev_isolation::configure(context.config_mut()) {
            eprintln!("Disposable launch refused: {error}");
            std::process::exit(1);
        }
        context
    };
    #[cfg(not(all(
        any(desktop, target_os = "ios"),
        any(debug_assertions, feature = "diagnostics-test")
    )))]
    let context = tauri::generate_context!();

    #[cfg(feature = "macos-fixture")]
    let context = {
        let mut context = context;
        macos_fixture::configure(context.config_mut());
        context
    };

    #[cfg(feature = "bench")]
    bench::guard(context.config());

    #[cfg(windows)]
    let context = {
        let mut context = context;
        for window in &mut context.config_mut().app.windows {
            if window.label == "main" {
                window.visible = false;
            }
        }
        context
    };

    #[cfg(desktop)]
    let context = {
        let mut context = context;
        for window in &mut context.config_mut().app.windows {
            if window.label == "main" {
                window.create = false;
            }
        }
        context
    };

    let builder = tauri::Builder::default();
    // First, so a second launch exits before any later plugin touches the library.
    // The macOS fixture sandbox denies the plugin's socket in /tmp.
    #[cfg(all(desktop, not(feature = "macos-fixture")))]
    let builder = {
        let single_instance = tauri_plugin_single_instance::Builder::new()
            .callback(|app, _, _| focus_main_window(app));
        #[cfg(target_os = "linux")]
        let single_instance =
            single_instance.dbus_id(single_instance_linux::dbus_id(context.config()));
        builder.plugin(single_instance.build())
    };
    #[cfg(feature = "macos-fixture")]
    let builder = builder.plugin(macos_fixture::plugin());
    #[cfg(all(desktop, debug_assertions))]
    let builder = builder.plugin(dev_isolation::plugin());
    #[cfg(windows)]
    let builder = {
        let first_page_loaded = std::sync::atomic::AtomicBool::new(false);
        builder.on_page_load(move |webview, payload| {
            if webview.label() != "main"
                || payload.event() != tauri::webview::PageLoadEvent::Finished
                || first_page_loaded.swap(true, std::sync::atomic::Ordering::AcqRel)
            {
                return;
            }
            if let Err(error) = webview.window().show() {
                log::error!("Could not show the ready main window: {error}");
            }
        })
    };

    #[cfg(target_os = "android")]
    let builder = builder.plugin(commands::document_files::export_picker_plugin());
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    let app = builder
        .plugin(navigation::plugin())
        .plugin(diagnostics::plugin())
        .plugin(tauri_plugin_log::Builder::new().skip_logger().build())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("restore-on-startup")
                .setup(|app, _| {
                    commands::backup::restore::apply_pending(app)
                        .map_err(|error| std::io::Error::other(error))?;
                    Ok(())
                })
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(shutdown_log::plugin())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_sql::Builder::default()
                .add_migrations("sqlite:memories.db", migrations)
                .build(),
        )
        .setup(|app| {
            #[cfg(desktop)]
            navigation::create_main_window(app)?;
            #[cfg(all(feature = "sync-probe", target_os = "android"))]
            if sync::probe::take_over_startup(app)? {
                return Ok(());
            }
            #[cfg(desktop)]
            {
                #[cfg(not(any(debug_assertions, feature = "diagnostics-test")))]
                if updater_enabled(app.config()) {
                    app.handle()
                        .plugin(tauri_plugin_updater::Builder::new().build())?;
                }
                app.handle().plugin(tauri_plugin_process::init())?;
            }
            let handle = app.handle().clone();
            let pool = tauri::async_runtime::block_on(db::create_pool(&handle));
            if let Err(error) = &pool {
                log::error!("Database pool initialization failed: {}", error);
            }
            if let Ok(pool) = &pool {
                tauri::async_runtime::block_on(sync::versions::floor::load(pool));
                tauri::async_runtime::block_on(counters::convert_on_start(pool));
            }
            app.manage(db::DbState::from_startup_result(pool));
            commands::spaces::init_attempt_state(app.handle());
            app.manage(sync::foreground::AppForeground::new());
            #[cfg(target_os = "android")]
            android_link_share::start(handle.clone());
            tauri::async_runtime::block_on(network::install(&handle));
            app.manage(sync::state::SyncManagedState::new());
            let recovery_app = handle.clone();
            tauri::async_runtime::spawn(async move {
                commands::spaces::recover_interrupted_protections(&recovery_app).await;
                if let (Ok(pool), Ok(dir)) = (
                    db::get_pool(&recovery_app),
                    db::get_attachments_dir(&recovery_app),
                ) {
                    if let Err(error) = commands::pdf_annotations::sweep_orphans(
                        &pool,
                        &dir,
                        std::time::Duration::from_secs(3600),
                    )
                    .await
                    {
                        log::warn!("Failed to sweep unused PDF annotation files: {error}");
                    }
                }
                commands::sync::resume_sync_if_enabled(&recovery_app).await;
            });
            app.manage(audio::RecordingManagedState::new());
            app.manage(scheduler::SchedulerManagedState::new());
            #[cfg(target_os = "android")]
            app.manage(scheduler::OsAlarms::new(Box::new(
                scheduler::android_alarms::AndroidAlarms,
            )));
            app.manage(vectors::VectorIndex::new());
            app.manage(automatic_spaces::runtime::AutomaticSpaces::default());
            app.manage(search::semantic_readiness::SemanticReadiness::new());
            app.manage(enrichment::background::EnrichmentRunner::new());
            app.manage(links::browser::AppAvailabilitySource::new());
            #[cfg(target_os = "linux")]
            links::linux::start(handle.clone());
            app.manage(links::worker::LinkCaptureRunner::new());
            #[cfg(target_os = "linux")]
            app.state::<links::worker::LinkCaptureRunner>()
                .register_adapter(std::sync::Arc::new(links::linux::LinuxCaptureAdapter::new()));
            #[cfg(target_os = "macos")]
            app.state::<links::worker::LinkCaptureRunner>()
                .register_adapter(std::sync::Arc::new(links::macos::MacOsCaptureAdapter));
            #[cfg(target_os = "android")]
            app.state::<links::worker::LinkCaptureRunner>()
                .register_adapter(std::sync::Arc::new(links::android::AndroidCaptureAdapter));
            #[cfg(target_os = "android")]
            links::android::start(handle.clone());
            app.manage(commands::models::ModelDownloads::default());
            app.manage(std::sync::Arc::new(
                commands::backup::ExportControl::default(),
            ));
            app.manage(commands::network::HeldTransfers::default());
            let index_app = handle.clone();
            tauri::async_runtime::spawn(async move {
                let Ok(pool) = db::get_pool(&index_app) else {
                    return;
                };
                if let Err(error) = index_app
                    .state::<vectors::VectorIndex>()
                    .ensure_rebuilt(&pool)
                    .await
                {
                    log::error!("Failed to rebuild vector index: {error}");
                }
            });
            automatic_spaces::runtime::start(handle.clone());
            enrichment::background::start(handle.clone());
            #[cfg(desktop)]
            media::derived::start(handle.clone());
            links::worker::start(handle.clone());
            scheduler::notifications::init_channels(&handle);
            tauri::async_runtime::spawn(trash::run_purge_loop(handle.clone()));
            let scheduler_app = handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = scheduler::start_scheduler(scheduler_app).await {
                    log::error!("Failed to start scheduler engine: {error}");
                }
            });
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol("attachment", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(attachment_protocol::handle(&app, request));
            });
        })
        .invoke_handler(tauri::generate_handler![
            commands::spaces::ordinary::create_space,
            commands::spaces::ordinary::set_space_backdrop,
            commands::spaces::ordinary::space_id_for_slug,
            commands::spaces::automatic::save_search_as_space,
            commands::spaces::automatic::preview_space_query,
            commands::spaces::automatic::update_space_query,
            commands::spaces::automatic::add_space_memories_by_hand,
            commands::spaces::automatic::remove_space_memories_by_hand,
            commands::spaces::automatic::list_removed_space_memories,
            commands::spaces::automatic::restore_removed_space_memory,
            commands::spaces::automatic::refresh_automatic_spaces,
            commands::spelling::get_spelling_settings,
            commands::spelling::set_spelling_settings,
            commands::spelling::spelling_check_word,
            commands::spelling::spelling_misspellings,
            commands::spelling::spelling_learn_word,
            commands::spelling::spelling_ignore_word,
            #[cfg(feature = "macos-fixture")]
            macos_fixture::fixture_reply,
            #[cfg(feature = "bench")]
            bench::bench_plan,
            #[cfg(feature = "bench")]
            bench::bench_progress,
            #[cfg(feature = "bench")]
            bench::bench_finish,
            diagnostics::save_diagnostics,
            diagnostics::trace_commands::get_trace_status,
            diagnostics::trace_commands::set_trace_mode,
            diagnostics::budgets::record_frontend_timing,
            diagnostics::trace_commands::diagnostics_test_recorder,
            diagnostics::open_logs_folder,
            diagnostics::diagnostics_test_panic,
            diagnostics::crash_reports::get_crash_reporting,
            diagnostics::crash_reports::set_crash_reporting,
            diagnostics::crash_reports::report_webview_failure,
            diagnostics::crash_reports::diagnostics_test_native_crash,
            dev_seed::dev_seed_control,
            commands::backup::export_archive,
            commands::backup::export_needs_password,
            commands::backup::cancel_export,
            commands::backup::import_archive,
            commands::backup::has_pending_restore,
            commands::attachments::attachments_open,
            commands::attachments::attachments_reveal,
            commands::attachments::attachments_copy_image,
            // Ingest commands
            commands::ingest::ingest_file,
            commands::ingest::ingest_document,
            commands::document_files::read_document_chunk,
            commands::ingest::ingest_path,
            commands::ingest::link_memory_attachment,
            commands::ingest::replace_attachment_bytes,
            commands::pdf_annotations::load_pdf_annotation_layer,
            commands::pdf_annotations::read_pdf_original_chunk,
            commands::pdf_annotations::save_pdf_annotation_layer,
            commands::pdf_annotations::session_save_pdf_annotation_layer,
            commands::pdf_annotations::verify_pdf_original,
            commands::native_picker::native_picker_active,
            commands::save_copy::save_file_copy,
            commands::save_copy::attachments_save_copy,
            commands::media_details::attachment_media_details,
            commands::media_details::remove_attachment_metadata,
            commands::share::attachments_share,
            commands::spaces::session_commands::session_media_details,
            commands::privacy::get_privacy_settings,
            commands::privacy::save_privacy_settings,
            commands::privacy::photo_carries_location,
            commands::privacy::photo_capture_date,
            commands::privacy::paths_carrying_location,
            commands::privacy::treat_photo_for_import,
            commands::thumbnails::save_attachment_thumbnail,
            local_media::local_media_base_url,
            // Enrichment commands
            commands::enrichment::enrich_memory_manual,
            commands::enrichment::process_pending_enrichments,
            commands::enrichment::get_analysis_enabled,
            commands::enrichment::get_enrichment_status,
            commands::enrichment::cancel_enrichment,
            commands::enrichment::get_memory_signals,
            commands::enrichment::image_analysis_details,
            commands::enrichment::get_memory_auto_tags,
            tags::pool::list_tag_pool,
            tags::pool::add_memory_tag,
            tags::pool::remove_memory_tag,
            // Search commands
            commands::search::parse_search_text,
            commands::search::prepare_search_text,
            commands::search::search_memories,
            commands::search::search_by_color_hex,
            commands::search::semantic_search,
            commands::search::find_similar,
            commands::search::extract_text_ocr,
            // Model download commands
            commands::models::ensure_models,
            commands::launch::claim_opening,
            commands::activity::list_running_activity,
            commands::activity::load_activity_history,
            commands::activity::save_activity_history,
            commands::models::get_model_status,
            commands::models::get_model_download_state,
            commands::models::force_redownload_models,
            commands::models::cancel_model_download,
            // Settings commands
            commands::ui_preferences::get_ui_preferences,
            commands::ui_preferences::initialize_ui_preferences,
            commands::ui_preferences::save_ui_preference,
            commands::settings::get_enrichment_settings,
            commands::settings::save_enrichment_settings,
            commands::settings::clear_openrouter_api_key,
            commands::settings::list_cloud_models,
            commands::settings::cloud_library_offer,
            commands::settings::analyse_existing_library,
            commands::settings::stop_library_analysis,
            commands::enrichment::remove_cloud_description,
            commands::enrichment::cloud_description,
            commands::enrichment::cloud_videos_awaiting_frames,
            commands::enrichment::save_cloud_video_frames,
            commands::enrichment::fail_cloud_video_frames,
            commands::memories::set_memory_pinned,
            commands::links::create_link_memory,
            commands::links::get_link_memory,
            commands::links::update_link_memory,
            commands::links::request_link_capture,
            commands::links::get_link_fetching_enabled,
            commands::links::set_link_fetching_enabled,
            commands::links::set_link_capture_context,
            commands::links::protected_link_capabilities,
            commands::links::capture_protected_link,
            commands::spaces::dashboard::set_space_dashboard_visibility,
            commands::spaces::dashboard::list_dashboard_hidden_memory_ids,
            commands::memories::dates::set_memory_date,
            commands::trash::trash_memories,
            commands::trash::restore_memories,
            commands::trash::delete_memories_permanently,
            commands::trash::empty_trash,
            commands::trash::list_trash,
            commands::trash::trash_count,
            commands::memories::drafts::create_note_from_draft,
            // Update commands
            commands::updates::update_bundle_type,
            commands::updates::newer_manual_release,
            // Space commands
            commands::spaces::vault_commands::lock_space,
            commands::spaces::session_commands::unlock_space,
            commands::spaces::session_commands::verify_locked_password,
            commands::spaces::session_commands::session_media_url,
            commands::spaces::session_commands::session_save_copy,
            commands::spaces::session_commands::session_save_export,
            commands::spaces::session_commands::session_relock_space,
            commands::spaces::session_commands::session_relock_all,
            commands::spaces::session_commands::session_unlocked_spaces,
            commands::spaces::session_commands::session_space_view,
            commands::spaces::vault_commands::session_patch_space_profile,
            commands::spaces::protected_automatic::session_open_automatic_space,
            commands::spaces::protected_automatic::session_automatic_space_review,
            commands::spaces::protected_automatic::session_keep_automatic_member,
            commands::spaces::protected_automatic::session_preview_space_query,
            commands::spaces::protected_automatic::session_save_space_query,
            commands::spaces::session_commands::session_search,
            commands::spaces::session_commands::session_memory_detail,
            commands::spaces::vault_commands::resolve_locked_spaces_by_password,
            commands::spaces::vault_commands::add_memories_to_locked_space,
            commands::spaces::vault_commands::session_collect_garbage,
            commands::spaces::vault_commands::session_upload_begin,
            commands::spaces::vault_commands::session_upload_document,
            commands::spaces::vault_commands::session_upload_chunk,
            commands::spaces::vault_commands::session_upload_finish,
            commands::spaces::vault_commands::session_upload_cancel,
            commands::spaces::vault_commands::session_create_memory,
            commands::spaces::vault_commands::session_save_memory,
            commands::spaces::vault_commands::session_patch_memory,
            commands::spaces::vault_commands::session_upload_path,
            commands::spaces::vault_commands::session_trash_memories,
            commands::spaces::vault_commands::session_restore_memories,
            commands::spaces::vault_commands::session_delete_trashed,
            commands::spaces::session_commands::session_trash_list,
            commands::spaces::vault_commands::session_set_poster,
            commands::spaces::vault_commands::session_move_in,
            commands::spaces::vault_commands::session_move_out,
            commands::spaces::vault_commands::session_move_to_locked_space,
            commands::spaces::vault_commands::session_remove_protection,
            commands::spaces::vault_commands::pending_removals,
            commands::spaces::vault_commands::restoring_attachments,
            commands::spaces::vault_commands::resume_removal,
            commands::spaces::vault_commands::session_delete_protected_space,
            commands::spaces::vault_commands::session_delete_preview,
            commands::spaces::vault_commands::deleted_space_survivors,
            commands::spaces::vault_commands::recover_deleted_space,
            commands::spaces::vault_commands::session_move_to_space,
            // Sync commands
            commands::conflicts::list_sync_conflicts,
            commands::conflicts::preview_sync_conflict,
            commands::conflicts::resolve_sync_conflict,
            commands::sync::generate_seed_phrase,
            commands::sync::initialize_device,
            commands::sync::has_device_identity,
            commands::sync::sync_secrets_status,
            commands::sync::recover_sync_secrets,
            commands::sync::get_device_info,
            commands::sync::get_linked_devices,
            commands::sync::remove_device,
            commands::sync::start_sync,
            commands::sync::stop_sync,
            commands::sync::get_sync_status,
            commands::sync::get_sync_relay,
            commands::sync::set_sync_relay,
            commands::sync::trigger_sync,
            commands::network::get_network_state,
            commands::network::set_only_on_wifi,
            commands::network::use_mobile_data_once,
            commands::network::acquire_transfer,
            commands::network::release_transfer,
            commands::sync::get_removed_devices,
            commands::sync::allow_removed_device,
            commands::sync::phrase_join_pending,
            commands::sync::get_inviting_device,
            commands::sync::finish_phrase_join,
            commands::sync::list_sync_snapshots,
            commands::sync::delete_sync_snapshots,
            commands::sync::restore_sync_snapshot,
            commands::sync::sync_without_safety_copy,
            commands::sync::forget_unpaired_identity,
            commands::sync::list_duplicates,
            commands::sync::merge_duplicate_memories,
            commands::sync::merge_duplicate_spaces,
            commands::sync::finish_duplicate_review,
            commands::pairing::has_account_key,
            commands::pairing::unlock_account_key,
            commands::pairing::create_pairing_invite,
            commands::pairing::cancel_pairing_invite,
            commands::pairing::answer_pairing_request,
            commands::pairing::join_with_pairing_code,
            commands::clipboard::copy_sensitive,
            // Audio recording commands
            #[cfg(voice_recording)]
            audio::commands::list_audio_input_devices,
            #[cfg(voice_recording)]
            audio::commands::start_voice_recording,
            #[cfg(voice_recording)]
            audio::commands::pause_voice_recording,
            #[cfg(voice_recording)]
            audio::commands::resume_voice_recording,
            #[cfg(voice_recording)]
            audio::commands::stop_voice_recording,
            #[cfg(voice_recording)]
            audio::commands::cancel_voice_recording,
            #[cfg(not(voice_recording))]
            audio::stub::list_audio_input_devices,
            #[cfg(not(voice_recording))]
            audio::stub::start_voice_recording,
            #[cfg(not(voice_recording))]
            audio::stub::pause_voice_recording,
            #[cfg(not(voice_recording))]
            audio::stub::resume_voice_recording,
            #[cfg(not(voice_recording))]
            audio::stub::stop_voice_recording,
            #[cfg(not(voice_recording))]
            audio::stub::cancel_voice_recording,
            // Scheduler commands
            scheduler::commands::upsert_memory_schedule,
            scheduler::commands::delete_memory_schedule,
            scheduler::commands::set_schedule_enabled,
            scheduler::commands::list_memory_schedules,
            scheduler::commands::list_occurrences_in_range,
            scheduler::commands::trigger_todo_reset,
            counters::set_counter_kind,
            counters::set_counter_continue_as_since,
            counters::convert_due_counters_now,
            // Todo commands
            todos::sync_memory_tasks,
        ])
        .build(context)
        .expect("error while building tauri application");
    app.run(|handle, event| {
        #[cfg(target_os = "linux")]
        if matches!(&event, tauri::RunEvent::Exit) {
            links::linux::stop();
        }
        #[cfg(feature = "macos-fixture")]
        macos_fixture::follow_app_lifecycle(handle, event);
        #[cfg(not(feature = "macos-fixture"))]
        sync::foreground::follow_app_lifecycle(handle, event);
    });
}

#[cfg(all(test, desktop))]
mod updater_configuration_tests {
    use super::updater_enabled;
    use serde_json::json;

    #[test]
    fn missing_updater_configuration_keeps_plugin_validation() {
        assert!(updater_enabled(&tauri::Config::default()));
    }

    #[test]
    fn empty_endpoint_preview_needs_no_signing_key_or_plugin() {
        let mut config = tauri::Config::default();
        config
            .plugins
            .0
            .insert("updater".into(), json!({"endpoints": []}));
        assert!(!updater_enabled(&config));
    }

    #[test]
    fn release_endpoints_keep_the_updater_enabled() {
        let mut config = tauri::Config::default();
        config.plugins.0.insert(
            "updater".into(),
            json!({
                "endpoints": ["https://nostuva.com/releases/latest.json"],
                "pubkey": "public-release-key",
                "requireSignedVersion": true
            }),
        );
        assert!(updater_enabled(&config));
    }

    fn remote_release(version: &str) -> tauri_plugin_updater::RemoteRelease {
        let url = format!("https://github.com/nostuva/nostuva/releases/download/v{version}/nostuva_{version}_amd64.AppImage");
        serde_json::from_value(json!({
            "version": version,
            "platforms": {"linux-x86_64": {"url": url, "signature": "signature"}}
        }))
        .expect("a latest.json release")
    }

    #[test]
    fn the_updater_offers_each_dated_release_over_the_one_before() {
        let releases = [
            "2026.12.4",
            "2026.12.701",
            "2026.12.702",
            "2026.12.1501",
            "2026.12.3199",
            "2027.1.101",
            "2027.11.3099",
            "2027.12.101",
        ];
        for pair in releases.windows(2) {
            let (older, newer) = (remote_release(pair[0]).version, remote_release(pair[1]).version);
            assert!(newer > older, "{newer} must update {older}");
            assert!(!(older > newer), "{older} must not update {newer}");
        }
    }

    #[test]
    fn tauri_reads_the_explicit_android_version_code() {
        let text = include_str!("../tauri.conf.json");
        let config: tauri::Config = serde_json::from_str(text).expect("tauri.conf.json");
        let raw: serde_json::Value = serde_json::from_str(text).expect("tauri.conf.json");
        let written = raw["bundle"]["android"]["versionCode"].as_u64().expect("an explicit versionCode");
        assert_eq!(config.bundle.android.version_code.map(u64::from), Some(written));
    }

    #[test]
    fn malformed_endpoints_do_not_bypass_plugin_validation() {
        for endpoints in [
            json!(null),
            json!("https://nostuva.com/releases/latest.json"),
        ] {
            let mut config = tauri::Config::default();
            config
                .plugins
                .0
                .insert("updater".into(), json!({"endpoints": endpoints}));
            assert!(updater_enabled(&config));
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod library_identity_tests {
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    use std::{fs, path::PathBuf, process::Command};
    use tauri::Manager;

    #[test]
    fn fresh_install_creates_its_own_library() {
        const CHILD: &str = "NOSTUVA_LIBRARY_IDENTITY_TEST_CONFIG";
        const OLD_IDENTIFIER: &str = "com.nokozu.app";
        const OLD_LIBRARY: &[u8] = b"old library sentinel; opening this as SQLite must fail";
        if let Some(config_home) = std::env::var_os(CHILD) {
            let config_home = PathBuf::from(config_home);
            let mut context = tauri::test::mock_context(tauri::test::noop_assets());
            *context.config_mut() =
                serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
            let app = tauri::test::mock_builder()
                .plugin(
                    tauri_plugin_sql::Builder::default()
                        .add_migrations(
                            "sqlite:memories.db",
                            crate::migrations::plugin_migrations(),
                        )
                        .build(),
                )
                .build(context)
                .unwrap();
            let new_dir = config_home.join("com.nostuva.app");
            assert_eq!(app.path().app_config_dir().unwrap(), new_dir);
            tauri::async_runtime::block_on(async {
                let pool = SqlitePoolOptions::new()
                    .connect_with(
                        SqliteConnectOptions::new()
                            .filename(new_dir.join("memories.db"))
                            .read_only(true),
                    )
                    .await
                    .unwrap();
                let count: i64 = sqlx::query_scalar("SELECT count(*) FROM memories")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
                assert_eq!(count, 0);
            });
            return;
        }

        let home = tempfile::tempdir().unwrap();
        let config_home = home.path().join("config");
        let old_dir = config_home.join(OLD_IDENTIFIER);
        let old_db = old_dir.join("memories.db");
        fs::create_dir_all(&old_dir).unwrap();
        fs::write(&old_db, OLD_LIBRARY).unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "library_identity_tests::fresh_install_creates_its_own_library",
            ])
            .env(CHILD, &config_home)
            .env("HOME", home.path())
            .env("XDG_CONFIG_HOME", &config_home)
            .env("XDG_DATA_HOME", home.path().join("data"))
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed; 0 failed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr),
        );
        assert_eq!(fs::read(&old_db).unwrap(), OLD_LIBRARY);
        assert_eq!(fs::read_dir(&old_dir).unwrap().count(), 1);
    }
}
