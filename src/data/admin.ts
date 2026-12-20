import type { FinshSession } from "finsh-native";
import { call } from "./bridge";

export interface AdminPluginPage {
  name: string;
  displayName: string;
  menuSection?: string;
  menuIcon?: string;
  pluginId?: string;
  enableInMainMenu: boolean;
  webUrl: string;
}

export interface AdminCapabilities {
  isAdmin: boolean;
  serverName: string;
  serverVersion: string;
  operatingSystem?: string;
  canRestart: boolean;
  canShutdown: boolean;
  pluginPages: AdminPluginPage[];
}

export interface AdminSession {
  id: string;
  userName?: string;
  client: string;
  deviceName: string;
  nowPlayingTitle?: string;
  nowPlayingSubtitle?: string;
  playMethod?: string;
  isPaused: boolean;
  positionMs: number;
  runtimeMs?: number;
  lastActivityDate?: string;
}

export interface AdminActivityEntry {
  id: number;
  name: string;
  shortOverview?: string;
  severity: string;
  date: string;
  kind: string;
}

export interface AdminScheduledTask {
  id: string;
  name: string;
  category: string;
  description?: string;
  state: string;
  currentProgressPercent?: number;
  lastExecutionStatus?: string;
  lastExecutionEnd?: string;
}

export interface AdminVirtualFolder {
  name: string;
  itemId?: string;
  collectionType?: string;
  locations: string[];
  refreshStatus?: string;
  refreshProgress?: number;
}

export interface AdminPlugin {
  id: string;
  name: string;
  version: string;
  status: string;
  description?: string;
}

export interface AdminLogFile {
  name: string;
  sizeBytes: number;
  dateModified: string;
}

export interface AdminUser {
  id: string;
  name: string;
  isAdmin: boolean;
  isDisabled: boolean;
  lastActivityDate?: string;
  primaryImageTag?: string;
}

export interface AdminDevice {
  id: string;
  name: string;
  appName: string;
  appVersion: string;
  lastUserName?: string;
  dateLastActivity?: string;
}

export interface AdminDashboard {
  capabilities: AdminCapabilities;
  sessions: AdminSession[];
  activity: AdminActivityEntry[];
  tasks: AdminScheduledTask[];
  libraries: AdminVirtualFolder[];
  plugins: AdminPlugin[];
}

interface WirePluginPage {
  name: string;
  display_name: string;
  menu_section?: string | null;
  menu_icon?: string | null;
  plugin_id?: string | null;
  enable_in_main_menu: boolean;
  web_url: string;
}

interface WireCapabilities {
  is_admin: boolean;
  server_name: string;
  server_version: string;
  operating_system?: string | null;
  can_restart: boolean;
  can_shutdown: boolean;
  plugin_pages: WirePluginPage[];
}

interface WireSession {
  id: string;
  user_name?: string | null;
  client: string;
  device_name: string;
  now_playing_title?: string | null;
  now_playing_subtitle?: string | null;
  play_method?: string | null;
  is_paused: boolean;
  position_ms: number;
  runtime_ms?: number | null;
  last_activity_date?: string | null;
}

interface WireActivity {
  id: number;
  name: string;
  short_overview?: string | null;
  severity: string;
  date: string;
  kind: string;
}

interface WireTask {
  id: string;
  name: string;
  category: string;
  description?: string | null;
  state: string;
  current_progress_percent?: number | null;
  last_execution_status?: string | null;
  last_execution_end?: string | null;
}

interface WireFolder {
  name: string;
  item_id?: string | null;
  collection_type?: string | null;
  locations: string[];
  refresh_status?: string | null;
  refresh_progress?: number | null;
}

interface WirePlugin {
  id: string;
  name: string;
  version: string;
  status: string;
  description?: string | null;
}

interface WireLogFile {
  name: string;
  size_bytes: number;
  date_modified: string;
}

interface WireAdminUser {
  id: string;
  name: string;
  is_admin: boolean;
  is_disabled: boolean;
  last_activity_date?: string | null;
  primary_image_tag?: string | null;
}

interface WireAdminDevice {
  id: string;
  name: string;
  app_name: string;
  app_version: string;
  last_user_name?: string | null;
  date_last_activity?: string | null;
}

interface WireDashboard {
  capabilities: WireCapabilities;
  sessions: WireSession[];
  activity: WireActivity[];
  tasks: WireTask[];
  libraries: WireFolder[];
  plugins: WirePlugin[];
}

const toCapabilities = (w: WireCapabilities): AdminCapabilities => ({
  isAdmin: w.is_admin,
  serverName: w.server_name,
  serverVersion: w.server_version,
  operatingSystem: w.operating_system ?? undefined,
  canRestart: w.can_restart,
  canShutdown: w.can_shutdown,
  pluginPages: w.plugin_pages.map((p) => ({
    name: p.name,
    displayName: p.display_name,
    menuSection: p.menu_section ?? undefined,
    menuIcon: p.menu_icon ?? undefined,
    pluginId: p.plugin_id ?? undefined,
    enableInMainMenu: p.enable_in_main_menu,
    webUrl: p.web_url,
  })),
});

const toDashboard = (w: WireDashboard): AdminDashboard => ({
  capabilities: toCapabilities(w.capabilities),
  sessions: w.sessions.map((s) => ({
    id: s.id,
    userName: s.user_name ?? undefined,
    client: s.client,
    deviceName: s.device_name,
    nowPlayingTitle: s.now_playing_title ?? undefined,
    nowPlayingSubtitle: s.now_playing_subtitle ?? undefined,
    playMethod: s.play_method ?? undefined,
    isPaused: s.is_paused,
    positionMs: s.position_ms,
    runtimeMs: s.runtime_ms ?? undefined,
    lastActivityDate: s.last_activity_date ?? undefined,
  })),
  activity: w.activity.map((a) => ({
    id: a.id,
    name: a.name,
    shortOverview: a.short_overview ?? undefined,
    severity: a.severity,
    date: a.date,
    kind: a.kind,
  })),
  tasks: w.tasks.map((t) => ({
    id: t.id,
    name: t.name,
    category: t.category,
    description: t.description ?? undefined,
    state: t.state,
    currentProgressPercent: t.current_progress_percent ?? undefined,
    lastExecutionStatus: t.last_execution_status ?? undefined,
    lastExecutionEnd: t.last_execution_end ?? undefined,
  })),
  libraries: w.libraries.map((f) => ({
    name: f.name,
    itemId: f.item_id ?? undefined,
    collectionType: f.collection_type ?? undefined,
    locations: f.locations,
    refreshStatus: f.refresh_status ?? undefined,
    refreshProgress: f.refresh_progress ?? undefined,
  })),
  plugins: w.plugins.map((p) => ({
    id: p.id,
    name: p.name,
    version: p.version,
    status: p.status,
    description: p.description ?? undefined,
  })),
});

export function adminApi(session: FinshSession) {
  return {
    capabilities: async (): Promise<AdminCapabilities> => toCapabilities(await call<WireCapabilities>(session.adminCapabilitiesJson())),
    dashboard: async (activityLimit = 25): Promise<AdminDashboard> =>
      toDashboard(await call<WireDashboard>(session.adminDashboardJson(activityLimit))),
    startTask: async (taskId: string): Promise<void> => {
      await call(session.adminStartTaskJson(taskId));
    },
    stopTask: async (taskId: string): Promise<void> => {
      await call(session.adminStopTaskJson(taskId));
    },
    refreshLibraries: async (): Promise<void> => {
      await call(session.adminRefreshLibrariesJson());
    },
    restartServer: async (): Promise<void> => {
      await call(session.adminRestartServerJson());
    },
    shutdownServer: async (): Promise<void> => {
      await call(session.adminShutdownServerJson());
    },
    createUser: async (name: string, password: string): Promise<AdminUser> => {
      const u = await call<WireAdminUser>(session.adminCreateUserJson(name, password));
      return {
        id: u.id,
        name: u.name,
        isAdmin: u.is_admin,
        isDisabled: u.is_disabled,
        lastActivityDate: u.last_activity_date ?? undefined,
        primaryImageTag: u.primary_image_tag ?? undefined,
      };
    },
    deleteUser: async (userId: string): Promise<void> => {
      await call(session.adminDeleteUserJson(userId));
    },
    updateUserPolicy: async (userId: string, isAdmin: boolean, isDisabled: boolean): Promise<void> => {
      await call(
        session.adminUpdateUserPolicyJson(
          userId,
          JSON.stringify({ is_admin: isAdmin, is_disabled: isDisabled }),
        ),
      );
    },
    resetUserPassword: async (userId: string, newPassword: string): Promise<void> => {
      await call(session.adminResetUserPasswordJson(userId, newPassword));
    },
    stopSession: async (sessionId: string): Promise<void> => {
      await call(session.adminStopSessionJson(sessionId));
    },
    sendMessage: async (sessionId: string, header: string, text: string): Promise<void> => {
      await call(session.adminSendMessageJson(sessionId, header, text));
    },
    logs: async (): Promise<AdminLogFile[]> =>
      (await call<WireLogFile[]>(session.adminLogsJson())).map((l) => ({
        name: l.name,
        sizeBytes: l.size_bytes,
        dateModified: l.date_modified,
      })),
    logContent: async (name: string): Promise<string> => call<string>(session.adminLogContentJson(name)),
    users: async (): Promise<AdminUser[]> =>
      (await call<WireAdminUser[]>(session.adminUsersJson())).map((u) => ({
        id: u.id,
        name: u.name,
        isAdmin: u.is_admin,
        isDisabled: u.is_disabled,
        lastActivityDate: u.last_activity_date ?? undefined,
        primaryImageTag: u.primary_image_tag ?? undefined,
      })),
    devices: async (): Promise<AdminDevice[]> =>
      (await call<WireAdminDevice[]>(session.adminDevicesJson())).map((d) => ({
        id: d.id,
        name: d.name,
        appName: d.app_name,
        appVersion: d.app_version,
        lastUserName: d.last_user_name ?? undefined,
        dateLastActivity: d.date_last_activity ?? undefined,
      })),
    deleteDevice: async (deviceId: string): Promise<void> => {
      await call(session.adminDeleteDeviceJson(deviceId));
    },
    refreshItem: async (itemId: string): Promise<void> => {
      await call(session.adminRefreshItemJson(itemId));
    },
  };
}
