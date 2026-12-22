import { cleanup, computed, openUrl, type Resource, resource, Scroll, signal, Text, View } from "nsh";
import type { AdminDashboard, AdminDevice, AdminLogFile, AdminScheduledTask, AdminUser } from "../data/admin";
import { createAction } from "../data/async";
import { errorText } from "../data/bridge";
import { clock, formatBytes, isSafeHttpUrl } from "../format";
import { admin } from "../integrations";
import { scale } from "../layout";
import { accounts, isActive, username } from "../store";
import { pageInset } from "../theme";
import { Button } from "../ui/Button";
import { ConfirmButton } from "../ui/ConfirmButton";
import { Field } from "../ui/Field";
import { CardGroup, KeyValueRow } from "../ui/Group";
import { Notice } from "../ui/Notice";
import { OptionSwitch } from "../ui/OptionSwitch";
import { Empty, Page } from "../ui/Page";
import { ErrorState, LoadingState } from "../ui/Status";

type AdminTab = "overview" | "tasks" | "libraries" | "users" | "logs" | "plugins";

const ADMIN_TABS: { value: AdminTab; label: string }[] = [
  { value: "overview", label: "Overview" },
  { value: "tasks", label: "Tasks" },
  { value: "libraries", label: "Libraries" },
  { value: "users", label: "Users & Devices" },
  { value: "logs", label: "Logs" },
  { value: "plugins", label: "Plugins" },
];

function Badge(props: { label: string; tone?: "default" | "primary" | "success" | "warning" | "destructive" }) {
  const toneClass = () =>
    props.tone === "primary"
      ? "text-primary"
      : props.tone === "success"
        ? "text-success"
        : props.tone === "warning"
          ? "text-warning"
          : props.tone === "destructive"
            ? "text-destructive"
            : "text-muted-foreground";
  return (
    <View class="rounded-sm bg-muted px-2 py-0.5">
      <Text class={`text-xs font-medium ${toneClass()}`}>{props.label}</Text>
    </View>
  );
}

function groupTasksByCategory(tasks: AdminScheduledTask[]): [string, AdminScheduledTask[]][] {
  const map = new Map<string, AdminScheduledTask[]>();
  for (const task of tasks) {
    const list = map.get(task.category) ?? [];
    list.push(task);
    map.set(task.category, list);
  }
  return Array.from(map.entries()).sort(([a], [b]) => a.localeCompare(b));
}

function OverviewTab(props: {
  data: AdminDashboard;
  busy: boolean;
  onScanAll: () => void;
  onRestart: () => void;
  onShutdown: () => void;
  onStopSession: (id: string) => void;
}) {
  const playing = () => props.data.sessions.filter((s) => s.nowPlayingTitle);
  return (
    <View class="gap-6">
      <CardGroup title="Server">
        <KeyValueRow label="Name" value={props.data.capabilities.serverName} />
        <View class="h-px bg-border-strong" />
        <KeyValueRow label="Version" value={props.data.capabilities.serverVersion || "Unknown"} />
        <If when={props.data.capabilities.operatingSystem}>
          {(os) => (
            <View>
              <View class="h-px bg-border-strong" />
              <KeyValueRow label="Host OS" value={os()} />
            </View>
          )}
        </If>
        <View class="h-px bg-border-strong" />
        <View class="flex-row flex-wrap items-center gap-2 py-3">
          <Button
            variant="primary"
            icon="refresh"
            label="Scan All Libraries"
            busy={props.busy}
            onPress={props.onScanAll}
          />
          <If when={props.data.capabilities.canRestart}>
            <ConfirmButton
              variant="ghost"
              label="Restart Server"
              confirmLabel="Confirm Restart"
              busy={props.busy}
              onConfirm={props.onRestart}
            />
          </If>
          <If when={props.data.capabilities.canShutdown}>
            <ConfirmButton
              variant="ghost"
              label="Shut Down Server"
              confirmLabel="Confirm Shut Down"
              busy={props.busy}
              onConfirm={props.onShutdown}
            />
          </If>
        </View>
      </CardGroup>

      <CardGroup title="Active Sessions" detail={`${playing().length} playing · ${props.data.sessions.length} connected`}>
        <If
          when={props.data.sessions.length > 0}
          else={
            <View class="py-4">
              <Text class="text-sm text-muted-foreground">No active client sessions.</Text>
            </View>
          }
        >
          <Each of={props.data.sessions} key={(s) => s.id}>
            {(s, index) => (
              <View>
                <If when={index() > 0}>
                  <View class="h-px bg-border-strong" />
                </If>
                <View class="min-h-14 flex-row items-center gap-3 py-3">
                  <View class="min-w-0 flex-1 gap-0.5">
                    <View class="flex-row items-center gap-2">
                      <Text class="truncate text-sm font-medium text-foreground-strong">
                        {s().userName ?? "Guest"} · {s().deviceName}
                      </Text>
                      <Badge label={s().client} />
                    </View>
                    <If
                      when={s().nowPlayingTitle}
                      else={<Text class="text-xs text-muted-foreground">Idle</Text>}
                    >
                      {(title) => (
                        <View class="flex-row flex-wrap items-center gap-2">
                          <Text class="truncate text-xs text-foreground">
                            {s().isPaused ? "Paused: " : "Playing: "}
                            {title()}
                            {s().nowPlayingSubtitle ? ` (${s().nowPlayingSubtitle})` : ""}
                          </Text>
                          <If when={s().playMethod}>
                            {(method) => (
                              <Badge
                                label={method()}
                                tone={method() === "Transcode" ? "warning" : "success"}
                              />
                            )}
                          </If>
                          <If when={s().runtimeMs}>
                            {(dur) => (
                              <Text class="text-xs tabular-nums text-muted-foreground">
                                {clock(s().positionMs)} / {clock(dur())}
                              </Text>
                            )}
                          </If>
                        </View>
                      )}
                    </If>
                  </View>
                  <If when={s().nowPlayingTitle}>
                    <Button
                      variant="ghost"
                      label="Stop"
                      busy={props.busy}
                      onPress={() => props.onStopSession(s().id)}
                    />
                  </If>
                </View>
              </View>
            )}
          </Each>
        </If>
      </CardGroup>

      <CardGroup title="Recent Activity" detail={`${props.data.activity.length} entries`}>
        <If
          when={props.data.activity.length > 0}
          else={
            <View class="py-4">
              <Text class="text-sm text-muted-foreground">No recent activity logged.</Text>
            </View>
          }
        >
          <Each of={props.data.activity} key={(entry) => String(entry.id)}>
            {(entry, index) => (
              <View>
                <If when={index() > 0}>
                  <View class="h-px bg-border-strong" />
                </If>
                <View class="gap-0.5 py-2.5">
                  <View class="flex-row items-center justify-between gap-2">
                    <Text class="min-w-0 flex-1 truncate text-sm text-foreground-strong">{entry().name}</Text>
                    <Badge
                      label={entry().severity}
                      tone={
                        entry().severity === "Error"
                          ? "destructive"
                          : entry().severity === "Warning"
                            ? "warning"
                            : "default"
                      }
                    />
                  </View>
                  <If when={entry().shortOverview}>
                    {(ov) => <Text class="text-xs text-muted-foreground">{ov()}</Text>}
                  </If>
                </View>
              </View>
            )}
          </Each>
        </If>
      </CardGroup>
    </View>
  );
}

function TasksTab(props: {
  tasks: AdminScheduledTask[];
  busy: boolean;
  onStart: (id: string) => void;
  onStop: (id: string) => void;
}) {
  const groups = computed(() => groupTasksByCategory(props.tasks));
  return (
    <If
      when={groups().length > 0}
      else={<Empty title="No scheduled tasks" hint="This server didn't return any scheduled tasks." />}
    >
      <View class="gap-6">
        <Each of={groups()} key={([category]) => category}>
          {(group) => (
            <CardGroup title={group()[0]} detail={`${group()[1].length} tasks`}>
              <Each of={group()[1]} key={(task) => task.id}>
                {(task, index) => (
                  <View>
                    <If when={index() > 0}>
                      <View class="h-px bg-border-strong" />
                    </If>
                    <View class="min-h-14 flex-row items-center gap-3 py-3">
                      <View class="min-w-0 flex-1 gap-0.5">
                        <View class="flex-row items-center gap-2">
                          <Text class="truncate text-sm font-medium text-foreground-strong">{task().name}</Text>
                          <If when={task().state === "Running"}>
                            <Badge
                              label={
                                task().currentProgressPercent !== undefined
                                  ? `Running ${Math.round(task().currentProgressPercent!)}%`
                                  : "Running"
                              }
                              tone="primary"
                            />
                          </If>
                        </View>
                        <If when={task().description}>
                          {(desc) => <Text class="text-xs text-muted-foreground">{desc()}</Text>}
                        </If>
                        <If when={task().lastExecutionStatus && task().state !== "Running"}>
                          <Text class="text-xs text-muted-foreground">
                            Last run: {task().lastExecutionStatus}
                          </Text>
                        </If>
                      </View>
                      <If
                        when={task().state === "Running"}
                        else={
                          <Button
                            label="Run"
                            busy={props.busy}
                            onPress={() => props.onStart(task().id)}
                          />
                        }
                      >
                        <Button
                          variant="ghost"
                          label="Stop"
                          busy={props.busy}
                          onPress={() => props.onStop(task().id)}
                        />
                      </If>
                    </View>
                  </View>
                )}
              </Each>
            </CardGroup>
          )}
        </Each>
      </View>
    </If>
  );
}

function LibrariesTab(props: { data: AdminDashboard; busy: boolean; onScanAll: () => void }) {
  return (
    <View class="gap-6">
      <CardGroup title="Configured Libraries" detail={`${props.data.libraries.length} libraries`}>
        <If
          when={props.data.libraries.length > 0}
          else={
            <View class="py-4">
              <Text class="text-sm text-muted-foreground">No virtual folders returned.</Text>
            </View>
          }
        >
          <Each of={props.data.libraries} key={(lib) => lib.itemId ?? lib.name}>
            {(lib, index) => (
              <View>
                <If when={index() > 0}>
                  <View class="h-px bg-border-strong" />
                </If>
                <View class="gap-1 py-3">
                  <View class="flex-row items-center justify-between gap-2">
                    <Text class="text-sm font-medium text-foreground-strong">{lib().name}</Text>
                    <View class="flex-row items-center gap-1.5">
                      <If when={lib().collectionType}>{(ct) => <Badge label={ct()} />}</If>
                      <If when={lib().refreshStatus}>
                        {(st) => (
                          <Badge
                            label={
                              st() === "Active" && lib().refreshProgress !== undefined
                                ? `Scanning ${Math.round(lib().refreshProgress!)}%`
                                : st()
                            }
                            tone={st() === "Active" ? "primary" : "default"}
                          />
                        )}
                      </If>
                    </View>
                  </View>
                  <If when={lib().locations.length > 0}>
                    <Text class="text-xs text-muted-foreground">{lib().locations.join(" · ")}</Text>
                  </If>
                </View>
              </View>
            )}
          </Each>
        </If>
        <View class="h-px bg-border-strong" />
        <View class="py-3">
          <Button
            variant="primary"
            icon="refresh"
            label="Scan All Libraries"
            busy={props.busy}
            onPress={props.onScanAll}
          />
        </View>
      </CardGroup>
    </View>
  );
}

function PluginsTab(props: { data: AdminDashboard }) {
  return (
    <View class="gap-6">
      <If when={props.data.capabilities.pluginPages.length > 0}>
        <CardGroup
          title="Discovered Admin Pages"
          detail={`${props.data.capabilities.pluginPages.length} from server`}
        >
          <Each of={props.data.capabilities.pluginPages} key={(page) => page.name}>
            {(page, index) => (
              <View>
                <If when={index() > 0}>
                  <View class="h-px bg-border-strong" />
                </If>
                <View class="min-h-14 flex-row items-center gap-3 py-2.5">
                  <View class="min-w-0 flex-1 gap-0.5">
                    <Text class="truncate text-sm font-medium text-foreground-strong">{page().displayName}</Text>
                    <Text class="truncate text-xs text-muted-foreground">
                      {page().menuSection ? `Section: ${page().menuSection}` : "Plugin configuration"}
                    </Text>
                  </View>
                  <Button
                    label="Open in Web"
                    disabled={!isSafeHttpUrl(page().webUrl)}
                    onPress={() => {
                      if (isSafeHttpUrl(page().webUrl)) void openUrl(page().webUrl).catch(() => {});
                    }}
                  />
                </View>
              </View>
            )}
          </Each>
        </CardGroup>
      </If>

      <CardGroup title="Installed Plugins" detail={`${props.data.plugins.length} plugins`}>
        <If
          when={props.data.plugins.length > 0}
          else={
            <View class="py-4">
              <Text class="text-sm text-muted-foreground">No plugins installed.</Text>
            </View>
          }
        >
          <Each of={props.data.plugins} key={(p) => p.id}>
            {(p, index) => (
              <View>
                <If when={index() > 0}>
                  <View class="h-px bg-border-strong" />
                </If>
                <View class="gap-0.5 py-3">
                  <View class="flex-row items-center justify-between gap-2">
                    <Text class="min-w-0 flex-1 truncate text-sm font-medium text-foreground-strong">
                      {p().name}
                    </Text>
                    <View class="flex-row items-center gap-1.5">
                      <Badge label={`v${p().version}`} />
                      <Badge
                        label={p().status}
                        tone={p().status === "Active" ? "success" : "warning"}
                      />
                    </View>
                  </View>
                  <If when={p().description}>
                    {(desc) => <Text class="text-xs text-muted-foreground">{desc()}</Text>}
                  </If>
                </View>
              </View>
            )}
          </Each>
        </If>
      </CardGroup>
    </View>
  );
}

function UsersAndDevicesTab(props: {
  usersRes: Resource<AdminUser[]>;
  devicesRes: Resource<AdminDevice[]>;
  busy: boolean;
  onCreateUser: (name: string, password: string) => Promise<boolean>;
  onDeleteUser: (id: string, name: string) => void;
  onUpdatePolicy: (id: string, name: string, isAdmin: boolean, isDisabled: boolean) => void;
  onResetPassword: (id: string, name: string, newPassword: string) => Promise<boolean>;
  onRevokeDevice: (id: string) => void;
}) {
  const { usersRes, devicesRes } = props;
  const creatingUser = signal(false);
  const newUsername = signal("");
  const newPassword = signal("");
  const pwUserId = signal<string | null>(null);
  const pwValue = signal("");
  const currentUserId = computed(() => accounts().find(isActive)?.userId);
  const isSelf = (u: { id: string; name: string }) =>
    currentUserId() ? u.id === currentUserId() : u.name === username();
  let disposed = false;
  cleanup(() => {
    disposed = true;
  });

  async function submitCreate() {
    const trimmed = newUsername().trim();
    if (!trimmed || props.busy || disposed) return;
    const ok = await props.onCreateUser(trimmed, newPassword());
    if (ok && !disposed) {
      newUsername.set("");
      newPassword.set("");
      creatingUser.set(false);
    }
  }

  async function submitPassword(id: string, name: string, clear: boolean) {
    if (props.busy || disposed || (!clear && !pwValue())) return;
    const ok = await props.onResetPassword(id, name, clear ? "" : pwValue());
    if (ok && !disposed) {
      pwValue.set("");
      pwUserId.set(null);
    }
  }

  return (
    <View class="gap-6">
      <CardGroup title="Users" detail={usersRes() ? `${usersRes()!.length} accounts` : undefined}>
        <View class="py-3">
          <If
            when={creatingUser()}
            else={
              <Button
                variant="primary"
                label="New User"
                busy={props.busy}
                onPress={() => creatingUser.set(true)}
                class="self-start"
              />
            }
          >
            <View class="gap-3">
              <Field
                label="Username"
                value={newUsername()}
                onChange={newUsername.set}
                placeholder="e.g. guest"
              />
              <Field
                label="Password"
                value={newPassword()}
                onChange={newPassword.set}
                placeholder="Leave blank for no password"
                masked
                onSubmit={() => void submitCreate()}
              />
              <View class="flex-row items-center gap-2">
                <Button
                  variant="primary"
                  label="Create Account"
                  busy={props.busy}
                  disabled={!newUsername().trim()}
                  onPress={() => void submitCreate()}
                />
                <Button
                  variant="ghost"
                  label="Cancel"
                  onPress={() => {
                    creatingUser.set(false);
                    newUsername.set("");
                    newPassword.set("");
                  }}
                />
              </View>
            </View>
          </If>
        </View>
        <If when={usersRes.loading() && !usersRes()}>
          <LoadingState label="Loading users" />
        </If>
        <If when={usersRes.error()}>
          {(err) => <Text class="py-3 text-sm text-destructive">{errorText(err())}</Text>}
        </If>
        <If when={usersRes()}>
          {(users) => (
            <Each of={users()} key={(u) => u.id}>
              {(u) => (
                <View>
                  <View class="h-px bg-border-strong" />
                  <View class="gap-2 py-3">
                    <View class="flex-row flex-wrap items-center justify-between gap-2">
                      <View class="flex-row items-center gap-2">
                        <Text class="truncate text-sm font-medium text-foreground-strong">{u().name}</Text>
                        <If when={u().isAdmin}>
                          <Badge label="Admin" tone="primary" />
                        </If>
                        <If when={u().isDisabled}>
                          <Badge label="Disabled" tone="destructive" />
                        </If>
                      </View>
                      <View class="flex-row flex-wrap items-center gap-1.5">
                        <If when={!isSelf(u())}>
                          <ConfirmButton
                            variant="ghost"
                            label={u().isAdmin ? "Remove Admin" : "Make Admin"}
                            confirmLabel={u().isAdmin ? "Confirm Remove" : "Confirm Admin"}
                            busy={props.busy}
                            onConfirm={() => props.onUpdatePolicy(u().id, u().name, !u().isAdmin, u().isDisabled)}
                          />
                          <ConfirmButton
                            variant="ghost"
                            label={u().isDisabled ? "Enable" : "Disable"}
                            confirmLabel={u().isDisabled ? "Confirm Enable" : "Confirm Disable"}
                            busy={props.busy}
                            onConfirm={() => props.onUpdatePolicy(u().id, u().name, u().isAdmin, !u().isDisabled)}
                          />
                        </If>
                        <Button
                          variant="ghost"
                          label="Password"
                          busy={props.busy}
                          onPress={() => {
                            pwValue.set("");
                            pwUserId.set(pwUserId() === u().id ? null : u().id);
                          }}
                        />
                        <If when={!isSelf(u())}>
                          <ConfirmButton
                            variant="ghost"
                            label="Delete"
                            confirmLabel="Confirm Delete"
                            busy={props.busy}
                            onConfirm={() => props.onDeleteUser(u().id, u().name)}
                          />
                        </If>
                      </View>
                    </View>
                    <If when={pwUserId() === u().id}>
                      <View class="gap-2 rounded-md border border-border-strong bg-background/60 p-3">
                        <Field
                          label={`New password for ${u().name}`}
                          value={pwValue()}
                          onChange={pwValue.set}
                          placeholder="Enter new password"
                          masked
                          onSubmit={() => void submitPassword(u().id, u().name, false)}
                        />
                        <View class="flex-row flex-wrap items-center gap-2">
                          <Button
                            variant="primary"
                            label="Set Password"
                            busy={props.busy}
                            disabled={!pwValue()}
                            onPress={() => void submitPassword(u().id, u().name, false)}
                          />
                          <ConfirmButton
                            variant="ghost"
                            label="Clear Password"
                            confirmLabel="Confirm Clear"
                            busy={props.busy}
                            onConfirm={() => void submitPassword(u().id, u().name, true)}
                          />
                          <Button
                            variant="ghost"
                            label="Cancel"
                            onPress={() => {
                              pwValue.set("");
                              pwUserId.set(null);
                            }}
                          />
                        </View>
                      </View>
                    </If>
                  </View>
                </View>
              )}
            </Each>
          )}
        </If>
      </CardGroup>

      <CardGroup title="Devices" detail={devicesRes() ? `${devicesRes()!.length} registered` : undefined}>
        <If when={devicesRes.loading() && !devicesRes()}>
          <LoadingState label="Loading devices" />
        </If>
        <If when={devicesRes.error()}>
          {(err) => <Text class="py-3 text-sm text-destructive">{errorText(err())}</Text>}
        </If>
        <If when={devicesRes()}>
          {(devices) => (
            <If
              when={devices().length > 0}
              else={
                <View class="py-4">
                  <Text class="text-sm text-muted-foreground">No registered devices.</Text>
                </View>
              }
            >
              <Each of={devices()} key={(d) => d.id}>
                {(d, index) => (
                  <View>
                    <If when={index() > 0}>
                      <View class="h-px bg-border-strong" />
                    </If>
                    <View class="min-h-14 flex-row items-center gap-3 py-2.5">
                      <View class="min-w-0 flex-1 gap-0.5">
                        <View class="flex-row items-center gap-2">
                          <Text class="truncate text-sm font-medium text-foreground-strong">{d().name}</Text>
                          <Badge label={`${d().appName} ${d().appVersion}`.trim()} />
                        </View>
                        <If when={d().lastUserName}>
                          {(user) => <Text class="text-xs text-muted-foreground">Last user: {user()}</Text>}
                        </If>
                      </View>
                      <ConfirmButton
                        variant="ghost"
                        label="Revoke"
                        confirmLabel="Confirm"
                        busy={props.busy}
                        onConfirm={() => props.onRevokeDevice(d().id)}
                      />
                    </View>
                  </View>
                )}
              </Each>
            </If>
          )}
        </If>
      </CardGroup>
    </View>
  );
}

function LogsTab(props: { logsRes: Resource<AdminLogFile[]>; refreshTick: () => number }) {
  const { logsRes } = props;
  const selected = signal<string | null>(null);
  const contentRes = resource(
    () => (selected() ? { name: selected()!, tick: props.refreshTick() } : null),
    async ({ name }) => ({ name, text: await admin.logContent(name) }),
  );
  const currentContent = () => (contentRes()?.name === selected() ? contentRes()!.text : undefined);

  return (
    <View class="gap-6">
      <CardGroup title="Server Log Files" detail={logsRes() ? `${logsRes()!.length} files` : undefined}>
        <If when={logsRes.loading() && !logsRes()}>
          <LoadingState label="Loading log files" />
        </If>
        <If when={logsRes.error()}>
          {(err) => <Text class="py-3 text-sm text-destructive">{errorText(err())}</Text>}
        </If>
        <If when={logsRes()}>
          {(logs) => (
            <If
              when={logs().length > 0}
              else={
                <View class="py-4">
                  <Text class="text-sm text-muted-foreground">No server log files found.</Text>
                </View>
              }
            >
              <Each of={logs()} key={(l) => l.name}>
                {(l, index) => (
                  <View>
                    <If when={index() > 0}>
                      <View class="h-px bg-border-strong" />
                    </If>
                    <View class="min-h-12 flex-row items-center gap-3 py-2">
                      <View class="min-w-0 flex-1">
                        <Text class="truncate text-sm font-medium text-foreground-strong">{l().name}</Text>
                        <Text class="text-xs text-muted-foreground">{formatBytes(l().sizeBytes)}</Text>
                      </View>
                      <Button
                        variant={selected() === l().name ? "primary" : "ghost"}
                        label={selected() === l().name ? "Viewing" : "View"}
                        onPress={() => selected.set(l().name)}
                      />
                    </View>
                  </View>
                )}
              </Each>
            </If>
          )}
        </If>
      </CardGroup>

      <If when={selected()}>
        {(name) => (
          <CardGroup title={name()}>
            <If when={contentRes.loading() && currentContent() === undefined}>
              <LoadingState label="Loading log content" />
            </If>
            <If when={!contentRes.loading() && contentRes.error()}>
              {(err) => <Text class="py-3 text-sm text-destructive">{errorText(err())}</Text>}
            </If>
            <If when={!contentRes.loading() && !contentRes.error() && currentContent() !== undefined}>
              <Scroll class="max-h-[420px] py-3">
                <Text class="text-xs leading-relaxed text-foreground">{currentContent()!}</Text>
              </Scroll>
            </If>
          </CardGroup>
        )}
      </If>
    </View>
  );
}

export function Admin() {
  const tab = signal<AdminTab>("overview");
  const refreshTick = signal(0);
  const visitedUsers = signal(false);
  const visitedLogs = signal(false);
  const action = createAction();
  const board = resource(refreshTick, () => admin.dashboard(25));
  const usersRes = resource(
    () => (visitedUsers() ? refreshTick() : null),
    () => admin.users(),
  );
  const devicesRes = resource(
    () => (visitedUsers() ? refreshTick() : null),
    () => admin.devices(),
  );
  const logsRes = resource(
    () => (visitedLogs() ? refreshTick() : null),
    () => admin.logs(),
  );

  const reload = () => refreshTick.update((n) => n + 1);
  const selectTab = (next: AdminTab) => {
    if (next === "users") visitedUsers.set(true);
    if (next === "logs") visitedLogs.set(true);
    tab.set(next);
  };

  async function runAction(label: string, fn: () => Promise<void>): Promise<boolean> {
    const result = await action.run(async () => {
      await fn();
      if (action.disposed()) return false;
      action.setNotice(label);
      reload();
      return true;
    });
    return result === true;
  }

  return (
    <Page
      testID="admin-screen"
      title="Admin"
      detail={board()?.capabilities.serverName}
      corner={<Button variant="ghost" icon="refresh" label="Refresh" onPress={reload} />}
      tools={<OptionSwitch label="Admin section" options={ADMIN_TABS} value={tab()} onChange={selectTab} />}
    >
      <If when={board.error()}>
        {(err) => <ErrorState title="Couldn't load admin dashboard" error={err()} onRetry={reload} />}
      </If>
      <If when={board.loading() && !board()}>
        <LoadingState label="Loading admin dashboard" />
      </If>
      <If when={board()}>
        {(data) => (
          <View
            class="gap-4 pb-10"
            style={{ maxWidth: 820 * scale() + pageInset() * 2, paddingHorizontal: pageInset() }}
          >
            <If when={action.notice()}>{(msg) => <Notice text={msg()} />}</If>
            <If
              when={data().capabilities.isAdmin}
              else={
                <Empty
                  title="Administrator access required"
                  hint="Sign in with a Jellyfin administrator account to manage this server."
                />
              }
            >
              <If when={tab() === "overview"}>
                <OverviewTab
                  data={data()}
                  busy={action.busy()}
                  onScanAll={() => void runAction("Library scan started.", () => admin.refreshLibraries())}
                  onRestart={() => void runAction("Server restart requested.", () => admin.restartServer())}
                  onShutdown={() => void runAction("Server shutdown requested.", () => admin.shutdownServer())}
                  onStopSession={(id) => void runAction("Stop sent to session.", () => admin.stopSession(id))}
                />
              </If>
              <If when={tab() === "tasks"}>
                <TasksTab
                  tasks={data().tasks}
                  busy={action.busy()}
                  onStart={(id) => void runAction("Scheduled task started.", () => admin.startTask(id))}
                  onStop={(id) => void runAction("Stop requested for task.", () => admin.stopTask(id))}
                />
              </If>
              <If when={tab() === "libraries"}>
                <LibrariesTab
                  data={data()}
                  busy={action.busy()}
                  onScanAll={() => void runAction("Library scan started.", () => admin.refreshLibraries())}
                />
              </If>
              <If when={tab() === "users"}>
                <UsersAndDevicesTab
                  usersRes={usersRes}
                  devicesRes={devicesRes}
                  busy={action.busy()}
                  onCreateUser={(name, password) =>
                    runAction(`Created user "${name}".`, async () => {
                      await admin.createUser(name, password);
                    })
                  }
                  onDeleteUser={(id, name) =>
                    void runAction(`Deleted user "${name}".`, () => admin.deleteUser(id))
                  }
                  onUpdatePolicy={(id, name, isAdmin, isDisabled) =>
                    void runAction(`Updated policy for "${name}".`, () =>
                      admin.updateUserPolicy(id, isAdmin, isDisabled),
                    )
                  }
                  onResetPassword={(id, name, pw) =>
                    runAction(
                      pw ? `Updated password for "${name}".` : `Cleared password for "${name}".`,
                      () => admin.resetUserPassword(id, pw),
                    )
                  }
                  onRevokeDevice={(id) => void runAction("Device revoked.", () => admin.deleteDevice(id))}
                />
              </If>
              <If when={tab() === "logs"}>
                <LogsTab logsRes={logsRes} refreshTick={refreshTick} />
              </If>
              <If when={tab() === "plugins"}>
                <PluginsTab data={data()} />
              </If>
            </If>
          </View>
        )}
      </If>
    </Page>
  );
}
