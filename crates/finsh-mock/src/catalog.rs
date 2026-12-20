//! Rich realistic Jellyfin fixture catalog (libraries, movies, shows, anime, music, cast, scores, tracks).

use std::collections::BTreeMap;

use finsh_core::ms_to_ticks;
use serde::Serialize;

/// Complete mutable mock server state served over Jellyfin HTTP endpoints.
#[derive(Debug, Clone)]
pub(crate) struct MockCatalog {
    pub(crate) libraries: Vec<MockLibrary>,
    pub(crate) items: Vec<MockItem>,
    pub(crate) collection_members: BTreeMap<String, Vec<String>>,
    pub(crate) quick_connect: BTreeMap<String, MockQuickConnect>,
    pub(crate) next_qc_seq: u32,
    pub(crate) next_playlist_seq: u32,
    pub(crate) admin_users: Vec<MockAdminUser>,
    pub(crate) next_user_seq: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct MockAdminUser {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) is_admin: bool,
    pub(crate) is_disabled: bool,
    pub(crate) last_activity_date: Option<String>,
    pub(crate) primary_image_tag: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct MockQuickConnect {
    pub(crate) secret: String,
    pub(crate) code: String,
    pub(crate) polls: u32,
    pub(crate) authenticated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MockLibrary {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(rename = "Type")]
    pub(crate) item_type: String,
    pub(crate) collection_type: String,
    pub(crate) image_tags: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MockPerson {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) role: Option<String>,
    #[serde(rename = "Type")]
    pub(crate) person_type: String,
    pub(crate) primary_image_tag: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MockStudio {
    pub(crate) name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MockStream {
    pub(crate) index: u32,
    #[serde(rename = "Type")]
    pub(crate) stream_type: String,
    pub(crate) display_title: String,
    pub(crate) language: Option<String>,
    pub(crate) codec: String,
    pub(crate) is_default: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MockChapter {
    pub(crate) name: String,
    pub(crate) start_position_ticks: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MockUserData {
    pub(crate) playback_position_ticks: u64,
    pub(crate) played: bool,
    pub(crate) is_favorite: bool,
    pub(crate) unplayed_item_count: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MockItem {
    pub(crate) id: String,
    #[serde(skip_serializing)]
    pub(crate) parent_library_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) series_id: Option<String>,
    #[serde(skip_serializing)]
    pub(crate) season_id: Option<String>,
    #[serde(skip_serializing)]
    pub(crate) container: String,
    #[serde(skip_serializing)]
    pub(crate) date_created_order: u32,
    pub(crate) name: String,
    #[serde(rename = "Type")]
    pub(crate) item_type: String,
    pub(crate) series_name: Option<String>,
    pub(crate) parent_index_number: Option<u32>,
    pub(crate) index_number: Option<u32>,
    pub(crate) production_year: Option<u16>,
    pub(crate) run_time_ticks: Option<u64>,
    pub(crate) overview: Option<String>,
    pub(crate) taglines: Vec<String>,
    pub(crate) official_rating: Option<String>,
    pub(crate) community_rating: Option<f32>,
    pub(crate) critic_rating: Option<f32>,
    pub(crate) genres: Vec<String>,
    pub(crate) studios: Vec<MockStudio>,
    pub(crate) people: Vec<MockPerson>,
    pub(crate) user_data: MockUserData,
    pub(crate) image_tags: BTreeMap<String, String>,
    pub(crate) backdrop_image_tags: Vec<String>,
    pub(crate) media_streams: Vec<MockStream>,
    pub(crate) chapters: Vec<MockChapter>,
    pub(crate) provider_ids: BTreeMap<String, String>,
}

impl MockCatalog {
    #[expect(clippy::too_many_lines, reason = "declarative seed fixture catalog")]
    pub(crate) fn default_seed() -> Self {
        let libraries = vec![
            library("lib-movies", "Movies", "movies"),
            library("lib-shows", "TV Shows", "tvshows"),
            library("lib-anime", "Anime", "tvshows"),
            library("lib-music", "Music", "music"),
        ];

        let items = vec![
            // Movies
            movie(
                "mov-blade-runner-2049",
                "Blade Runner 2049",
                2017,
                164,
                24,
                "R",
                8.0,
                88.0,
                "Officer K, a new blade runner for the Los Angeles Police Department, unearths a long-buried secret that has the potential to plunge what is left of society into chaos.",
                "The key to the future is finally unearthed.",
                &["Sci-Fi", "Thriller", "Mystery"],
                &["Alcon Entertainment", "Columbia Pictures"],
                vec![
                    actor("p-gosling", "Ryan Gosling", "Officer K"),
                    actor("p-ford", "Harrison Ford", "Rick Deckard"),
                    actor("p-dearmas", "Ana de Armas", "Joi"),
                    director("p-villeneuve", "Denis Villeneuve"),
                ],
                "mkv",
                10,
            ),
            movie(
                "mov-dune-part-two",
                "Dune: Part Two",
                2024,
                166,
                0,
                "PG-13",
                8.5,
                92.0,
                "Paul Atreides unites with Chani and the Fremen while seeking revenge against the conspirators who destroyed his family.",
                "Long live the fighters.",
                &["Sci-Fi", "Adventure", "Drama"],
                &["Legendary Pictures", "Warner Bros."],
                vec![
                    actor("p-chalamet", "Timothee Chalamet", "Paul Atreides"),
                    actor("p-zendaya", "Zendaya", "Chani"),
                    actor("p-ferguson", "Rebecca Ferguson", "Lady Jessica"),
                    director("p-villeneuve", "Denis Villeneuve"),
                ],
                "mp4",
                20,
            ),
            movie(
                "mov-arrival",
                "Arrival",
                2016,
                116,
                58,
                "PG-13",
                7.9,
                94.0,
                "A linguist works with the military to communicate with alien lifeforms after twelve mysterious spacecraft appear around the world.",
                "Why are they here?",
                &["Sci-Fi", "Drama"],
                &["FilmNation Entertainment", "Lava Bear Films"],
                vec![
                    actor("p-adams", "Amy Adams", "Louise Banks"),
                    actor("p-renner", "Jeremy Renner", "Ian Donnelly"),
                    director("p-villeneuve", "Denis Villeneuve"),
                ],
                "mp4",
                15,
            ),
            movie(
                "mov-spirited-away",
                "Spirited Away",
                2001,
                125,
                0,
                "PG",
                8.6,
                97.0,
                "During her family's move to the suburbs, a sullen ten-year-old girl wanders into a world ruled by gods, witches, and spirits.",
                "The tunnel led Chihiro to a mysterious town.",
                &["Animation", "Fantasy", "Adventure"],
                &["Studio Ghibli"],
                vec![
                    actor("p-hiiragi", "Rumi Hiiragi", "Chihiro Ogino"),
                    director("p-miyazaki", "Hayao Miyazaki"),
                ],
                "mkv",
                18,
            ),
            // TV Series + Season + Episodes
            series(
                "ser-severance",
                "lib-shows",
                "Severance",
                2022,
                "TV-MA",
                8.7,
                97.0,
                "Mark leads a team of office workers whose memories have been surgically divided between their work and personal lives.",
                &["Sci-Fi", "Thriller", "Drama"],
                &["Apple TV+", "Red Hour"],
                vec![
                    actor("p-scott", "Adam Scott", "Mark Scout"),
                    actor("p-lower", "Britt Lower", "Helly R."),
                    actor("p-tillman", "Tramell Tillman", "Seth Milchick"),
                    director("p-stiller", "Ben Stiller"),
                ],
                2,
                25,
            ),
            season(
                "sea-severance-1",
                "lib-shows",
                "ser-severance",
                "Season 1",
                1,
                2,
            ),
            episode(
                "ep-severance-s1e1",
                "lib-shows",
                "ser-severance",
                "sea-severance-1",
                "Severance",
                "Good News About Hell",
                1,
                1,
                57,
                0,
                WatchState::Played,
                "Mark is promoted to lead a team who've had their memories surgically divided between work and home.",
                "mp4",
            ),
            episode(
                "ep-severance-s1e2",
                "lib-shows",
                "ser-severance",
                "sea-severance-1",
                "Severance",
                "Half Loop",
                1,
                2,
                55,
                19,
                WatchState::Unplayed,
                "The team trains new hire Helly on macrodata refinement. Mark takes a day off to meet a mysterious former colleague.",
                "mkv",
            ),
            episode(
                "ep-severance-s1e3",
                "lib-shows",
                "ser-severance",
                "sea-severance-1",
                "Severance",
                "In Perpetuity",
                1,
                3,
                56,
                0,
                WatchState::Unplayed,
                "Mark takes the team on a trip to the Perpetuity Wing as Helly pushes back against Lumon's rules.",
                "mkv",
            ),
            // Anime Series + Season + Episodes (ASS subs + Japanese audio)
            series(
                "ser-frieren",
                "lib-anime",
                "Frieren: Beyond Journey's End",
                2023,
                "TV-14",
                9.1,
                100.0,
                "After a ten-year quest to defeat the Demon King, elven mage Frieren begins a new journey to understand humanity.",
                &["Anime", "Fantasy", "Adventure"],
                &["Madhouse"],
                vec![
                    actor("p-tanezaki", "Atsumi Tanezaki", "Frieren"),
                    actor("p-ichinose", "Kana Ichinose", "Fern"),
                    director("p-saito", "Keiichiro Saito"),
                ],
                1,
                30,
            ),
            season(
                "sea-frieren-1",
                "lib-anime",
                "ser-frieren",
                "Season 1",
                1,
                1,
            ),
            episode(
                "ep-frieren-s1e1",
                "lib-anime",
                "ser-frieren",
                "sea-frieren-1",
                "Frieren: Beyond Journey's End",
                "The Journey's End",
                1,
                1,
                24,
                0,
                WatchState::Unplayed,
                "The Hero's Party returns victorious to the capital, and Frieren faces the passing of mortal time.",
                "mkv",
            ),
            // Music Album
            album(
                "alb-discovery",
                "Discovery",
                "Daft Punk",
                2001,
                61,
                &["Electronic", "House", "Synthpop"],
                &["Virgin Records"],
                12,
            ),
            collection_item(
                "col-scifi-epics",
                "Sci-Fi Epics",
                "BoxSet",
                "A curated set of modern sci-fi cinema.",
            ),
            collection_item(
                "pl-weekend-watch",
                "Weekend Watchlist",
                "Playlist",
                "Queued up for the weekend.",
            ),
        ];

        let mut collection_members = BTreeMap::new();
        collection_members.insert(
            "col-scifi-epics".to_owned(),
            vec![
                "mov-dune-part-two".to_owned(),
                "mov-blade-runner-2049".to_owned(),
                "mov-arrival".to_owned(),
            ],
        );
        collection_members.insert(
            "pl-weekend-watch".to_owned(),
            vec!["mov-dune-part-two".to_owned()],
        );

        Self {
            libraries,
            items,
            collection_members,
            quick_connect: BTreeMap::new(),
            next_qc_seq: 1,
            next_playlist_seq: 1,
            admin_users: vec![
                MockAdminUser {
                    id: "user-alice".to_owned(),
                    name: "Alice".to_owned(),
                    is_admin: true,
                    is_disabled: false,
                    last_activity_date: Some("2026-12-20T16:10:00Z".to_owned()),
                    primary_image_tag: Some("avatar-alice".to_owned()),
                },
                MockAdminUser {
                    id: "user-bob".to_owned(),
                    name: "Bob".to_owned(),
                    is_admin: false,
                    is_disabled: false,
                    last_activity_date: Some("2026-12-20T15:18:00Z".to_owned()),
                    primary_image_tag: Some("avatar-bob".to_owned()),
                },
            ],
            next_user_seq: 1,
        }
    }
}

pub(crate) fn collection_item(id: &str, name: &str, item_type: &str, overview: &str) -> MockItem {
    let mut image_tags = BTreeMap::new();
    image_tags.insert("Primary".to_owned(), format!("tag-{id}"));
    MockItem {
        id: id.to_owned(),
        parent_library_id: "lib-collections".to_owned(),
        series_id: None,
        season_id: None,
        container: "mp4".to_owned(),
        date_created_order: 100,
        name: name.to_owned(),
        item_type: item_type.to_owned(),
        series_name: None,
        parent_index_number: None,
        index_number: None,
        production_year: None,
        run_time_ticks: None,
        overview: Some(overview.to_owned()),
        taglines: Vec::new(),
        official_rating: None,
        community_rating: None,
        critic_rating: None,
        genres: Vec::new(),
        studios: Vec::new(),
        people: Vec::new(),
        user_data: MockUserData {
            playback_position_ticks: 0,
            played: false,
            is_favorite: false,
            unplayed_item_count: None,
        },
        image_tags,
        backdrop_image_tags: vec![format!("bd-{id}")],
        media_streams: Vec::new(),
        chapters: Vec::new(),
        provider_ids: BTreeMap::new(),
    }
}

#[derive(Clone, Copy)]
enum StreamPreset {
    Standard,
    Anime,
}

#[derive(Clone, Copy)]
enum WatchState {
    Unplayed,
    Played,
}

fn library(id: &str, name: &str, collection_type: &str) -> MockLibrary {
    let mut image_tags = BTreeMap::new();
    image_tags.insert("Primary".to_owned(), format!("tag-{id}"));
    MockLibrary {
        id: id.to_owned(),
        name: name.to_owned(),
        item_type: "CollectionFolder".to_owned(),
        collection_type: collection_type.to_owned(),
        image_tags,
    }
}

fn actor(id: &str, name: &str, role: &str) -> MockPerson {
    MockPerson {
        id: id.to_owned(),
        name: name.to_owned(),
        role: Some(role.to_owned()),
        person_type: "Actor".to_owned(),
        primary_image_tag: Some(format!("tag-{id}")),
    }
}

fn director(id: &str, name: &str) -> MockPerson {
    MockPerson {
        id: id.to_owned(),
        name: name.to_owned(),
        role: None,
        person_type: "Director".to_owned(),
        primary_image_tag: Some(format!("tag-{id}")),
    }
}

fn default_streams(preset: StreamPreset) -> Vec<MockStream> {
    match preset {
        StreamPreset::Anime => vec![
            MockStream {
                index: 1,
                stream_type: "Audio".to_owned(),
                display_title: "Japanese FLAC 2.0 (Default)".to_owned(),
                language: Some("jpn".to_owned()),
                codec: "flac".to_owned(),
                is_default: true,
            },
            MockStream {
                index: 2,
                stream_type: "Audio".to_owned(),
                display_title: "English AAC 2.0".to_owned(),
                language: Some("eng".to_owned()),
                codec: "aac".to_owned(),
                is_default: false,
            },
            MockStream {
                index: 3,
                stream_type: "Subtitle".to_owned(),
                display_title: "English (ASS)".to_owned(),
                language: Some("eng".to_owned()),
                codec: "ass".to_owned(),
                is_default: true,
            },
            MockStream {
                index: 4,
                stream_type: "Subtitle".to_owned(),
                display_title: "English (WebVTT)".to_owned(),
                language: Some("eng".to_owned()),
                codec: "vtt".to_owned(),
                is_default: false,
            },
        ],
        StreamPreset::Standard => vec![
            MockStream {
                index: 1,
                stream_type: "Audio".to_owned(),
                display_title: "English TrueHD 7.1 (Default)".to_owned(),
                language: Some("eng".to_owned()),
                codec: "truehd".to_owned(),
                is_default: true,
            },
            MockStream {
                index: 2,
                stream_type: "Audio".to_owned(),
                display_title: "English AAC Stereo".to_owned(),
                language: Some("eng".to_owned()),
                codec: "aac".to_owned(),
                is_default: false,
            },
            MockStream {
                index: 3,
                stream_type: "Subtitle".to_owned(),
                display_title: "English SDH (VTT)".to_owned(),
                language: Some("eng".to_owned()),
                codec: "vtt".to_owned(),
                is_default: true,
            },
            MockStream {
                index: 4,
                stream_type: "Subtitle".to_owned(),
                display_title: "English (PGS)".to_owned(),
                language: Some("eng".to_owned()),
                codec: "pgssub".to_owned(),
                is_default: false,
            },
        ],
    }
}

#[expect(clippy::too_many_arguments, reason = "internal fixture builder")]
fn movie(
    id: &str,
    name: &str,
    year: u16,
    runtime_min: u64,
    resume_min: u64,
    official_rating: &str,
    community_rating: f32,
    critic_rating: f32,
    overview: &str,
    tagline: &str,
    genres: &[&str],
    studios: &[&str],
    people: Vec<MockPerson>,
    container: &str,
    date_created_order: u32,
) -> MockItem {
    let mut image_tags = BTreeMap::new();
    image_tags.insert("Primary".to_owned(), format!("tag-{id}"));
    MockItem {
        id: id.to_owned(),
        parent_library_id: "lib-movies".to_owned(),
        series_id: None,
        season_id: None,
        container: container.to_owned(),
        date_created_order,
        name: name.to_owned(),
        item_type: "Movie".to_owned(),
        series_name: None,
        parent_index_number: None,
        index_number: None,
        production_year: Some(year),
        run_time_ticks: Some(ms_to_ticks(runtime_min * 60_000)),
        overview: Some(overview.to_owned()),
        taglines: vec![tagline.to_owned()],
        official_rating: Some(official_rating.to_owned()),
        community_rating: Some(community_rating),
        critic_rating: Some(critic_rating),
        genres: genres.iter().map(|g| (*g).to_owned()).collect(),
        studios: studios
            .iter()
            .map(|s| MockStudio {
                name: (*s).to_owned(),
            })
            .collect(),
        people,
        user_data: MockUserData {
            playback_position_ticks: ms_to_ticks(resume_min * 60_000),
            played: false,
            is_favorite: id == "mov-blade-runner-2049",
            unplayed_item_count: None,
        },
        image_tags,
        backdrop_image_tags: vec![format!("bd-{id}")],
        media_streams: default_streams(StreamPreset::Standard),
        chapters: default_chapters(runtime_min),
        provider_ids: default_provider_ids(id),
    }
}

fn default_provider_ids(id: &str) -> BTreeMap<String, String> {
    match id {
        "mov-blade-runner-2049" => BTreeMap::from([
            ("Imdb".to_owned(), "tt1856101".to_owned()),
            ("Tmdb".to_owned(), "335984".to_owned()),
        ]),
        "mov-dune-part-two" => BTreeMap::from([
            ("Imdb".to_owned(), "tt15239678".to_owned()),
            ("Tmdb".to_owned(), "693134".to_owned()),
        ]),
        "ser-severance" => BTreeMap::from([
            ("Imdb".to_owned(), "tt11280740".to_owned()),
            ("Tmdb".to_owned(), "95396".to_owned()),
            ("Tvdb".to_owned(), "371980".to_owned()),
        ]),
        "ser-frieren" => BTreeMap::from([
            ("Imdb".to_owned(), "tt22248376".to_owned()),
            ("Tmdb".to_owned(), "209867".to_owned()),
            ("Tvdb".to_owned(), "424536".to_owned()),
        ]),
        _ => BTreeMap::new(),
    }
}

fn default_chapters(_runtime_min: u64) -> Vec<MockChapter> {
    // Spaced across the 120-second mock stream so chapter jumps and resume can be tested live.
    vec![
        MockChapter {
            name: "Opening".to_owned(),
            start_position_ticks: 0,
        },
        MockChapter {
            name: "Act II".to_owned(),
            start_position_ticks: ms_to_ticks(30_000),
        },
        MockChapter {
            name: "Climax".to_owned(),
            start_position_ticks: ms_to_ticks(75_000),
        },
        MockChapter {
            name: "Credits".to_owned(),
            start_position_ticks: ms_to_ticks(105_000),
        },
    ]
}

#[expect(clippy::too_many_arguments, reason = "internal fixture builder")]
fn series(
    id: &str,
    library_id: &str,
    name: &str,
    year: u16,
    official_rating: &str,
    community_rating: f32,
    critic_rating: f32,
    overview: &str,
    genres: &[&str],
    studios: &[&str],
    people: Vec<MockPerson>,
    unplayed_count: u32,
    date_created_order: u32,
) -> MockItem {
    let mut image_tags = BTreeMap::new();
    image_tags.insert("Primary".to_owned(), format!("tag-{id}"));
    MockItem {
        id: id.to_owned(),
        parent_library_id: library_id.to_owned(),
        series_id: None,
        season_id: None,
        container: "mkv".to_owned(),
        date_created_order,
        name: name.to_owned(),
        item_type: "Series".to_owned(),
        series_name: None,
        parent_index_number: None,
        index_number: None,
        production_year: Some(year),
        run_time_ticks: None,
        overview: Some(overview.to_owned()),
        taglines: vec![],
        official_rating: Some(official_rating.to_owned()),
        community_rating: Some(community_rating),
        critic_rating: Some(critic_rating),
        genres: genres.iter().map(|g| (*g).to_owned()).collect(),
        studios: studios
            .iter()
            .map(|s| MockStudio {
                name: (*s).to_owned(),
            })
            .collect(),
        people,
        user_data: MockUserData {
            playback_position_ticks: 0,
            played: false,
            is_favorite: id == "ser-severance",
            unplayed_item_count: Some(unplayed_count),
        },
        image_tags,
        backdrop_image_tags: vec![format!("bd-{id}")],
        media_streams: vec![],
        chapters: vec![],
        provider_ids: default_provider_ids(id),
    }
}

fn season(
    id: &str,
    library_id: &str,
    series_id: &str,
    name: &str,
    season_num: u32,
    unplayed_count: u32,
) -> MockItem {
    let mut image_tags = BTreeMap::new();
    image_tags.insert("Primary".to_owned(), format!("tag-{id}"));
    MockItem {
        id: id.to_owned(),
        parent_library_id: library_id.to_owned(),
        series_id: Some(series_id.to_owned()),
        season_id: None,
        container: "mkv".to_owned(),
        date_created_order: 1,
        name: name.to_owned(),
        item_type: "Season".to_owned(),
        series_name: None,
        parent_index_number: None,
        index_number: Some(season_num),
        production_year: None,
        run_time_ticks: None,
        overview: None,
        taglines: vec![],
        official_rating: None,
        community_rating: None,
        critic_rating: None,
        genres: vec![],
        studios: vec![],
        people: vec![],
        user_data: MockUserData {
            playback_position_ticks: 0,
            played: false,
            is_favorite: id == "ser-severance",
            unplayed_item_count: Some(unplayed_count),
        },
        image_tags,
        backdrop_image_tags: vec![],
        media_streams: vec![],
        chapters: vec![],
        provider_ids: BTreeMap::new(),
    }
}

#[expect(clippy::too_many_arguments, reason = "internal fixture builder")]
fn episode(
    id: &str,
    library_id: &str,
    series_id: &str,
    season_id: &str,
    series_name: &str,
    title: &str,
    season_num: u32,
    episode_num: u32,
    runtime_min: u64,
    resume_min: u64,
    watch_state: WatchState,
    overview: &str,
    container: &str,
) -> MockItem {
    let mut image_tags = BTreeMap::new();
    image_tags.insert("Primary".to_owned(), format!("tag-{id}"));
    let preset = if library_id == "lib-anime" {
        StreamPreset::Anime
    } else {
        StreamPreset::Standard
    };
    MockItem {
        id: id.to_owned(),
        parent_library_id: library_id.to_owned(),
        series_id: Some(series_id.to_owned()),
        season_id: Some(season_id.to_owned()),
        container: container.to_owned(),
        date_created_order: 20 + episode_num,
        name: title.to_owned(),
        item_type: "Episode".to_owned(),
        series_name: Some(series_name.to_owned()),
        parent_index_number: Some(season_num),
        index_number: Some(episode_num),
        production_year: None,
        run_time_ticks: Some(ms_to_ticks(runtime_min * 60_000)),
        overview: Some(overview.to_owned()),
        taglines: vec![],
        official_rating: None,
        community_rating: Some(8.8),
        critic_rating: None,
        genres: vec![],
        studios: vec![],
        people: vec![],
        user_data: MockUserData {
            playback_position_ticks: ms_to_ticks(resume_min * 60_000),
            played: matches!(watch_state, WatchState::Played),
            is_favorite: false,
            unplayed_item_count: None,
        },
        image_tags,
        backdrop_image_tags: vec![format!("bd-{id}")],
        media_streams: default_streams(preset),
        chapters: default_chapters(runtime_min),
        provider_ids: BTreeMap::new(),
    }
}

#[expect(clippy::too_many_arguments, reason = "internal fixture builder")]
fn album(
    id: &str,
    name: &str,
    artist: &str,
    year: u16,
    runtime_min: u64,
    genres: &[&str],
    studios: &[&str],
    date_created_order: u32,
) -> MockItem {
    let mut image_tags = BTreeMap::new();
    image_tags.insert("Primary".to_owned(), format!("tag-{id}"));
    MockItem {
        id: id.to_owned(),
        parent_library_id: "lib-music".to_owned(),
        series_id: None,
        season_id: None,
        container: "flac".to_owned(),
        date_created_order,
        name: name.to_owned(),
        item_type: "MusicAlbum".to_owned(),
        series_name: Some(artist.to_owned()),
        parent_index_number: None,
        index_number: None,
        production_year: Some(year),
        run_time_ticks: Some(ms_to_ticks(runtime_min * 60_000)),
        overview: Some("Classic French house album.".to_owned()),
        taglines: vec![],
        official_rating: None,
        community_rating: Some(9.2),
        critic_rating: Some(95.0),
        genres: genres.iter().map(|g| (*g).to_owned()).collect(),
        studios: studios
            .iter()
            .map(|s| MockStudio {
                name: (*s).to_owned(),
            })
            .collect(),
        people: vec![],
        user_data: MockUserData {
            playback_position_ticks: 0,
            played: false,
            is_favorite: false,
            unplayed_item_count: None,
        },
        image_tags,
        backdrop_image_tags: vec![format!("bd-{id}")],
        media_streams: vec![],
        chapters: vec![],
        provider_ids: default_provider_ids(id),
    }
}
