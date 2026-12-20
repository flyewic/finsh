//! Native synchronous HTTP implementation of [`JellyfinClient`] backed by `ureq`.

use std::borrow::Cow;
use std::time::Duration;

use finsh_core::{
    AdminActivityEntry, AdminCapabilities, AdminDevice, AdminLogFile, AdminPlugin,
    AdminScheduledTask, AdminSession, AdminUser, AdminUserPolicyUpdate, AdminVirtualFolder,
    ClientIdentity, FavoriteMark, ItemDetail, ItemId, LibraryQuery, LibrarySort, LibraryView,
    MediaItem, MediaKind, MediaSegment, PagedResult, PlaybackPlan, PlaybackReport, PlaybackRequest,
    PlayedMark, PublicUser, QuickConnectState, ServerInfo, ServerProfile, SortOrder, UserId,
};

use crate::admin_dto::{
    ActivityLogEnvelopeDto, AdminUserDto, ConfigPageDto, CurrentUserDto, DevicesEnvelopeDto,
    LogFileDto, PluginInfoDto, ScheduledTaskDto, SessionInfoDto, SessionMessageRequest,
    SystemInfoDto, VirtualFolderDto,
};
use serde::de::DeserializeOwned;

use crate::dto::{
    AuthenticateByNameRequest, AuthenticateQuickConnectRequest, AuthenticationResultDto,
    BaseItemDto, ItemsEnvelopeDto, MediaSegmentsEnvelopeDto, PlaybackInfoRequestDto,
    PlaybackInfoResponseDto, PlaybackReportDto, PublicSystemInfoDto, PublicUserDto,
    QuickConnectDto,
};
use crate::{ApiError, AuthResult, JellyfinClient};

const MAX_ERROR_BODY_BYTES: u64 = 16 * 1024;

/// Native HTTP Jellyfin client using `ureq` + `rustls`.
#[derive(Debug, Clone)]
pub struct HttpJellyfinClient {
    agent: ureq::Agent,
    auth_prefix: String,
}

impl HttpJellyfinClient {
    /// Creates an [`HttpJellyfinClient`] with sensible default timeouts.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "preserve public constructor signature taking ClientIdentity by value"
    )]
    pub fn new(identity: ClientIdentity) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build();
        let auth_prefix = identity.authorization_header(None);
        Self {
            agent: ureq::Agent::new_with_config(config),
            auth_prefix,
        }
    }

    fn auth_header(&self, token: Option<&str>) -> Cow<'_, str> {
        match token {
            Some(tok) if !tok.is_empty() => {
                let mut out = String::with_capacity(self.auth_prefix.len() + tok.len() + 12);
                out.push_str(&self.auth_prefix);
                out.push_str(", Token=\"");
                if tok.contains(['\\', '"']) {
                    for ch in tok.chars() {
                        if ch == '\\' || ch == '"' {
                            out.push('\\');
                        }
                        out.push(ch);
                    }
                } else {
                    out.push_str(tok);
                }
                out.push('"');
                Cow::Owned(out)
            }
            Some(_) | None => Cow::Borrowed(&self.auth_prefix),
        }
    }

    fn get_json<T: DeserializeOwned>(&self, url: &str, token: Option<&str>) -> Result<T, ApiError> {
        let auth = self.auth_header(token);
        let mut response = self
            .agent
            .get(url)
            .header("Authorization", auth.as_ref())
            .header("Accept", "application/json")
            .call()
            .map_err(|err| ApiError::Network(err.to_string()))?;
        decode_response(&mut response)
    }

    fn post_json<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        url: &str,
        token: Option<&str>,
        body: &B,
    ) -> Result<T, ApiError> {
        let payload =
            serde_json::to_string(body).map_err(|err| ApiError::Protocol(err.to_string()))?;
        let auth = self.auth_header(token);
        let mut response = self
            .agent
            .post(url)
            .header("Authorization", auth.as_ref())
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .send(payload)
            .map_err(|err| ApiError::Network(err.to_string()))?;
        decode_response(&mut response)
    }

    fn post_empty<T: DeserializeOwned>(
        &self,
        url: &str,
        token: Option<&str>,
    ) -> Result<T, ApiError> {
        let auth = self.auth_header(token);
        let mut response = self
            .agent
            .post(url)
            .header("Authorization", auth.as_ref())
            .header("Accept", "application/json")
            .send_empty()
            .map_err(|err| ApiError::Network(err.to_string()))?;
        decode_response(&mut response)
    }

    fn post_no_content<B: serde::Serialize>(
        &self,
        url: &str,
        token: &str,
        body: &B,
    ) -> Result<(), ApiError> {
        let payload =
            serde_json::to_string(body).map_err(|err| ApiError::Protocol(err.to_string()))?;
        let auth = self.auth_header(Some(token));
        let mut response = self
            .agent
            .post(url)
            .header("Authorization", auth.as_ref())
            .header("Content-Type", "application/json")
            .send(payload)
            .map_err(|err| ApiError::Network(err.to_string()))?;
        check_empty_status(&mut response)
    }

    fn post_empty_status(&self, url: &str, token: &str) -> Result<(), ApiError> {
        let auth = self.auth_header(Some(token));
        let mut response = self
            .agent
            .post(url)
            .header("Authorization", auth.as_ref())
            .send_empty()
            .map_err(|err| ApiError::Network(err.to_string()))?;
        check_empty_status(&mut response)
    }

    fn delete_empty_status(&self, url: &str, token: &str) -> Result<(), ApiError> {
        let auth = self.auth_header(Some(token));
        let mut response = self
            .agent
            .delete(url)
            .header("Authorization", auth.as_ref())
            .call()
            .map_err(|err| ApiError::Network(err.to_string()))?;
        check_empty_status(&mut response)
    }
}

fn check_empty_status(response: &mut ureq::http::Response<ureq::Body>) -> Result<(), ApiError> {
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err(ApiError::Unauthorized);
    }
    if !(200..300).contains(&status) {
        let body_text = response
            .body_mut()
            .with_config()
            .limit(MAX_ERROR_BODY_BYTES)
            .read_to_string()
            .unwrap_or_default();
        return Err(ApiError::Protocol(format!("HTTP {status}: {body_text}")));
    }
    Ok(())
}

fn decode_response<T: DeserializeOwned>(
    response: &mut ureq::http::Response<ureq::Body>,
) -> Result<T, ApiError> {
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err(ApiError::Unauthorized);
    }
    if !(200..300).contains(&status) {
        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_ERROR_BODY_BYTES)
            .read_to_string()
            .unwrap_or_default();
        return Err(ApiError::Protocol(format!("HTTP {status}: {body}")));
    }
    serde_json::from_reader(response.body_mut().as_reader())
        .map_err(|err| ApiError::Protocol(err.to_string()))
}

impl JellyfinClient for HttpJellyfinClient {
    fn get_public_info(&self, server: &ServerProfile) -> Result<ServerInfo, ApiError> {
        let url = format!("{}/System/Info/Public", server.base_url);
        let dto: PublicSystemInfoDto = self.get_json(&url, None)?;
        Ok(dto.into())
    }

    fn get_public_users(&self, server: &ServerProfile) -> Result<Vec<PublicUser>, ApiError> {
        let url = format!("{}/Users/Public", server.base_url);
        let dtos: Vec<PublicUserDto> = self.get_json(&url, None)?;
        Ok(dtos.into_iter().map(PublicUser::from).collect())
    }

    fn authenticate_by_name(
        &self,
        server: &ServerProfile,
        username: &str,
        password: &str,
    ) -> Result<AuthResult, ApiError> {
        let url = format!("{}/Users/AuthenticateByName", server.base_url);
        let req = AuthenticateByNameRequest {
            username,
            pw: password,
        };
        let dto: AuthenticationResultDto = self.post_json(&url, None, &req)?;
        Ok(dto.into())
    }

    fn initiate_quick_connect(
        &self,
        server: &ServerProfile,
    ) -> Result<QuickConnectState, ApiError> {
        let url = format!("{}/QuickConnect/Initiate", server.base_url);
        let dto: QuickConnectDto = self.post_empty(&url, None)?;
        Ok(dto.into())
    }

    fn poll_quick_connect(
        &self,
        server: &ServerProfile,
        secret: &str,
    ) -> Result<QuickConnectState, ApiError> {
        let encoded = urlencoding::encode(secret);
        let url = format!("{}/QuickConnect/Connect?secret={encoded}", server.base_url);
        let dto: QuickConnectDto = self.get_json(&url, None)?;
        Ok(dto.into())
    }

    fn authenticate_quick_connect(
        &self,
        server: &ServerProfile,
        secret: &str,
    ) -> Result<AuthResult, ApiError> {
        let url = format!("{}/Users/AuthenticateWithQuickConnect", server.base_url);
        let req = AuthenticateQuickConnectRequest { secret };
        let dto: AuthenticationResultDto = self.post_json(&url, None, &req)?;
        Ok(dto.into())
    }

    fn get_library_views(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
    ) -> Result<Vec<LibraryView>, ApiError> {
        let url = format!("{}/Users/{}/Views", server.base_url, user_id.0);
        let envelope: ItemsEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(envelope
            .items
            .into_iter()
            .map(BaseItemDto::into_library_view)
            .collect())
    }

    fn get_resume_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        limit: usize,
    ) -> Result<Vec<MediaItem>, ApiError> {
        let url = format!(
            "{}/Users/{}/Items/Resume?Limit={limit}&Recursive=true&Fields=PrimaryImageAspectRatio,BasicSyncInfo&ImageTypeLimit=1&EnableImageTypes=Primary,Backdrop,Thumb&MediaTypes=Video",
            server.base_url, user_id.0
        );
        let envelope: ItemsEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(envelope
            .items
            .into_iter()
            .map(BaseItemDto::into_media_item)
            .collect())
    }

    fn get_next_up(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        limit: usize,
    ) -> Result<Vec<MediaItem>, ApiError> {
        let url = format!(
            "{}/Shows/NextUp?UserId={}&Limit={limit}&Fields=PrimaryImageAspectRatio&ImageTypeLimit=1&EnableImageTypes=Primary,Backdrop,Thumb",
            server.base_url, user_id.0
        );
        let envelope: ItemsEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(envelope
            .items
            .into_iter()
            .map(BaseItemDto::into_media_item)
            .collect())
    }

    fn get_latest_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        parent_id: Option<&ItemId>,
        limit: usize,
    ) -> Result<Vec<MediaItem>, ApiError> {
        let mut url = format!(
            "{}/Users/{}/Items/Latest?Limit={limit}&Fields=PrimaryImageAspectRatio,Overview&ImageTypeLimit=1&EnableImageTypes=Primary,Backdrop,Thumb",
            server.base_url, user_id.0
        );
        if let Some(pid) = parent_id {
            url.push_str("&ParentId=");
            url.push_str(&urlencoding::encode(&pid.0));
        }
        let items: Vec<BaseItemDto> = self.get_json(&url, Some(access_token))?;
        Ok(items
            .into_iter()
            .map(BaseItemDto::into_media_item)
            .collect())
    }

    fn query_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        query: &LibraryQuery,
    ) -> Result<PagedResult<MediaItem>, ApiError> {
        let sort_by = match query.sort_by {
            LibrarySort::Name => "SortName",
            LibrarySort::DateCreated => "DateCreated",
            LibrarySort::PremiereDate => "PremiereDate",
            LibrarySort::CommunityRating => "CommunityRating",
        };
        let sort_order = match query.sort_order {
            SortOrder::Ascending => "Ascending",
            SortOrder::Descending => "Descending",
        };
        let mut url = format!(
            "{}/Users/{}/Items?Recursive=true&StartIndex={}&Limit={}&SortBy={sort_by}&SortOrder={sort_order}&Fields=Overview&ImageTypeLimit=1&EnableImageTypes=Primary,Backdrop,Thumb",
            server.base_url, user_id.0, query.start_index, query.limit
        );
        if !query.include_item_types.is_empty() {
            let mut first = true;
            for kind in &query.include_item_types {
                let Some(label) = (match kind {
                    MediaKind::Movie => Some("Movie"),
                    MediaKind::Series => Some("Series"),
                    MediaKind::Season => Some("Season"),
                    MediaKind::Episode => Some("Episode"),
                    MediaKind::Album => Some("MusicAlbum"),
                    MediaKind::Audio => Some("Audio"),
                    MediaKind::BoxSet => Some("BoxSet"),
                    MediaKind::Playlist => Some("Playlist"),
                    MediaKind::Other => None,
                }) else {
                    continue;
                };
                if first {
                    url.push_str("&IncludeItemTypes=");
                    first = false;
                } else {
                    url.push(',');
                }
                url.push_str(label);
            }
        }
        if let Some(parent_id) = &query.parent_id {
            url.push_str("&ParentId=");
            url.push_str(&urlencoding::encode(&parent_id.0));
        }
        if let Some(term) = &query.search_term
            && !term.trim().is_empty()
        {
            url.push_str("&SearchTerm=");
            url.push_str(&urlencoding::encode(term.trim()));
        }
        if !query.genres.is_empty() {
            url.push_str("&Genres=");
            for (idx, genre) in query.genres.iter().enumerate() {
                if idx > 0 {
                    url.push('|');
                }
                url.push_str(&urlencoding::encode(genre));
            }
        }
        if let Some(played) = query.is_played {
            url.push_str("&IsPlayed=");
            url.push_str(if played { "true" } else { "false" });
        }
        if let Some(favorite) = query.is_favorite {
            url.push_str("&IsFavorite=");
            url.push_str(if favorite { "true" } else { "false" });
        }
        let envelope: ItemsEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(envelope.into_paged_media())
    }

    fn get_item_detail(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        item_id: &ItemId,
    ) -> Result<ItemDetail, ApiError> {
        let url = format!(
            "{}/Users/{}/Items/{}",
            server.base_url, user_id.0, item_id.0
        );
        let dto: BaseItemDto = self.get_json(&url, Some(access_token))?;
        Ok(dto.into_item_detail())
    }

    fn get_seasons(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        series_id: &ItemId,
    ) -> Result<Vec<MediaItem>, ApiError> {
        let url = format!(
            "{}/Shows/{}/Seasons?UserId={}&ImageTypeLimit=1&EnableImageTypes=Primary,Backdrop,Thumb",
            server.base_url, series_id.0, user_id.0
        );
        let envelope: ItemsEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(envelope
            .items
            .into_iter()
            .map(BaseItemDto::into_media_item)
            .collect())
    }

    fn get_episodes(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        series_id: &ItemId,
        season_id: Option<&ItemId>,
    ) -> Result<Vec<MediaItem>, ApiError> {
        let mut url = format!(
            "{}/Shows/{}/Episodes?UserId={}&Fields=Overview&ImageTypeLimit=1&EnableImageTypes=Primary,Backdrop,Thumb",
            server.base_url, series_id.0, user_id.0
        );
        if let Some(season) = season_id {
            url.push_str("&SeasonId=");
            url.push_str(&urlencoding::encode(&season.0));
        }
        let envelope: ItemsEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(envelope
            .items
            .into_iter()
            .map(BaseItemDto::into_media_item)
            .collect())
    }

    fn resolve_playback(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        request: &PlaybackRequest,
    ) -> Result<PlaybackPlan, ApiError> {
        let url = format!(
            "{}/Items/{}/PlaybackInfo",
            server.base_url, request.item_id.0
        );
        let probe_mode = if request.device_profile.strip_embedded_subtitles {
            crate::dto::LiveStreamMode::Probe
        } else {
            crate::dto::LiveStreamMode::AutoOpen
        };
        let req_dto = PlaybackInfoRequestDto::from_request(
            user_id,
            request,
            crate::dto::DirectPlayMode::Allow,
            probe_mode,
        );
        let mut resp: PlaybackInfoResponseDto =
            self.post_json(&url, Some(access_token), &req_dto)?;
        if request.device_profile.strip_embedded_subtitles && resp.needs_embedded_subtitle_remux() {
            let remux_req = PlaybackInfoRequestDto::from_request(
                user_id,
                request,
                crate::dto::DirectPlayMode::RemuxOnly,
                crate::dto::LiveStreamMode::AutoOpen,
            );
            if let Ok(remux_resp) =
                self.post_json::<_, PlaybackInfoResponseDto>(&url, Some(access_token), &remux_req)
                && !remux_resp.media_sources.is_empty()
            {
                resp = remux_resp;
            }
        }
        resp.into_plan(server, access_token, &request.item_id, Vec::new())
            .ok_or_else(|| {
                ApiError::Protocol("PlaybackInfo returned no playable media sources".to_owned())
            })
    }

    fn report_playback_start(
        &self,
        server: &ServerProfile,
        access_token: &str,
        report: &PlaybackReport,
    ) -> Result<(), ApiError> {
        let url = format!("{}/Sessions/Playing", server.base_url);
        let dto = PlaybackReportDto::from(report);
        self.post_no_content(&url, access_token, &dto)
    }

    fn report_playback_progress(
        &self,
        server: &ServerProfile,
        access_token: &str,
        report: &PlaybackReport,
    ) -> Result<(), ApiError> {
        let url = format!("{}/Sessions/Playing/Progress", server.base_url);
        let dto = PlaybackReportDto::from(report);
        self.post_no_content(&url, access_token, &dto)
    }

    fn report_playback_stopped(
        &self,
        server: &ServerProfile,
        access_token: &str,
        report: &PlaybackReport,
    ) -> Result<(), ApiError> {
        let url = format!("{}/Sessions/Playing/Stopped", server.base_url);
        let dto = PlaybackReportDto::from(report);
        self.post_no_content(&url, access_token, &dto)
    }

    fn set_played(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        item_id: &ItemId,
        mark: PlayedMark,
    ) -> Result<(), ApiError> {
        let url = format!(
            "{}/Users/{}/PlayedItems/{}",
            server.base_url, user_id.0, item_id.0
        );
        match mark {
            PlayedMark::Played => self.post_empty_status(&url, access_token),
            PlayedMark::Unplayed => self.delete_empty_status(&url, access_token),
        }
    }

    fn set_favorite(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        item_id: &ItemId,
        mark: FavoriteMark,
    ) -> Result<(), ApiError> {
        let url = format!(
            "{}/Users/{}/FavoriteItems/{}",
            server.base_url, user_id.0, item_id.0
        );
        match mark {
            FavoriteMark::Favorite => self.post_empty_status(&url, access_token),
            FavoriteMark::Unfavorite => self.delete_empty_status(&url, access_token),
        }
    }

    fn get_similar_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        item_id: &ItemId,
        limit: usize,
    ) -> Result<Vec<MediaItem>, ApiError> {
        let url = format!(
            "{}/Items/{}/Similar?UserId={}&Limit={limit}&ImageTypeLimit=1&EnableImageTypes=Primary,Backdrop,Thumb",
            server.base_url, item_id.0, user_id.0
        );
        let envelope: ItemsEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(envelope
            .items
            .into_iter()
            .map(BaseItemDto::into_media_item)
            .collect())
    }

    fn get_person_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        person_id: &ItemId,
        limit: usize,
    ) -> Result<Vec<MediaItem>, ApiError> {
        let url = format!(
            "{}/Users/{}/Items?PersonIds={}&Recursive=true&IncludeItemTypes=Movie,Series&Limit={limit}&ImageTypeLimit=1&EnableImageTypes=Primary,Backdrop,Thumb",
            server.base_url,
            user_id.0,
            urlencoding::encode(&person_id.0)
        );
        let envelope: ItemsEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(envelope
            .items
            .into_iter()
            .map(BaseItemDto::into_media_item)
            .collect())
    }

    fn get_media_segments(
        &self,
        server: &ServerProfile,
        access_token: &str,
        item_id: &ItemId,
    ) -> Result<Vec<MediaSegment>, ApiError> {
        let url = format!("{}/MediaSegments/{}", server.base_url, item_id.0);
        let envelope: MediaSegmentsEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(envelope.items.into_iter().map(MediaSegment::from).collect())
    }

    fn get_admin_capabilities(
        &self,
        server: &ServerProfile,
        access_token: &str,
    ) -> Result<AdminCapabilities, ApiError> {
        let me_url = format!("{}/Users/Me", server.base_url);
        let me: CurrentUserDto = self.get_json(&me_url, Some(access_token))?;
        if !me.policy.is_administrator {
            return Ok(AdminCapabilities {
                is_admin: false,
                server_name: server.name.clone(),
                ..AdminCapabilities::default()
            });
        }
        let info_url = format!("{}/System/Info", server.base_url);
        let info: SystemInfoDto = self.get_json(&info_url, Some(access_token))?;
        let pages_url = format!("{}/web/ConfigurationPages", server.base_url);
        let plugin_pages = self
            .get_json::<Vec<ConfigPageDto>>(&pages_url, Some(access_token))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|p| p.into_plugin_page(server))
            .collect();
        Ok(AdminCapabilities {
            is_admin: true,
            server_name: if info.server_name.is_empty() {
                server.name.clone()
            } else {
                info.server_name
            },
            server_version: info.version,
            operating_system: info
                .operating_system_display_name
                .or(info.operating_system)
                .filter(|s| !s.trim().is_empty()),
            can_restart: info.can_self_restart,
            can_shutdown: info.can_self_restart,
            plugin_pages,
        })
    }

    fn get_admin_sessions(
        &self,
        server: &ServerProfile,
        access_token: &str,
    ) -> Result<Vec<AdminSession>, ApiError> {
        let url = format!("{}/Sessions", server.base_url);
        let sessions: Vec<SessionInfoDto> = self.get_json(&url, Some(access_token))?;
        Ok(sessions.into_iter().map(AdminSession::from).collect())
    }

    fn get_admin_activity(
        &self,
        server: &ServerProfile,
        access_token: &str,
        limit: usize,
    ) -> Result<Vec<AdminActivityEntry>, ApiError> {
        let url = format!(
            "{}/System/ActivityLog/Entries?StartIndex=0&Limit={}",
            server.base_url,
            limit.max(1)
        );
        let env: ActivityLogEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(env
            .items
            .into_iter()
            .map(AdminActivityEntry::from)
            .collect())
    }

    fn get_scheduled_tasks(
        &self,
        server: &ServerProfile,
        access_token: &str,
    ) -> Result<Vec<AdminScheduledTask>, ApiError> {
        let url = format!("{}/ScheduledTasks?IsHidden=false", server.base_url);
        let tasks: Vec<ScheduledTaskDto> = self.get_json(&url, Some(access_token))?;
        Ok(tasks.into_iter().map(AdminScheduledTask::from).collect())
    }

    fn start_scheduled_task(
        &self,
        server: &ServerProfile,
        access_token: &str,
        task_id: &str,
    ) -> Result<(), ApiError> {
        let url = format!(
            "{}/ScheduledTasks/Running/{}",
            server.base_url,
            urlencoding::encode(task_id)
        );
        self.post_empty_status(&url, access_token)
    }

    fn stop_scheduled_task(
        &self,
        server: &ServerProfile,
        access_token: &str,
        task_id: &str,
    ) -> Result<(), ApiError> {
        let url = format!(
            "{}/ScheduledTasks/Running/{}",
            server.base_url,
            urlencoding::encode(task_id)
        );
        self.delete_empty_status(&url, access_token)
    }

    fn get_virtual_folders(
        &self,
        server: &ServerProfile,
        access_token: &str,
    ) -> Result<Vec<AdminVirtualFolder>, ApiError> {
        let url = format!("{}/Library/VirtualFolders", server.base_url);
        let folders: Vec<VirtualFolderDto> = self.get_json(&url, Some(access_token))?;
        Ok(folders.into_iter().map(AdminVirtualFolder::from).collect())
    }

    fn refresh_all_libraries(
        &self,
        server: &ServerProfile,
        access_token: &str,
    ) -> Result<(), ApiError> {
        let url = format!("{}/Library/Refresh", server.base_url);
        self.post_empty_status(&url, access_token)
    }

    fn get_plugins(
        &self,
        server: &ServerProfile,
        access_token: &str,
    ) -> Result<Vec<AdminPlugin>, ApiError> {
        let url = format!("{}/Plugins", server.base_url);
        let plugins: Vec<PluginInfoDto> = self.get_json(&url, Some(access_token))?;
        Ok(plugins.into_iter().map(AdminPlugin::from).collect())
    }

    fn restart_server(&self, server: &ServerProfile, access_token: &str) -> Result<(), ApiError> {
        let url = format!("{}/System/Restart", server.base_url);
        self.post_empty_status(&url, access_token)
    }

    fn stop_session_playback(
        &self,
        server: &ServerProfile,
        access_token: &str,
        session_id: &str,
    ) -> Result<(), ApiError> {
        let url = format!(
            "{}/Sessions/{}/Playing/Stop",
            server.base_url,
            urlencoding::encode(session_id)
        );
        self.post_empty_status(&url, access_token)
    }

    fn send_session_message(
        &self,
        server: &ServerProfile,
        access_token: &str,
        session_id: &str,
        header: &str,
        text: &str,
    ) -> Result<(), ApiError> {
        let url = format!(
            "{}/Sessions/{}/Message",
            server.base_url,
            urlencoding::encode(session_id)
        );
        let body = SessionMessageRequest {
            header,
            text,
            timeout_ms: 8000,
        };
        self.post_no_content(&url, access_token, &body)
    }

    fn get_server_logs(
        &self,
        server: &ServerProfile,
        access_token: &str,
    ) -> Result<Vec<AdminLogFile>, ApiError> {
        let url = format!("{}/System/Logs", server.base_url);
        let logs: Vec<LogFileDto> = self.get_json(&url, Some(access_token))?;
        Ok(logs.into_iter().map(AdminLogFile::from).collect())
    }

    fn get_server_log_content(
        &self,
        server: &ServerProfile,
        access_token: &str,
        name: &str,
    ) -> Result<String, ApiError> {
        const MAX_LOG_BYTES: usize = 256 * 1024;
        let url = format!(
            "{}/System/Logs/Log?name={}",
            server.base_url,
            urlencoding::encode(name)
        );
        let auth = self.auth_header(Some(access_token));
        let mut resp = self
            .agent
            .get(&url)
            .header("Authorization", auth.as_ref())
            .call()
            .map_err(|err| ApiError::Network(err.to_string()))?;
        let status = resp.status().as_u16();
        if status == 401 || status == 403 {
            return Err(ApiError::Unauthorized);
        }
        let mut ring = Vec::new();
        let mut buf = [0_u8; 8192];
        let mut total_bytes: usize = 0;
        let mut reader = resp.body_mut().as_reader();
        loop {
            let n = std::io::Read::read(&mut reader, &mut buf)
                .map_err(|err| ApiError::Network(err.to_string()))?;
            if n == 0 {
                break;
            }
            total_bytes = total_bytes.saturating_add(n);
            if let Some(chunk) = buf.get(..n) {
                ring.extend_from_slice(chunk);
            }
            if ring.len() > MAX_LOG_BYTES.saturating_mul(2) {
                let drop_n = ring.len().saturating_sub(MAX_LOG_BYTES);
                ring.drain(..drop_n);
            }
        }
        if ring.len() > MAX_LOG_BYTES {
            let drop_n = ring.len().saturating_sub(MAX_LOG_BYTES);
            ring.drain(..drop_n);
        }
        let text = String::from_utf8_lossy(&ring).into_owned();
        if !(200..300).contains(&status) {
            return Err(ApiError::Protocol(format!("HTTP {status}: {text}")));
        }
        if total_bytes <= MAX_LOG_BYTES {
            return Ok(text);
        }
        Ok(format!("... (showing last 256 KB)\n{text}"))
    }

    fn get_admin_users(
        &self,
        server: &ServerProfile,
        access_token: &str,
    ) -> Result<Vec<AdminUser>, ApiError> {
        let url = format!("{}/Users", server.base_url);
        let users: Vec<AdminUserDto> = self.get_json(&url, Some(access_token))?;
        Ok(users.into_iter().map(AdminUser::from).collect())
    }

    fn get_admin_devices(
        &self,
        server: &ServerProfile,
        access_token: &str,
    ) -> Result<Vec<AdminDevice>, ApiError> {
        let url = format!("{}/Devices", server.base_url);
        let env: DevicesEnvelopeDto = self.get_json(&url, Some(access_token))?;
        Ok(env.items.into_iter().map(AdminDevice::from).collect())
    }

    fn delete_admin_device(
        &self,
        server: &ServerProfile,
        access_token: &str,
        device_id: &str,
    ) -> Result<(), ApiError> {
        let url = format!(
            "{}/Devices?id={}",
            server.base_url,
            urlencoding::encode(device_id)
        );
        self.delete_empty_status(&url, access_token)
    }

    fn create_admin_user(
        &self,
        server: &ServerProfile,
        access_token: &str,
        name: &str,
        password: &str,
    ) -> Result<AdminUser, ApiError> {
        #[derive(serde::Serialize)]
        #[serde(rename_all = "PascalCase")]
        struct CreateUserReq<'a> {
            name: &'a str,
            password: &'a str,
        }
        let url = format!("{}/Users/New", server.base_url);
        let dto: AdminUserDto =
            self.post_json(&url, Some(access_token), &CreateUserReq { name, password })?;
        Ok(AdminUser::from(dto))
    }

    fn delete_admin_user(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
    ) -> Result<(), ApiError> {
        let url = format!(
            "{}/Users/{}",
            server.base_url,
            urlencoding::encode(&user_id.0)
        );
        self.delete_empty_status(&url, access_token)
    }

    fn update_admin_user_policy(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        policy: AdminUserPolicyUpdate,
    ) -> Result<(), ApiError> {
        let user_url = format!(
            "{}/Users/{}",
            server.base_url,
            urlencoding::encode(&user_id.0)
        );
        let user_json: serde_json::Value = self.get_json(&user_url, Some(access_token))?;
        let mut policy_obj = user_json
            .get("Policy")
            .and_then(serde_json::Value::as_object)
            .cloned()
            .ok_or_else(|| {
                ApiError::Protocol("missing Policy object in user response".to_owned())
            })?;
        policy_obj.insert(
            "IsAdministrator".to_owned(),
            serde_json::Value::Bool(policy.is_admin),
        );
        policy_obj.insert(
            "IsDisabled".to_owned(),
            serde_json::Value::Bool(policy.is_disabled),
        );
        let policy_url = format!("{user_url}/Policy");
        self.post_no_content(
            &policy_url,
            access_token,
            &serde_json::Value::Object(policy_obj),
        )
    }

    fn reset_admin_user_password(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        new_password: &str,
    ) -> Result<(), ApiError> {
        #[derive(serde::Serialize)]
        #[serde(rename_all = "PascalCase")]
        struct ClearPasswordReq {
            reset_password: bool,
        }
        #[derive(serde::Serialize)]
        #[serde(rename_all = "PascalCase")]
        struct SetPasswordReq<'a> {
            current_pw: &'a str,
            new_pw: &'a str,
            reset_password: bool,
        }
        let url = format!(
            "{}/Users/Password?userId={}",
            server.base_url,
            urlencoding::encode(&user_id.0)
        );
        self.post_no_content(
            &url,
            access_token,
            &ClearPasswordReq {
                reset_password: true,
            },
        )?;
        if !new_password.is_empty() {
            self.post_no_content(
                &url,
                access_token,
                &SetPasswordReq {
                    current_pw: "",
                    new_pw: new_password,
                    reset_password: false,
                },
            )?;
        }
        Ok(())
    }

    fn shutdown_server(&self, server: &ServerProfile, access_token: &str) -> Result<(), ApiError> {
        let url = format!("{}/System/Shutdown", server.base_url);
        self.post_empty_status(&url, access_token)
    }

    fn refresh_item_metadata(
        &self,
        server: &ServerProfile,
        access_token: &str,
        item_id: &ItemId,
    ) -> Result<(), ApiError> {
        let url = format!(
            "{}/Items/{}/Refresh?MetadataRefreshMode=Default&ImageRefreshMode=Default&ReplaceAllMetadata=false&ReplaceAllImages=false",
            server.base_url,
            urlencoding::encode(&item_id.0)
        );
        self.post_empty_status(&url, access_token)
    }

    fn create_playlist(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        name: &str,
        item_ids: &[ItemId],
    ) -> Result<ItemId, ApiError> {
        #[derive(serde::Serialize)]
        #[serde(rename_all = "PascalCase")]
        struct CreatePlaylistReq<'a> {
            name: &'a str,
            ids: Vec<&'a str>,
            user_id: &'a str,
        }
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct CreatePlaylistResp {
            id: String,
        }
        let url = format!("{}/Playlists", server.base_url);
        let body = CreatePlaylistReq {
            name,
            ids: item_ids.iter().map(|i| i.0.as_str()).collect(),
            user_id: &user_id.0,
        };
        let resp: CreatePlaylistResp = self.post_json(&url, Some(access_token), &body)?;
        Ok(ItemId(resp.id))
    }

    fn add_to_playlist(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        playlist_id: &ItemId,
        item_ids: &[ItemId],
    ) -> Result<(), ApiError> {
        let ids_csv: String = item_ids
            .iter()
            .map(|i| urlencoding::encode(&i.0).into_owned())
            .collect::<Vec<_>>()
            .join(",");
        let url = format!(
            "{}/Playlists/{}/Items?ids={ids_csv}&userId={}",
            server.base_url,
            urlencoding::encode(&playlist_id.0),
            urlencoding::encode(&user_id.0)
        );
        self.post_empty_status(&url, access_token)
    }
}
