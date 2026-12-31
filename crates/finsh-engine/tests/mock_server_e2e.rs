//! Real end-to-end HTTP integration tests against `finsh-mock`.
#![cfg(not(target_arch = "wasm32"))]

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use finsh_api::HttpJellyfinClient;

    static TEMP_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(prefix: &str) -> Self {
            let seq = TEMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("{prefix}-{}-{seq}", std::process::id()));
            if path.exists() {
                drop(std::fs::remove_dir_all(&path));
            }
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            drop(std::fs::remove_dir_all(&self.0));
        }
    }
    use finsh_core::{
        ClientIdentity, DeviceProfile, ItemId, LibraryQuery, LibrarySort, MediaKind, PlayMethod,
        PlaybackReport, PlaybackRequest, ServerProfile, SortOrder, SubtitleSelection,
    };
    use finsh_engine::Engine;
    use finsh_mock::{MockConfig, MockJellyfinServer};
    use finsh_player::MockPlayer;
    use finsh_store::SqliteStore;
    use finsh_vault::MemoryVault;

    type TestEngine = Engine<HttpJellyfinClient, SqliteStore, MemoryVault, MockPlayer>;

    fn spawn_and_sign_in() -> (MockJellyfinServer, TestEngine) {
        let mock = MockJellyfinServer::spawn(MockConfig {
            bind_addr: "127.0.0.1:0".to_owned(),
            latency_ms: 0,
            quick_connect_auto_approve_polls: 2,
        })
        .expect("spawn mock server");

        let server = ServerProfile::new("mock", "Mock", mock.base_url()).expect("valid url");
        let mut engine = Engine::new(
            HttpJellyfinClient::new(ClientIdentity {
                client: "Finsh".to_owned(),
                device: "Test".to_owned(),
                device_id: "test-e2e".to_owned(),
                version: "0.1.0".to_owned(),
            }),
            SqliteStore::open_in_memory().expect("sqlite"),
            MemoryVault::new(),
            MockPlayer::new(),
        );

        let info = engine.probe_server(&server).expect("probe server");
        assert_eq!(info.name, "Finsh Mock Server");
        assert!(info.quick_connect_enabled);

        let qc = engine
            .initiate_quick_connect(&server)
            .expect("initiate quick connect");
        assert!(!qc.authenticated);
        assert!(
            !engine
                .poll_quick_connect(&server, &qc.secret)
                .expect("poll 1")
                .authenticated
        );
        assert!(
            engine
                .poll_quick_connect(&server, &qc.secret)
                .expect("poll 2")
                .authenticated
        );

        let session = engine
            .complete_quick_connect(server, &qc.secret)
            .expect("complete qc");
        assert_eq!(session.username, "QuickConnectUser");

        (mock, engine)
    }

    #[test]
    fn e2e_browse_cast_scores_seasons_search_and_png_artwork() {
        let (_mock, mut engine) = spawn_and_sign_in();

        let hub = engine.load_home_hub(12).expect("home hub");
        assert_eq!(hub.libraries.len(), 4);
        assert_eq!(hub.latest_by_library.len(), 4);
        assert_ne!(hub.continue_watching.len(), 0);
        assert_ne!(hub.next_up.len(), 0);
        assert_ne!(hub.recently_added.len(), 0);

        let detail = engine
            .get_item_detail(&ItemId("mov-blade-runner-2049".to_owned()))
            .expect("item detail");
        assert_eq!(detail.item.title, "Blade Runner 2049");
        assert_eq!(detail.critic_rating, Some(88));
        assert_eq!(
            detail.provider_ids.get("Imdb").map(String::as_str),
            Some("tt1856101")
        );
        assert_ne!(detail.studios.len(), 0);
        assert!(detail.people.iter().any(|p| p.name == "Ryan Gosling"));
        assert_ne!(detail.audio_tracks.len(), 0);
        assert_ne!(detail.subtitle_tracks.len(), 0);
        assert_ne!(detail.chapters.len(), 0);

        let seasons = engine
            .get_seasons(&ItemId("ser-severance".to_owned()))
            .expect("seasons");
        assert_eq!(seasons.len(), 1);
        let episodes = engine
            .get_episodes(&ItemId("ser-severance".to_owned()), Some(&seasons[0].id))
            .expect("episodes");
        assert_eq!(episodes.len(), 3);
        assert_eq!(episodes[0].season_number, Some(1));
        assert_eq!(episodes[0].episode_number, Some(1));
        assert_eq!(
            episodes[0].series_id.as_ref().map(|s| s.0.as_str()),
            Some("ser-severance")
        );
        assert!(episodes[0].overview.is_some());

        let search_page = engine
            .query_items(&LibraryQuery {
                parent_id: None,
                search_term: Some("frieren".to_owned()),
                include_item_types: vec![MediaKind::Series],
                genres: vec!["Anime".to_owned()],
                is_played: Some(false),
                is_favorite: None,
                sort_by: LibrarySort::CommunityRating,
                sort_order: SortOrder::Descending,
                start_index: 0,
                limit: 10,
            })
            .expect("search");
        assert_eq!(search_page.total_count, 1);
        assert_eq!(search_page.items[0].title, "Frieren: Beyond Journey's End");

        let img_url = engine
            .primary_image_url(
                &ItemId("mov-dune-part-two".to_owned()),
                Some("tag"),
                Some(300),
            )
            .expect("image url");
        let mut resp = ureq::get(&img_url).call().expect("fetch poster png");
        let bytes = resp.body_mut().read_to_vec().expect("read png bytes");
        assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n']));
    }

    #[test]
    fn e2e_playback_negotiation_and_stateful_progress_reporting() {
        let (_mock, mut engine) = spawn_and_sign_in();

        let web_plan = engine
            .resolve_playback(&PlaybackRequest {
                item_id: ItemId("mov-blade-runner-2049".to_owned()),
                device_profile: DeviceProfile::for_platform("web"),
                start_position_ms: 0,
                audio_stream_index: None,
                subtitle_selection: SubtitleSelection::Off,
            })
            .expect("web playback plan");
        assert_ne!(web_plan.play_method, PlayMethod::DirectPlay);
        assert!(web_plan.stream_url.contains("master.m3u8"));
        assert_ne!(web_plan.chapters.len(), 0);

        // Verify HLS master + media playlist (with discontinuity markers for repeated segments)
        let mut hls_resp = ureq::get(&web_plan.stream_url)
            .call()
            .expect("fetch hls master");
        let hls_body = hls_resp.body_mut().read_to_string().expect("hls text");
        assert!(hls_body.starts_with("#EXTM3U"));
        let main_url = web_plan.stream_url.replace("master.m3u8", "main.m3u8");
        let mut main_resp = ureq::get(&main_url).call().expect("fetch hls main");
        let main_body = main_resp.body_mut().read_to_string().expect("main m3u8");
        assert!(main_body.contains("#EXT-X-DISCONTINUITY"));

        let mpv_plan = engine
            .resolve_playback(&PlaybackRequest {
                item_id: ItemId("mov-blade-runner-2049".to_owned()),
                device_profile: DeviceProfile::for_platform("mpv"),
                start_position_ms: 0,
                audio_stream_index: None,
                subtitle_selection: SubtitleSelection::Default,
            })
            .expect("mpv playback plan");
        assert_eq!(mpv_plan.play_method, PlayMethod::DirectPlay);

        // Verify DirectPlay MP4 sends real Content-Length on GET and HEAD (not chunked)
        let head_resp = ureq::head(&mpv_plan.stream_url)
            .call()
            .expect("head direct play mp4");
        let head_len: usize = head_resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        assert!(head_len > 10_000, "HEAD must report real MP4 byte length");

        let full_resp = ureq::get(&mpv_plan.stream_url)
            .call()
            .expect("get direct play mp4");
        assert!(full_resp.headers().get("transfer-encoding").is_none());
        assert_eq!(
            full_resp
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok()),
            Some(head_len.to_string().as_str())
        );
        drop(full_resp);

        // Verify DirectPlay MP4 supports HTTP Range 206 Partial Content
        let range_resp = ureq::get(&mpv_plan.stream_url)
            .header("Range", "bytes=0-63")
            .call()
            .expect("fetch range mp4");
        assert_eq!(range_resp.status().as_u16(), 206);
        drop(range_resp);

        engine
            .report_playback_progress(&PlaybackReport {
                item_id: ItemId("mov-dune-part-two".to_owned()),
                media_source_id: "ms-mov-dune-part-two".to_owned(),
                play_session_id: "ps-dune".to_owned(),
                play_method: PlayMethod::DirectPlay,
                position_ms: 1_800_000,
                is_paused: false,
                audio_stream_index: Some(1),
                subtitle_stream_index: None,
            })
            .expect("report progress");

        let updated_hub = engine.load_home_hub(12).expect("reloaded hub");
        assert!(
            updated_hub
                .continue_watching
                .iter()
                .any(|i| i.id.0 == "mov-dune-part-two" && i.resume_ms == 1_800_000)
        );
    }

    #[test]
    fn e2e_native_engine_restores_session_across_restart() {
        let mock = MockJellyfinServer::spawn(MockConfig {
            bind_addr: "127.0.0.1:0".to_owned(),
            latency_ms: 0,
            quick_connect_auto_approve_polls: 0,
        })
        .expect("spawn mock");
        let temp = TempDir::new("finsh-e2e-restore");
        let dir = temp.path();
        let identity = ClientIdentity {
            client: "Finsh".to_owned(),
            device: "Test".to_owned(),
            device_id: "test-restore".to_owned(),
            version: "0.1.0".to_owned(),
        };
        let server = ServerProfile::new("mock", "Mock", mock.base_url()).expect("valid url");

        {
            let mut engine =
                finsh_engine::NativeEngine::open_native_with_file_key(identity.clone(), dir)
                    .expect("open native");
            assert!(engine.session().is_none());
            engine.sign_in(server, "alice", "pass").expect("sign in");
        }
        {
            let mut restored = finsh_engine::NativeEngine::open_native_with_file_key(identity, dir)
                .expect("reopen native");
            let session = restored.session().expect("session restored on launch");
            assert_eq!(session.username, "alice");
            let restored_server = session.server.clone();
            let hub = restored.load_home_hub(6).expect("hub works after restore");
            assert_eq!(hub.libraries.len(), 4);

            // Multi-profile: sign in a second account, list both, switch back to alice
            let public_users = restored
                .get_public_users(&restored_server)
                .expect("public users");
            assert_eq!(public_users.len(), 3);

            let bob = restored
                .sign_in(restored_server, "bob", "pass")
                .expect("sign in bob");
            assert_eq!(bob.username, "bob");
            let accounts = restored.list_accounts().expect("list accounts");
            assert_eq!(accounts.len(), 2);

            let alice_acc = accounts
                .iter()
                .find(|a| a.username == "alice")
                .expect("alice saved");
            let switched = restored
                .switch_account(&alice_acc.server.id, &alice_acc.user_id)
                .expect("switch to alice");
            assert_eq!(switched.username, "alice");

            // Daily-driver actions: played, favorite, similar, person items, media segments
            restored
                .set_favorite(
                    &ItemId("mov-dune-part-two".to_owned()),
                    finsh_core::FavoriteMark::Favorite,
                )
                .expect("set favorite");
            let dune = restored
                .get_item_detail(&ItemId("mov-dune-part-two".to_owned()))
                .expect("dune detail");
            assert!(dune.item.is_favorite);

            let similar = restored
                .get_similar_items(&ItemId("mov-dune-part-two".to_owned()), 5)
                .expect("similar items");
            assert_ne!(similar.len(), 0);

            let by_denis = restored
                .get_person_items(&ItemId("p-villeneuve".to_owned()), 10)
                .expect("person items");
            assert_eq!(by_denis.len(), 3);

            let segments = restored
                .get_media_segments(&ItemId("ep-severance-s1e2".to_owned()))
                .expect("media segments");
            assert_eq!(segments.len(), 2);
            assert_eq!(segments[0].kind, finsh_core::MediaSegmentKind::Intro);

            // Seerr integration against mock server
            restored
                .configure_seerr(mock.base_url(), "mock-key")
                .expect("configure seerr");
            let discover = restored
                .seerr_discover(finsh_engine::SeerrDiscoverKind::Trending, 1)
                .expect("seerr discover");
            assert_eq!(discover.len(), 2);
            let req = restored
                .seerr_request(finsh_core::SeerrMediaType::Movie, 912_649, &[])
                .expect("seerr request");
            assert_eq!(req.tmdb_id, 912_649);
        }
    }

    #[test]
    fn e2e_encrypted_vault_persists_seerr_and_ratings_across_restart() {
        let mock = MockJellyfinServer::spawn(MockConfig {
            bind_addr: "127.0.0.1:0".to_owned(),
            latency_ms: 0,
            quick_connect_auto_approve_polls: 0,
        })
        .expect("spawn mock");
        let temp = TempDir::new("finsh-e2e-vault");
        let dir = temp.path();
        let identity = ClientIdentity {
            client: "Finsh".to_owned(),
            device: "Test".to_owned(),
            device_id: "test-vault".to_owned(),
            version: "0.1.0".to_owned(),
        };

        {
            let mut engine =
                finsh_engine::NativeEngine::open_native_with_file_key(identity.clone(), dir)
                    .expect("open native");
            let placeholder =
                ServerProfile::new("active", "Server", mock.base_url()).expect("valid url");
            let alice_session = engine
                .sign_in(placeholder.clone(), "alice", "pass")
                .expect("sign in alice");
            // Server ID and name must be resolved from /System/Info/Public, not "active"
            assert_ne!(alice_session.server.id.0, "active");
            assert_eq!(alice_session.server.name, "Finsh Mock Server");

            let accounts = engine.list_accounts().expect("list accounts");
            assert_eq!(accounts.len(), 1);
            assert_eq!(accounts[0].avatar_tag.as_deref(), Some("avatar-alice"));

            engine
                .seerr_auth_plex(mock.base_url(), "plex-oauth-token-123")
                .expect("seerr plex auth");
            engine.configure_ratings(
                Some("tvdb-secret-key".to_owned()),
                Some("mdblist-secret-key".to_owned()),
            );

            let status = engine.seerr_status();
            assert!(status.configured);
            assert_eq!(status.display_name.as_deref(), Some("Alice"));
            assert_eq!(
                engine.ratings_status(),
                finsh_core::RatingsStatus {
                    tvdb: true,
                    mdblist: true
                }
            );

            let seasons = engine.seerr_tv_seasons(139_912).expect("tv seasons");
            assert_eq!(seasons.len(), 2);
            assert_eq!(seasons[0].season_number, 1);

            let reqs = engine.seerr_list_requests(10).expect("list requests");
            assert_eq!(reqs.len(), 1);
            assert_eq!(reqs[0].title.as_deref(), Some("Project Hail Mary"));
            assert!(reqs[0].poster_url.is_some());

            // Sign in as Bob: must NOT inherit Alice's Seerr or ratings credentials
            let _bob = engine
                .sign_in(placeholder, "bob", "pass")
                .expect("sign in bob");
            assert!(!engine.seerr_status().configured);
            assert_eq!(
                engine.ratings_status(),
                finsh_core::RatingsStatus {
                    tvdb: false,
                    mdblist: false
                }
            );

            // Switch back to Alice: must restore Alice's Seerr + ratings
            engine
                .switch_account(&alice_session.server.id, &alice_session.user_id)
                .expect("switch back to alice");
            assert!(engine.seerr_status().configured);
            assert!(engine.ratings_status().tvdb);
        }

        // Verify vault.enc is XChaCha20-Poly1305 ciphertext (no plaintext secrets on disk)
        let raw_vault = std::fs::read(dir.join("vault.enc")).expect("read vault.enc");
        assert!(raw_vault.starts_with(b"FNSH1"));
        let raw_lossy = String::from_utf8_lossy(&raw_vault);
        assert!(!raw_lossy.contains("plex-oauth-token-123"));
        assert!(!raw_lossy.contains("tvdb-secret-key"));
        assert!(!raw_lossy.contains("mdblist-secret-key"));

        // Reopen NativeEngine and confirm Alice's Seerr session cookie survived restart
        {
            let mut restarted =
                finsh_engine::NativeEngine::open_native_with_file_key(identity, dir)
                    .expect("reopen native engine for seerr restore");
            assert!(restarted.seerr_status().configured);
            let discover = restarted
                .seerr_discover(finsh_engine::SeerrDiscoverKind::Movies, 1)
                .expect("restored seerr discover");
            assert_eq!(discover.len(), 2);

            restarted.seerr_sign_out().expect("seerr sign out");
            assert!(!restarted.seerr_status().configured);
        }
    }

    #[test]
    fn e2e_favorites_trickplay_and_linux_subtitle_remux() {
        let (_mock, engine) = spawn_and_sign_in();

        let detail = engine
            .get_item_detail(&ItemId("mov-dune-part-two".to_owned()))
            .expect("item detail");
        let tp = detail.trickplay.expect("trickplay metadata");
        assert_eq!(tp.width, 320);
        assert_eq!(tp.tile_width, 5);
        assert!(
            engine
                .subtitle_url(
                    &ItemId("mov-dune-part-two".to_owned()),
                    "ms-mov-dune-part-two",
                    2,
                    "vtt",
                )
                .expect("subtitle url")
                .contains("api_key=")
        );
        assert!(
            engine
                .trickplay_tile_url(
                    &ItemId("mov-dune-part-two".to_owned()),
                    Some("ms-mov-dune-part-two"),
                    320,
                    0,
                )
                .expect("trickplay url")
                .contains("api_key=")
        );

        // Favorites across all libraries (parent_id: None) + live toggle updates total_count
        let favs = engine
            .query_items(&LibraryQuery {
                is_favorite: Some(true),
                ..LibraryQuery::default()
            })
            .expect("favorites query");
        assert_eq!(favs.total_count, 2);
        assert_eq!(favs.items.len(), 2);

        engine
            .set_favorite(
                &ItemId("mov-dune-part-two".to_owned()),
                finsh_core::FavoriteMark::Favorite,
            )
            .expect("favorite dune");
        let favs_after = engine
            .query_items(&LibraryQuery {
                is_favorite: Some(true),
                ..LibraryQuery::default()
            })
            .expect("favorites query after toggle");
        assert_eq!(favs_after.total_count, 3);

        // Linux profile avoids DirectPlay when embedded subtitles exist (remuxes to HLS DirectStream)
        let linux_plan = engine
            .resolve_playback(&PlaybackRequest {
                item_id: ItemId("mov-arrival".to_owned()),
                device_profile: DeviceProfile::for_linux(finsh_core::LinuxGStreamerCaps {
                    qtdemux: true,
                    matroskademux: true,
                    hevc: true,
                    flac: true,
                    ..Default::default()
                }),
                start_position_ms: 0,
                audio_stream_index: None,
                subtitle_selection: SubtitleSelection::Off,
            })
            .expect("linux playback plan");
        assert_eq!(linux_plan.play_method, PlayMethod::DirectStream);

        // Explicit bitrate cap triggers transcode with VideoBitrate query parameter
        let mut capped_profile = DeviceProfile::baseline("Finsh Test");
        capped_profile.max_bitrate_bps = Some(6_000_000);
        let capped_plan = engine
            .resolve_playback(&PlaybackRequest {
                item_id: ItemId("mov-arrival".to_owned()),
                device_profile: capped_profile,
                start_position_ms: 0,
                audio_stream_index: None,
                subtitle_selection: SubtitleSelection::Off,
            })
            .expect("bitrate-capped playback plan");
        assert_eq!(capped_plan.play_method, PlayMethod::Transcode);
        assert!(capped_plan.stream_url.contains("VideoBitrate=6000000"));
    }

    #[test]
    fn e2e_admin_dashboard_logs_users_and_devices() {
        let (_mock, engine) = spawn_and_sign_in();

        // Admin dashboard auto-discovery & actions
        let dash = engine.load_admin_dashboard(10).expect("admin dashboard");
        assert!(dash.capabilities.is_admin);
        assert_eq!(dash.capabilities.plugin_pages.len(), 2);
        assert_eq!(dash.sessions.len(), 2);
        assert_eq!(dash.tasks.len(), 3);
        assert_eq!(dash.libraries.len(), 4);
        assert_eq!(dash.plugins.len(), 2);
        engine
            .admin_start_task("task-scan-library")
            .expect("start task");
        engine
            .admin_stop_task("task-intro-skipper")
            .expect("stop task");
        engine.admin_refresh_libraries().expect("refresh libraries");
        engine
            .admin_stop_session("sess-living-room")
            .expect("stop session");
        engine
            .admin_send_message("sess-living-room", "Server", "Maintenance soon")
            .expect("send message");
        let logs = engine.admin_logs().expect("admin logs");
        assert_eq!(logs.len(), 1);
        let log_body = engine
            .admin_log_content(&logs[0].name)
            .expect("admin log content");
        assert!(log_body.contains("Finsh Mock Server started"));
        let users = engine.admin_users().expect("admin users");
        assert_eq!(users.len(), 3);
        let created = engine
            .admin_create_user("Charlie", "secret123")
            .expect("create user");
        assert_eq!(created.name, "Charlie");
        assert!(!created.is_admin);
        engine
            .admin_update_user_policy(
                &finsh_core::UserId(created.id.clone()),
                finsh_core::AdminUserPolicyUpdate {
                    is_admin: true,
                    is_disabled: false,
                },
            )
            .expect("promote user");
        let after_create = engine.admin_users().expect("users after create");
        assert_eq!(after_create.len(), 4);
        assert!(
            after_create
                .iter()
                .any(|u| u.id == created.id && u.is_admin)
        );
        engine
            .admin_reset_user_password(&finsh_core::UserId(created.id.clone()), "newpass456")
            .expect("reset password");
        engine
            .admin_delete_user(&finsh_core::UserId(created.id))
            .expect("delete user");
        assert_eq!(engine.admin_users().expect("users after delete").len(), 3);
        engine.admin_restart_server().expect("restart server");
        engine.admin_shutdown_server().expect("shutdown server");
        let devices = engine.admin_devices().expect("admin devices");
        assert_eq!(devices.len(), 2);
        engine
            .admin_delete_device("dev-pixel")
            .expect("delete device");
        engine
            .admin_refresh_item(&ItemId("mov-dune-part-two".to_owned()))
            .expect("refresh item metadata");

        // Collections & Playlists browse + create + add items
        let collections = engine
            .query_items(&LibraryQuery {
                include_item_types: vec![MediaKind::BoxSet],
                ..LibraryQuery::default()
            })
            .expect("query box sets");
        assert_eq!(collections.total_count, 1);
        let col_items = engine
            .query_items(&LibraryQuery {
                parent_id: Some(collections.items[0].id.clone()),
                ..LibraryQuery::default()
            })
            .expect("query box set members");
        assert_eq!(col_items.total_count, 3);

        let pl_id = engine
            .create_playlist("Night Watch", &[ItemId("mov-arrival".to_owned())])
            .expect("create playlist");
        engine
            .add_to_playlist(&pl_id, &[ItemId("mov-dune-part-two".to_owned())])
            .expect("add to playlist");
        let pl_items = engine
            .query_items(&LibraryQuery {
                parent_id: Some(pl_id),
                ..LibraryQuery::default()
            })
            .expect("query playlist members");
        assert_eq!(pl_items.total_count, 2);
    }

    #[test]
    fn e2e_local_cache_persists_home_detail_fts5_and_images_across_restart() {
        let mock = MockJellyfinServer::spawn(MockConfig {
            bind_addr: "127.0.0.1:0".to_owned(),
            latency_ms: 0,
            quick_connect_auto_approve_polls: 0,
        })
        .expect("spawn mock server");
        let dir = TempDir::new("finsh-e2e-cache");
        let identity = ClientIdentity {
            client: "Finsh".to_owned(),
            device: "Test".to_owned(),
            device_id: "finsh-e2e-cache".to_owned(),
            version: "0.1.0".to_owned(),
        };
        let server = ServerProfile::new("mock-cache", "Mock", mock.base_url()).expect("valid url");

        {
            let mut engine =
                finsh_engine::NativeEngine::open_native_with_file_key(identity.clone(), dir.path())
                    .expect("open native engine");
            let session = engine.sign_in(server, "alice", "pass").expect("sign in");
            let hub = engine.load_home_hub(10).expect("load home hub");
            assert_ne!(hub.libraries.len(), 0);

            let detail = engine
                .get_item_detail(&ItemId("mov-dune-part-two".to_owned()))
                .expect("detail");
            engine
                .save_item_detail_cache(&session.server.id, &session.user_id, &detail)
                .expect("save detail cache");

            let img_url = engine
                .primary_image_url(
                    &detail.item.id,
                    detail.item.primary_image_tag.as_deref(),
                    Some(240),
                )
                .expect("image url");
            let (bytes, ext) = engine
                .clone_http_client()
                .fetch_image_bytes(&img_url)
                .expect("fetch image bytes");
            assert_ne!(bytes.len(), 0);
            let uri = engine
                .save_image_bytes("e2e:dune:primary", ext, &bytes)
                .expect("save image")
                .expect("file uri");
            assert!(uri.starts_with("file://"));
        }

        // Reopen engine on the same directory and read everything from SQLite/disk with zero HTTP.
        let mut reopened =
            finsh_engine::NativeEngine::open_native_with_file_key(identity, dir.path())
                .expect("reopen native engine");
        assert!(reopened.session().is_some());

        let cached_hub = reopened
            .load_cached_home_hub()
            .expect("load cached hub")
            .expect("hub cached");
        assert_ne!(cached_hub.libraries.len(), 0);
        assert_ne!(cached_hub.latest_by_library.len(), 0);

        let cached_detail = reopened
            .load_cached_item_detail(&ItemId("mov-dune-part-two".to_owned()))
            .expect("load cached detail")
            .expect("detail cached");
        assert_eq!(cached_detail.item.title, "Dune: Part Two");

        let hits = reopened
            .search_cached_items("Dune", 10)
            .expect("fts5 search");
        assert!(
            hits.iter()
                .any(|i| i.id == ItemId("mov-dune-part-two".to_owned()))
        );

        let cached_img = reopened
            .lookup_image_uri("e2e:dune:primary")
            .expect("lookup image")
            .expect("image cached on disk");
        assert!(cached_img.starts_with("file://"));

        let stats = reopened.cache_stats().expect("cache stats");
        assert!(stats.item_count >= 1);
        assert!(stats.detail_count >= 1);
        assert_eq!(stats.image_count, 1);
        assert!(stats.image_bytes > 0);

        reopened.clear_cache().expect("clear cache");
        let after = reopened.cache_stats().expect("stats after clear");
        assert_eq!(after.item_count, 0);
        assert_eq!(after.image_count, 0);
        assert!(reopened.session().is_some());
    }
}
