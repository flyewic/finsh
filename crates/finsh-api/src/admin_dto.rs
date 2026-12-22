//! Jellyfin Admin API wire DTOs (PascalCase JSON) and conversions into `finsh-core`.

use finsh_core::{
    AdminActivityEntry, AdminDevice, AdminLogFile, AdminPlugin, AdminPluginPage,
    AdminScheduledTask, AdminSession, AdminUser, AdminVirtualFolder, ServerProfile, ticks_to_ms,
};
use serde::{Deserialize, Serialize};

use crate::dto::{deserialize_null_default, deserialize_opt_ticks};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct CurrentUserDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) policy: UserPolicyDto,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct UserPolicyDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) is_administrator: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct SystemInfoDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) server_name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) version: String,
    #[serde(default)]
    pub(crate) operating_system_display_name: Option<String>,
    #[serde(default)]
    pub(crate) operating_system: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) can_self_restart: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ConfigPageDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) display_name: Option<String>,
    #[serde(default)]
    pub(crate) menu_section: Option<String>,
    #[serde(default)]
    pub(crate) menu_icon: Option<String>,
    #[serde(default)]
    pub(crate) plugin_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) enable_in_main_menu: bool,
}

impl ConfigPageDto {
    pub(crate) fn into_plugin_page(self, server: &ServerProfile) -> Option<AdminPluginPage> {
        let slug = self.name.trim().to_owned();
        if slug.is_empty() {
            return None;
        }
        let display_name = self
            .display_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| slug.clone());
        let web_url = format!(
            "{}/web/index.html#!/configurationpage?name={}",
            server.base_url,
            urlencoding::encode(&slug)
        );
        Some(AdminPluginPage {
            name: slug,
            display_name,
            menu_section: self.menu_section.filter(|s| !s.trim().is_empty()),
            menu_icon: self.menu_icon.filter(|s| !s.trim().is_empty()),
            plugin_id: self.plugin_id.filter(|s| !s.trim().is_empty()),
            enable_in_main_menu: self.enable_in_main_menu,
            web_url,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct SessionInfoDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) user_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) client: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) device_name: String,
    #[serde(default)]
    pub(crate) last_activity_date: Option<String>,
    #[serde(default)]
    pub(crate) now_playing_item: Option<NowPlayingItemDto>,
    #[serde(default)]
    pub(crate) play_state: Option<SessionPlayStateDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct NowPlayingItemDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) series_name: Option<String>,
    #[serde(default)]
    pub(crate) production_year: Option<u16>,
    #[serde(default, deserialize_with = "deserialize_opt_ticks")]
    pub(crate) run_time_ticks: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct SessionPlayStateDto {
    #[serde(default, deserialize_with = "deserialize_opt_ticks")]
    pub(crate) position_ticks: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) is_paused: bool,
    #[serde(default)]
    pub(crate) play_method: Option<String>,
}

impl From<SessionInfoDto> for AdminSession {
    fn from(dto: SessionInfoDto) -> Self {
        let (now_playing_title, now_playing_subtitle, runtime_ms) = match dto.now_playing_item {
            Some(item) => {
                let subtitle = item
                    .series_name
                    .or_else(|| item.production_year.map(|y| y.to_string()));
                (
                    (!item.name.is_empty()).then_some(item.name),
                    subtitle,
                    item.run_time_ticks.map(ticks_to_ms),
                )
            }
            None => (None, None, None),
        };
        let (position_ms, is_paused, play_method) = match dto.play_state {
            Some(ps) => (
                ps.position_ticks.map_or(0, ticks_to_ms),
                ps.is_paused,
                ps.play_method,
            ),
            None => (0, false, None),
        };
        Self {
            id: dto.id,
            user_name: dto.user_name.filter(|s| !s.trim().is_empty()),
            client: dto.client,
            device_name: dto.device_name,
            now_playing_title,
            now_playing_subtitle,
            play_method,
            is_paused,
            position_ms,
            runtime_ms,
            last_activity_date: dto.last_activity_date,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ActivityLogEnvelopeDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) items: Vec<ActivityEntryDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ActivityEntryDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) short_overview: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) severity: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) date: String,
    #[serde(
        rename = "Type",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    pub(crate) kind: String,
}

impl From<ActivityEntryDto> for AdminActivityEntry {
    fn from(dto: ActivityEntryDto) -> Self {
        Self {
            id: dto.id,
            name: dto.name,
            short_overview: dto.short_overview.filter(|s| !s.trim().is_empty()),
            severity: if dto.severity.is_empty() {
                "Information".to_owned()
            } else {
                dto.severity
            },
            date: dto.date,
            kind: dto.kind,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ScheduledTaskDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) id: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) category: String,
    #[serde(default)]
    pub(crate) description: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) state: String,
    #[serde(default)]
    pub(crate) current_progress_percentage: Option<f32>,
    #[serde(default)]
    pub(crate) last_execution_result: Option<TaskExecutionResultDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct TaskExecutionResultDto {
    #[serde(default)]
    pub(crate) status: Option<String>,
    #[serde(default)]
    pub(crate) end_time_utc: Option<String>,
}

impl From<ScheduledTaskDto> for AdminScheduledTask {
    fn from(dto: ScheduledTaskDto) -> Self {
        let (last_execution_status, last_execution_end) = match dto.last_execution_result {
            Some(res) => (res.status, res.end_time_utc),
            None => (None, None),
        };
        Self {
            id: dto.id,
            name: dto.name,
            category: if dto.category.is_empty() {
                "General".to_owned()
            } else {
                dto.category
            },
            description: dto.description.filter(|s| !s.trim().is_empty()),
            state: if dto.state.is_empty() {
                "Idle".to_owned()
            } else {
                dto.state
            },
            current_progress_percent: dto.current_progress_percentage,
            last_execution_status,
            last_execution_end,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct VirtualFolderDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) item_id: Option<String>,
    #[serde(default)]
    pub(crate) collection_type: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) locations: Vec<String>,
    #[serde(default)]
    pub(crate) refresh_status: Option<String>,
    #[serde(default)]
    pub(crate) refresh_progress: Option<f32>,
}

impl From<VirtualFolderDto> for AdminVirtualFolder {
    fn from(dto: VirtualFolderDto) -> Self {
        Self {
            name: dto.name,
            item_id: dto.item_id,
            collection_type: dto.collection_type,
            locations: dto.locations,
            refresh_status: dto.refresh_status,
            refresh_progress: dto.refresh_progress,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct PluginInfoDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) id: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) version: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) description: Option<String>,
}

impl From<PluginInfoDto> for AdminPlugin {
    fn from(dto: PluginInfoDto) -> Self {
        Self {
            id: dto.id,
            name: dto.name,
            version: dto.version,
            status: if dto.status.is_empty() {
                "Active".to_owned()
            } else {
                dto.status
            },
            description: dto.description.filter(|s| !s.trim().is_empty()),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct SessionMessageRequest<'a> {
    pub(crate) header: &'a str,
    pub(crate) text: &'a str,
    pub(crate) timeout_ms: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct LogFileDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) size: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) date_modified: String,
}

impl From<LogFileDto> for AdminLogFile {
    fn from(dto: LogFileDto) -> Self {
        Self {
            name: dto.name,
            size_bytes: dto.size,
            date_modified: dto.date_modified,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct AdminUserDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) id: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) last_activity_date: Option<String>,
    #[serde(default)]
    pub(crate) primary_image_tag: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) policy: AdminUserPolicyDto,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct AdminUserPolicyDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) is_administrator: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) is_disabled: bool,
}

impl From<AdminUserDto> for AdminUser {
    fn from(dto: AdminUserDto) -> Self {
        Self {
            id: dto.id,
            name: dto.name,
            is_admin: dto.policy.is_administrator,
            is_disabled: dto.policy.is_disabled,
            last_activity_date: dto.last_activity_date,
            primary_image_tag: dto.primary_image_tag,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct DevicesEnvelopeDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) items: Vec<DeviceInfoDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct DeviceInfoDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) id: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) app_name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) app_version: String,
    #[serde(default)]
    pub(crate) last_user_name: Option<String>,
    #[serde(default)]
    pub(crate) date_last_activity: Option<String>,
}

impl From<DeviceInfoDto> for AdminDevice {
    fn from(dto: DeviceInfoDto) -> Self {
        Self {
            id: dto.id,
            name: dto.name,
            app_name: dto.app_name,
            app_version: dto.app_version,
            last_user_name: dto.last_user_name.filter(|s| !s.trim().is_empty()),
            date_last_activity: dto.date_last_activity,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct CreateUserReq<'a> {
    pub(crate) name: &'a str,
    pub(crate) password: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ClearPasswordReq {
    pub(crate) reset_password: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct SetPasswordReq<'a> {
    pub(crate) current_pw: &'a str,
    pub(crate) new_pw: &'a str,
    pub(crate) reset_password: bool,
}
