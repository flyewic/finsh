//! Jellyfin wire DTOs (PascalCase JSON) and conversions into `finsh-core` models.

use std::collections::BTreeMap;

use finsh_core::{
    ItemDetail, ItemId, LibraryKind, LibraryView, MediaItem, MediaKind, PagedResult,
    QuickConnectState, ServerId, ServerInfo, TrackInfo, UserId, ticks_to_ms,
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
}

impl From<AuthenticationResultDto> for AuthResult {
    fn from(dto: AuthenticationResultDto) -> Self {
        Self {
            user_id: UserId(dto.user.id),
            username: dto.user.name,
            access_token: dto.access_token,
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
    pub(crate) series_name: Option<String>,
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
    pub(crate) genres: Vec<String>,
    #[serde(default)]
    pub(crate) user_data: Option<UserDataDto>,
    #[serde(default)]
    pub(crate) image_tags: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) backdrop_image_tags: Vec<String>,
    #[serde(default)]
    pub(crate) media_streams: Vec<MediaStreamDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct UserDataDto {
    #[serde(default)]
    pub(crate) playback_position_ticks: u64,
    #[serde(default)]
    pub(crate) played: bool,
    #[serde(default)]
    pub(crate) unplayed_item_count: Option<u32>,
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

    pub(crate) fn into_media_item(self) -> MediaItem {
        let kind = match self.item_type.as_str() {
            "Movie" => MediaKind::Movie,
            "Series" => MediaKind::Series,
            "Season" => MediaKind::Season,
            "Episode" => MediaKind::Episode,
            "MusicAlbum" => MediaKind::Album,
            "Audio" => MediaKind::Audio,
            _ => MediaKind::Other,
        };
        let subtitle = self
            .series_name
            .or_else(|| self.production_year.map(|year| year.to_string()));
        let (resume_ms, played, unplayed_count) = match self.user_data {
            Some(ud) => (
                ticks_to_ms(ud.playback_position_ticks),
                ud.played,
                ud.unplayed_item_count,
            ),
            None => (0, false, None),
        };
        let primary_image_tag = self.image_tags.get("Primary").cloned();
        let backdrop_image_tag = self.backdrop_image_tags.into_iter().next();

        MediaItem {
            id: ItemId(self.id),
            title: self.name,
            subtitle,
            kind,
            year: self.production_year,
            runtime_ms: self.run_time_ticks.map(ticks_to_ms),
            resume_ms,
            played,
            unplayed_count,
            primary_image_tag,
            backdrop_image_tag,
        }
    }

    pub(crate) fn into_item_detail(self) -> ItemDetail {
        let mut audio_tracks = Vec::new();
        let mut subtitle_tracks = Vec::new();
        for stream in &self.media_streams {
            let track = TrackInfo {
                index: stream.index,
                title: stream
                    .display_title
                    .clone()
                    .or_else(|| stream.language.clone())
                    .unwrap_or_else(|| format!("Track {}", stream.index)),
                language: stream.language.clone(),
                codec: stream.codec.clone().unwrap_or_else(|| "unknown".to_owned()),
                is_default: stream.is_default,
            };
            match stream.stream_type.as_str() {
                "Audio" => audio_tracks.push(track),
                "Subtitle" => subtitle_tracks.push(track),
                _ => {}
            }
        }
        let overview = self.overview.clone();
        let tagline = self.taglines.first().cloned();
        let official_rating = self.official_rating.clone();
        let community_rating = self.community_rating;
        let genres = self.genres.clone();
        let item = self.into_media_item();

        ItemDetail {
            item,
            overview,
            tagline,
            official_rating,
            community_rating,
            genres,
            audio_tracks,
            subtitle_tracks,
        }
    }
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
}
