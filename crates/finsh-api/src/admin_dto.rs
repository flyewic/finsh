//! Jellyfin Admin API wire DTOs (PascalCase JSON) and conversions into `finsh-core`.

use finsh_core::{
    AdminActivityEntry, AdminPlugin, AdminPluginPage, AdminScheduledTask, AdminSession,
    AdminVirtualFolder, ServerProfile, ticks_to_ms,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct CurrentUserDto {
    #[serde(default)]
    pub(crate) policy: UserPolicyDto,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct UserPolicyDto {
    #[serde(default)]
    pub(crate) is_administrator: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct SystemInfoDto {
    #[serde(default)]
    pub(crate) server_name: String,
    #[serde(default)]
    pub(crate) version: String,
    #[serde(default)]
    pub(crate) operating_system_display_name: Option<String>,
    #[serde(default)]
    pub(crate) operating_system: Option<String>,
    #[serde(default)]
    pub(crate) can_self_restart: bool,
    #[serde(default)]
    pub(crate) supports_library_monitor: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ConfigPageDto {
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) display_name: Option<String>,
    #[serde(default)]
    pub(crate) menu_section: Option<String>,
    #[serde(default)]
    pub(crate) menu_icon: Option<String>,
    #[serde(default)]
    pub(crate) plugin_id: Option<String>,
    #[serde(default)]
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
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) user_name: Option<String>,
    #[serde(default)]
    pub(crate) client: String,
    #[serde(default)]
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
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) series_name: Option<String>,
    #[serde(default)]
    pub(crate) production_year: Option<u16>,
    #[serde(default)]
    pub(crate) run_time_ticks: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct SessionPlayStateDto {
    #[serde(default)]
    pub(crate) position_ticks: Option<u64>,
    #[serde(default)]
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
    #[serde(default)]
    pub(crate) items: Vec<ActivityEntryDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct ActivityEntryDto {
    #[serde(default)]
    pub(crate) id: u64,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) short_overview: Option<String>,
    #[serde(default)]
    pub(crate) severity: String,
    #[serde(default)]
    pub(crate) date: String,
    #[serde(rename = "Type", default)]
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
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) category: String,
    #[serde(default)]
    pub(crate) description: Option<String>,
    #[serde(default)]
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
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) item_id: Option<String>,
    #[serde(default)]
    pub(crate) collection_type: Option<String>,
    #[serde(default)]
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
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) version: String,
    #[serde(default)]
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
