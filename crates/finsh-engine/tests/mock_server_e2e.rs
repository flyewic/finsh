//! Real end-to-end HTTP integration tests against `finsh-mock`.
#![cfg(not(target_arch = "wasm32"))]

#[cfg(test)]
mod tests {
    use finsh_api::HttpJellyfinClient;
    use finsh_core::{
        ClientIdentity, DeviceProfile, ItemId, LibraryQuery, LibrarySort, PlayMethod,
        PlaybackReport, PlaybackRequest, ServerProfile, SortOrder,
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
        assert_ne!(hub.continue_watching.len(), 0);
        assert_ne!(hub.next_up.len(), 0);
        assert_ne!(hub.recently_added.len(), 0);

        let detail = engine
            .get_item_detail(&ItemId("mov-blade-runner-2049".to_owned()))
            .expect("item detail");
        assert_eq!(detail.item.title, "Blade Runner 2049");
        assert_eq!(detail.critic_rating, Some(88));
        assert_ne!(detail.studios.len(), 0);
        assert!(detail.people.iter().any(|p| p.name == "Ryan Gosling"));
        assert_ne!(detail.audio_tracks.len(), 0);
        assert_ne!(detail.subtitle_tracks.len(), 0);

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

        let search_page = engine
            .query_items(&LibraryQuery {
                parent_id: None,
                search_term: Some("frieren".to_owned()),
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
                subtitle_stream_index: None,
            })
            .expect("web playback plan");
        assert_ne!(web_plan.play_method, PlayMethod::DirectPlay);
        assert!(web_plan.stream_url.contains("master.m3u8"));

        let mpv_plan = engine
            .resolve_playback(&PlaybackRequest {
                item_id: ItemId("mov-blade-runner-2049".to_owned()),
                device_profile: DeviceProfile::for_platform("mpv"),
                start_position_ms: 0,
                audio_stream_index: None,
                subtitle_stream_index: None,
            })
            .expect("mpv playback plan");
        assert_eq!(mpv_plan.play_method, PlayMethod::DirectPlay);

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
}
