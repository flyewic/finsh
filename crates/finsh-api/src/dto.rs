//! Jellyfin wire DTOs (PascalCase JSON) and conversions into `finsh-core` models.

use std::collections::BTreeMap;

use finsh_core::{
    ChapterInfo, DeviceProfile, ItemDetail, ItemId, LibraryKind, LibraryView, MediaItem, MediaKind,
    MediaSegment, MediaSegmentKind, PagedResult, PersonInfo, PlayMethod, PlaybackPlan,
    PlaybackReport, PlaybackRequest, PublicUser, QuickConnectState, ServerId, ServerInfo,
    ServerProfile, SubtitleSelection, TrackInfo, TrickplayInfo, UserId, ms_to_ticks, ticks_to_ms,
};
use serde::{Deserialize, Serialize};

use crate::AuthResult;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct PublicSystemInfoDto {
    pub(crate) id: String,
    pub(crate) server_name: String,
    pub(crate) version: String,
    #[serde(default)]
    pub(crate) quick_connect_enabled: bool,
}

impl From<PublicSystemInfoDto> for ServerInfo {
    fn from(dto: PublicSystemInfoDto) -> Self {
        Self {
            id: ServerId(dto.id),
            name: dto.server_name,
            version: dto.version,
            quick_connect_enabled: dto.quick_connect_enabled,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct AuthenticateByNameRequest<'a> {
    pub(crate) username: &'a str,
    pub(crate) pw: &'a str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct AuthenticateQuickConnectRequest<'a> {
    pub(crate) secret: &'a str,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct AuthenticationResultDto {
    pub(crate) user: AuthUserDto,
    pub(crate) access_token: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct AuthUserDto {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) primary_image_tag: Option<String>,
}

impl From<AuthenticationResultDto> for AuthResult {
    fn from(dto: AuthenticationResultDto) -> Self {
        Self {
            user_id: UserId(dto.user.id),
            username: dto.user.name,
            access_token: dto.access_token,
            primary_image_tag: dto.user.primary_image_tag,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct PublicUserDto {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) primary_image_tag: Option<String>,
    #[serde(default)]
    pub(crate) has_password: bool,
}

impl From<PublicUserDto> for PublicUser {
    fn from(dto: PublicUserDto) -> Self {
        Self {
            id: UserId(dto.id),
            name: dto.name,
            primary_image_tag: dto.primary_image_tag,
            has_password: dto.has_password,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct QuickConnectDto {
    pub(crate) secret: String,
    pub(crate) code: String,
    #[serde(default)]
    pub(crate) authenticated: bool,
}

impl From<QuickConnectDto> for QuickConnectState {
    fn from(dto: QuickConnectDto) -> Self {
        Self {
            secret: dto.secret,
            code: dto.code,
            authenticated: dto.authenticated,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ItemsEnvelopeDto {
    #[serde(default)]
    pub(crate) items: Vec<BaseItemDto>,
    #[serde(default)]
    pub(crate) total_record_count: u32,
    #[serde(default)]
    pub(crate) start_index: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct BaseItemDto {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(rename = "Type", default)]
    pub(crate) item_type: String,
    #[serde(default)]
    pub(crate) collection_type: Option<String>,
    #[serde(default)]
    pub(crate) series_id: Option<String>,
    #[serde(default)]
    pub(crate) series_name: Option<String>,
    #[serde(default)]
    pub(crate) parent_index_number: Option<u32>,
    #[serde(default)]
    pub(crate) index_number: Option<u32>,
    #[serde(default)]
    pub(crate) production_year: Option<u16>,
    #[serde(default)]
    pub(crate) run_time_ticks: Option<u64>,
    #[serde(default)]
    pub(crate) overview: Option<String>,
    #[serde(default)]
    pub(crate) taglines: Vec<String>,
    #[serde(default)]
    pub(crate) official_rating: Option<String>,
    #[serde(default)]
    pub(crate) community_rating: Option<f32>,
    #[serde(default)]
    pub(crate) critic_rating: Option<f32>,
    #[serde(default)]
    pub(crate) genres: Vec<String>,
    #[serde(default)]
    pub(crate) studios: Vec<NameGuidPairDto>,
    #[serde(default)]
    pub(crate) people: Vec<PersonDto>,
    #[serde(default)]
    pub(crate) user_data: Option<UserDataDto>,
    #[serde(default)]
    pub(crate) image_tags: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) backdrop_image_tags: Vec<String>,
    #[serde(default)]
    pub(crate) media_streams: Vec<MediaStreamDto>,
    #[serde(default)]
    pub(crate) chapters: Vec<ChapterDto>,
    #[serde(default)]
    pub(crate) provider_ids: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) trickplay: BTreeMap<String, BTreeMap<String, TrickplayEntryDto>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct TrickplayEntryDto {
    #[serde(default)]
    pub(crate) width: u32,
    #[serde(default)]
    pub(crate) height: u32,
    #[serde(default)]
    pub(crate) tile_width: u32,
    #[serde(default)]
    pub(crate) tile_height: u32,
    #[serde(default)]
    pub(crate) thumbnail_count: u32,
    #[serde(default)]
    pub(crate) interval: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ChapterDto {
    #[serde(default)]
    pub(crate) name: Option<String>,
    #[serde(default)]
    pub(crate) start_position_ticks: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct NameGuidPairDto {
    #[serde(default)]
    pub(crate) name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct PersonDto {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) role: Option<String>,
    #[serde(rename = "Type", default)]
    pub(crate) person_type: String,
    #[serde(default)]
    pub(crate) primary_image_tag: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct UserDataDto {
    #[serde(default)]
    pub(crate) playback_position_ticks: u64,
    #[serde(default)]
    pub(crate) played: bool,
    #[serde(default)]
    pub(crate) is_favorite: bool,
    #[serde(default)]
    pub(crate) unplayed_item_count: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MediaSegmentsEnvelopeDto {
    #[serde(default)]
    pub(crate) items: Vec<MediaSegmentDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MediaSegmentDto {
    #[serde(rename = "Type", default)]
    pub(crate) segment_type: String,
    #[serde(default)]
    pub(crate) start_ticks: u64,
    #[serde(default)]
    pub(crate) end_ticks: u64,
}

impl From<MediaSegmentDto> for MediaSegment {
    fn from(dto: MediaSegmentDto) -> Self {
        let kind = match dto.segment_type.as_str() {
            "Intro" => MediaSegmentKind::Intro,
            "Outro" => MediaSegmentKind::Outro,
            "Recap" => MediaSegmentKind::Recap,
            "Preview" => MediaSegmentKind::Preview,
            "Commercial" => MediaSegmentKind::Commercial,
            _ => MediaSegmentKind::Unknown,
        };
        Self {
            kind,
            start_ms: ticks_to_ms(dto.start_ticks),
            end_ms: ticks_to_ms(dto.end_ticks),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MediaStreamDto {
    #[serde(default)]
    pub(crate) index: u32,
    #[serde(rename = "Type", default)]
    pub(crate) stream_type: String,
    #[serde(default)]
    pub(crate) display_title: Option<String>,
    #[serde(default)]
    pub(crate) language: Option<String>,
    #[serde(default)]
    pub(crate) codec: Option<String>,
    #[serde(default)]
    pub(crate) is_default: bool,
    #[serde(default)]
    pub(crate) is_external: bool,
}

impl BaseItemDto {
    pub(crate) fn into_library_view(self) -> LibraryView {
        let kind = match self.collection_type.as_deref() {
            Some("movies") => LibraryKind::Movies,
            Some("tvshows") => LibraryKind::Shows,
            Some("music") => LibraryKind::Music,
            Some("livetv") => LibraryKind::LiveTv,
            _ => LibraryKind::Other,
        };
        LibraryView {
            id: ItemId(self.id),
            name: self.name,
            kind,
        }
    }

    pub(crate) fn into_media_item(mut self) -> MediaItem {
        let kind = match self.item_type.as_str() {
            "Movie" => MediaKind::Movie,
            "Series" => MediaKind::Series,
            "Season" => MediaKind::Season,
            "Episode" => MediaKind::Episode,
            "MusicAlbum" => MediaKind::Album,
            "Audio" => MediaKind::Audio,
            "BoxSet" => MediaKind::BoxSet,
            "Playlist" => MediaKind::Playlist,
            _ => MediaKind::Other,
        };
        let subtitle = self
            .series_name
            .or_else(|| self.production_year.map(|year| year.to_string()));
        let (resume_ms, played, is_favorite, unplayed_count) = match self.user_data {
            Some(ud) => (
                ticks_to_ms(ud.playback_position_ticks),
                ud.played,
                ud.is_favorite,
                ud.unplayed_item_count,
            ),
            None => (0, false, false, None),
        };
        let primary_image_tag = self.image_tags.remove("Primary");
        let backdrop_image_tag = self.backdrop_image_tags.into_iter().next();

        let (season_number, episode_number) = match kind {
            MediaKind::Season => (self.index_number, None),
            MediaKind::Episode => (self.parent_index_number, self.index_number),
            MediaKind::Movie
            | MediaKind::Series
            | MediaKind::Album
            | MediaKind::Audio
            | MediaKind::BoxSet
            | MediaKind::Playlist
            | MediaKind::Other => (None, None),
        };

        MediaItem {
            id: ItemId(self.id),
            title: self.name,
            subtitle,
            kind,
            year: self.production_year,
            runtime_ms: self.run_time_ticks.map(ticks_to_ms),
            resume_ms,
            played,
            is_favorite,
            unplayed_count,
            season_number,
            episode_number,
            series_id: self.series_id.map(ItemId),
            overview: self.overview,
            primary_image_tag,
            backdrop_image_tag,
        }
    }

    pub(crate) fn into_item_detail(mut self) -> ItemDetail {
        let mut audio_tracks = Vec::new();
        let mut subtitle_tracks = Vec::new();
        for stream in std::mem::take(&mut self.media_streams) {
            let track = TrackInfo {
                index: stream.index,
                title: stream
                    .display_title
                    .or_else(|| stream.language.clone())
                    .unwrap_or_else(|| format!("Track {}", stream.index)),
                language: stream.language,
                codec: stream.codec.unwrap_or_else(|| "unknown".to_owned()),
                is_default: stream.is_default,
            };
            match stream.stream_type.as_str() {
                "Audio" => audio_tracks.push(track),
                "Subtitle" => subtitle_tracks.push(track),
                _ => {}
            }
        }
        let overview = self.overview.clone();
        let tagline = std::mem::take(&mut self.taglines).into_iter().next();
        let official_rating = std::mem::take(&mut self.official_rating);
        let community_rating = self.community_rating;
        let critic_rating = self.critic_rating.and_then(|score| {
            if score.is_finite() && (0.0..=100.0).contains(&score) {
                #[expect(
                    clippy::as_conversions,
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped finite 0..=100 critic score to u8"
                )]
                Some(score.round() as u8)
            } else {
                None
            }
        });
        let genres = std::mem::take(&mut self.genres);
        let studios = std::mem::take(&mut self.studios)
            .into_iter()
            .map(|s| s.name)
            .collect();
        let people = std::mem::take(&mut self.people)
            .into_iter()
            .map(|p| PersonInfo {
                id: ItemId(p.id),
                name: p.name,
                role: p.role,
                kind: if p.person_type.is_empty() {
                    "Actor".to_owned()
                } else {
                    p.person_type
                },
                primary_image_tag: p.primary_image_tag,
            })
            .collect();
        let chapters = std::mem::take(&mut self.chapters)
            .into_iter()
            .enumerate()
            .map(|(idx, ch)| ChapterInfo {
                name: ch
                    .name
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("Chapter {}", idx + 1)),
                start_ms: ticks_to_ms(ch.start_position_ticks),
            })
            .collect();
        let provider_ids = std::mem::take(&mut self.provider_ids);
        let trickplay = pick_trickplay(std::mem::take(&mut self.trickplay));
        let item = self.into_media_item();

        ItemDetail {
            item,
            overview,
            tagline,
            official_rating,
            community_rating,
            critic_rating,
            genres,
            studios,
            people,
            audio_tracks,
            subtitle_tracks,
            chapters,
            provider_ids,
            trickplay,
        }
    }
}

fn pick_trickplay(
    map: BTreeMap<String, BTreeMap<String, TrickplayEntryDto>>,
) -> Option<TrickplayInfo> {
    let (media_source_id, resolutions) = map.into_iter().find(|(_, res)| !res.is_empty())?;
    let entry = resolutions
        .into_values()
        .filter(|e| {
            e.width > 0 && e.height > 0 && e.tile_width > 0 && e.tile_height > 0 && e.interval > 0
        })
        .min_by_key(|e| e.width.abs_diff(320))?;
    Some(TrickplayInfo {
        media_source_id,
        width: entry.width,
        height: entry.height,
        tile_width: entry.tile_width,
        tile_height: entry.tile_height,
        thumbnail_count: entry.thumbnail_count,
        interval_ms: entry.interval,
    })
}

impl ItemsEnvelopeDto {
    pub(crate) fn into_paged_media(self) -> PagedResult<MediaItem> {
        PagedResult {
            items: self
                .items
                .into_iter()
                .map(BaseItemDto::into_media_item)
                .collect(),
            total_count: self.total_record_count,
            start_index: self.start_index,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct PlaybackInfoRequestDto<'a> {
    pub(crate) user_id: &'a str,
    pub(crate) start_time_ticks: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) max_streaming_bitrate: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) audio_stream_index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) subtitle_stream_index: Option<i32>,
    pub(crate) auto_open_live_stream: bool,
    pub(crate) device_profile: DeviceProfileDto,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct DeviceProfileDto {
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) max_streaming_bitrate: Option<u64>,
    pub(crate) direct_play_profiles: Vec<DirectPlayProfileDto>,
    pub(crate) transcoding_profiles: Vec<TranscodingProfileDto>,
    pub(crate) subtitle_profiles: Vec<SubtitleProfileDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct DirectPlayProfileDto {
    pub(crate) container: String,
    #[serde(rename = "Type")]
    pub(crate) media_type: &'static str,
    pub(crate) video_codec: String,
    pub(crate) audio_codec: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct TranscodingProfileDto {
    pub(crate) container: &'static str,
    #[serde(rename = "Type")]
    pub(crate) media_type: &'static str,
    pub(crate) video_codec: String,
    pub(crate) audio_codec: String,
    pub(crate) protocol: &'static str,
    pub(crate) context: &'static str,
    pub(crate) max_audio_channels: &'static str,
    pub(crate) min_segments: u32,
    pub(crate) segment_length: u32,
    pub(crate) break_on_non_key_frames: bool,
    pub(crate) copy_timestamps: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectPlayMode {
    Allow,
    RemuxOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LiveStreamMode {
    Probe,
    AutoOpen,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct SubtitleProfileDto {
    pub(crate) format: String,
    pub(crate) method: &'static str,
}

impl DeviceProfileDto {
    pub(crate) fn from_profile(profile: &DeviceProfile, mode: DirectPlayMode) -> Self {
        let video_codecs = profile.video_codecs.join(",");
        let audio_codecs = profile.audio_codecs.join(",");
        let direct_play_profiles = match mode {
            DirectPlayMode::Allow => vec![DirectPlayProfileDto {
                container: profile.direct_play_containers.join(","),
                media_type: "Video",
                video_codec: video_codecs.clone(),
                audio_codec: audio_codecs.clone(),
            }],
            DirectPlayMode::RemuxOnly => Vec::new(),
        };
        let video_codec = if video_codecs.is_empty() {
            "h264".to_owned()
        } else {
            video_codecs
        };
        let audio_codec = if audio_codecs.is_empty() {
            "aac,mp3".to_owned()
        } else {
            audio_codecs
        };
        Self {
            name: profile.name.clone(),
            max_streaming_bitrate: profile.max_bitrate_bps,
            direct_play_profiles,
            transcoding_profiles: vec![TranscodingProfileDto {
                container: "ts",
                media_type: "Video",
                video_codec,
                audio_codec,
                protocol: "hls",
                context: "Streaming",
                max_audio_channels: "2",
                min_segments: 1,
                segment_length: 6,
                break_on_non_key_frames: true,
                copy_timestamps: true,
            }],
            subtitle_profiles: {
                let mut profiles: Vec<SubtitleProfileDto> = profile
                    .subtitle_formats
                    .iter()
                    .map(|format| SubtitleProfileDto {
                        format: format.clone(),
                        method: "External",
                    })
                    .collect();
                for image_fmt in ["pgssub", "pgs", "dvdsub", "dvbsub", "vobsub"] {
                    if !profile.subtitle_formats.iter().any(|f| f == image_fmt) {
                        profiles.push(SubtitleProfileDto {
                            format: image_fmt.to_owned(),
                            method: "Encode",
                        });
                    }
                }
                profiles
            },
        }
    }
}

impl<'a> PlaybackInfoRequestDto<'a> {
    pub(crate) fn from_request(
        user_id: &'a UserId,
        request: &PlaybackRequest,
        mode: DirectPlayMode,
        live_stream: LiveStreamMode,
    ) -> Self {
        let subtitle_stream_index = match request.subtitle_selection {
            SubtitleSelection::Default => None,
            SubtitleSelection::Off => Some(-1),
            SubtitleSelection::Track(idx) => i32::try_from(idx).ok(),
        };
        Self {
            user_id: &user_id.0,
            start_time_ticks: ms_to_ticks(request.start_position_ms),
            max_streaming_bitrate: request.device_profile.max_bitrate_bps,
            audio_stream_index: request.audio_stream_index,
            subtitle_stream_index,
            auto_open_live_stream: live_stream == LiveStreamMode::AutoOpen,
            device_profile: DeviceProfileDto::from_profile(&request.device_profile, mode),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct PlaybackInfoResponseDto {
    #[serde(default)]
    pub(crate) play_session_id: String,
    #[serde(default)]
    pub(crate) media_sources: Vec<MediaSourceInfoDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct MediaSourceInfoDto {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) container: Option<String>,
    #[serde(default)]
    pub(crate) run_time_ticks: Option<u64>,
    #[serde(default)]
    pub(crate) supports_direct_play: bool,
    #[serde(default)]
    pub(crate) supports_direct_stream: bool,
    #[serde(default)]
    pub(crate) transcoding_url: Option<String>,
    #[serde(default)]
    pub(crate) media_streams: Vec<MediaStreamDto>,
    #[serde(default)]
    pub(crate) chapters: Vec<ChapterDto>,
}

impl PlaybackInfoResponseDto {
    pub(crate) fn needs_embedded_subtitle_remux(&self) -> bool {
        self.media_sources.first().is_some_and(|source| {
            source.supports_direct_play
                && source
                    .media_streams
                    .iter()
                    .any(|s| s.stream_type == "Subtitle" && !s.is_external)
        })
    }

    pub(crate) fn into_plan(
        self,
        server: &ServerProfile,
        access_token: &str,
        item_id: &ItemId,
        chapters: Vec<ChapterInfo>,
    ) -> Option<PlaybackPlan> {
        let source = self.media_sources.into_iter().next()?;
        let (play_method, stream_url) = if source.supports_direct_play {
            let ext = source.container.as_deref().unwrap_or("mp4");
            let url = format!(
                "{}/Videos/{}/stream.{ext}?Static=true&mediaSourceId={}&api_key={}",
                server.base_url,
                item_id.0,
                urlencoding::encode(&source.id),
                urlencoding::encode(access_token)
            );
            (PlayMethod::DirectPlay, url)
        } else if let Some(transcode_path) = source.transcoding_url {
            let method = if source.supports_direct_stream {
                PlayMethod::DirectStream
            } else {
                PlayMethod::Transcode
            };
            let url = if transcode_path.starts_with("http://")
                || transcode_path.starts_with("https://")
            {
                transcode_path
            } else {
                format!("{}{transcode_path}", server.base_url)
            };
            (method, url)
        } else {
            let url = format!(
                "{}/Videos/{}/master.m3u8?mediaSourceId={}&playSessionId={}&api_key={}",
                server.base_url,
                item_id.0,
                urlencoding::encode(&source.id),
                urlencoding::encode(&self.play_session_id),
                urlencoding::encode(access_token)
            );
            (PlayMethod::Transcode, url)
        };

        let mut audio_tracks = Vec::new();
        let mut subtitle_tracks = Vec::new();
        for stream in source.media_streams {
            let track = TrackInfo {
                index: stream.index,
                title: stream
                    .display_title
                    .or_else(|| stream.language.clone())
                    .unwrap_or_else(|| format!("Track {}", stream.index)),
                language: stream.language,
                codec: stream.codec.unwrap_or_else(|| "unknown".to_owned()),
                is_default: stream.is_default,
            };
            match stream.stream_type.as_str() {
                "Audio" => audio_tracks.push(track),
                "Subtitle" => subtitle_tracks.push(track),
                _ => {}
            }
        }

        let resolved_chapters = if chapters.is_empty() {
            source
                .chapters
                .into_iter()
                .enumerate()
                .map(|(idx, ch)| ChapterInfo {
                    name: ch
                        .name
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| format!("Chapter {}", idx + 1)),
                    start_ms: ticks_to_ms(ch.start_position_ticks),
                })
                .collect()
        } else {
            chapters
        };

        Some(PlaybackPlan {
            item_id: item_id.clone(),
            play_session_id: self.play_session_id,
            media_source_id: source.id,
            play_method,
            stream_url,
            duration_ms: source.run_time_ticks.map_or(0, ticks_to_ms),
            audio_tracks,
            subtitle_tracks,
            chapters: resolved_chapters,
        })
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct PlaybackReportDto<'a> {
    pub(crate) item_id: &'a str,
    pub(crate) media_source_id: &'a str,
    pub(crate) play_session_id: &'a str,
    pub(crate) play_method: &'static str,
    pub(crate) position_ticks: u64,
    pub(crate) is_paused: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) audio_stream_index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) subtitle_stream_index: Option<u32>,
}

impl<'a> From<&'a PlaybackReport> for PlaybackReportDto<'a> {
    fn from(report: &'a PlaybackReport) -> Self {
        let play_method = match report.play_method {
            PlayMethod::DirectPlay => "DirectPlay",
            PlayMethod::DirectStream => "DirectStream",
            PlayMethod::Transcode => "Transcode",
        };
        Self {
            item_id: &report.item_id.0,
            media_source_id: &report.media_source_id,
            play_session_id: &report.play_session_id,
            play_method,
            position_ticks: ms_to_ticks(report.position_ms),
            is_paused: report.is_paused,
            audio_stream_index: report.audio_stream_index,
            subtitle_stream_index: report.subtitle_stream_index,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_public_system_info_dto() {
        let json = r#"{
            "Id": "srv-xyz",
            "ServerName": "Living Room",
            "Version": "10.10.3",
            "QuickConnectEnabled": true
        }"#;
        let dto: PublicSystemInfoDto = serde_json::from_str(json).expect("valid dto");
        let info = ServerInfo::from(dto);
        assert_eq!(info.id, ServerId("srv-xyz".to_owned()));
        assert_eq!(info.name, "Living Room");
        assert!(info.quick_connect_enabled);
    }

    #[test]
    fn parses_item_detail_with_streams_and_ticks() {
        let json = r#"{
            "Id": "mov-1",
            "Name": "Blade Runner 2049",
            "Type": "Movie",
            "ProductionYear": 2017,
            "RunTimeTicks": 98400000000,
            "Overview": "Young Blade Runner K's discovery...",
            "OfficialRating": "R",
            "CommunityRating": 8.0,
            "Genres": ["Sci-Fi", "Drama"],
            "UserData": {
                "PlaybackPositionTicks": 12000000000,
                "Played": false
            },
            "ImageTags": { "Primary": "img-tag-1" },
            "BackdropImageTags": ["bd-tag-1"],
            "MediaStreams": [
                { "Index": 1, "Type": "Audio", "DisplayTitle": "English TrueHD", "Language": "eng", "Codec": "truehd", "IsDefault": true },
                { "Index": 2, "Type": "Subtitle", "DisplayTitle": "English ASS", "Language": "eng", "Codec": "ass", "IsDefault": false }
            ]
        }"#;
        let dto: BaseItemDto = serde_json::from_str(json).expect("valid item");
        let detail = dto.into_item_detail();
        assert_eq!(detail.item.title, "Blade Runner 2049");
        assert_eq!(detail.item.runtime_ms, Some(9_840_000));
        assert_eq!(detail.item.resume_ms, 1_200_000);
        assert_eq!(detail.audio_tracks.len(), 1);
        assert_eq!(detail.subtitle_tracks.len(), 1);
        assert_eq!(detail.subtitle_tracks[0].codec, "ass");
    }

    #[test]
    fn resolves_direct_play_and_transcode_playback_plans() {
        let server = ServerProfile::new("s1", "Home", "https://jf.local").expect("valid");
        let item_id = ItemId("mov-1".to_owned());

        let direct_json = r#"{
            "PlaySessionId": "ps-1",
            "MediaSources": [{
                "Id": "ms-1",
                "Container": "mp4",
                "RunTimeTicks": 6000000000,
                "SupportsDirectPlay": true,
                "SupportsDirectStream": true,
                "MediaStreams": []
            }]
        }"#;
        let direct: PlaybackInfoResponseDto = serde_json::from_str(direct_json).expect("direct");
        let plan = direct
            .into_plan(&server, "tok", &item_id, vec![])
            .expect("plan");
        assert_eq!(plan.play_method, PlayMethod::DirectPlay);
        assert_eq!(
            plan.stream_url,
            "https://jf.local/Videos/mov-1/stream.mp4?Static=true&mediaSourceId=ms-1&api_key=tok"
        );

        let transcode_json = r#"{
            "PlaySessionId": "ps-2",
            "MediaSources": [{
                "Id": "ms-2",
                "Container": "mkv",
                "RunTimeTicks": 6000000000,
                "SupportsDirectPlay": false,
                "SupportsDirectStream": false,
                "TranscodingUrl": "/videos/mov-1/master.m3u8?PlaySessionId=ps-2",
                "MediaStreams": []
            }]
        }"#;
        let transcode: PlaybackInfoResponseDto =
            serde_json::from_str(transcode_json).expect("transcode");
        let transcode_plan = transcode
            .into_plan(&server, "tok", &item_id, vec![])
            .expect("plan");
        assert_eq!(transcode_plan.play_method, PlayMethod::Transcode);
        assert_eq!(
            transcode_plan.stream_url,
            "https://jf.local/videos/mov-1/master.m3u8?PlaySessionId=ps-2"
        );
    }
}
