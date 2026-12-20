import { type JSX, platform, signal, Text, View } from "nsh";
import { FinshMeta } from "finsh-native";
import { errorText } from "../data/bridge";
import { host } from "../format";
import { adminCapabilities, disconnectSeerr, isAdmin, savedRatingKeys, seerrUser } from "../integrations";
import { chooseLayout, isCompact, layoutChoice, layoutChoices, scale } from "../layout";
import {
  mpvAvailable,
  playerBackendChoice,
  setPlayerBackendChoice,
  type PlayerBackendChoice,
} from "../player/backend";
import { leaveDemo, mode, nav, openAccounts, openSection, otherAccounts, removeAccount, serverUrl, signOut, username } from "../store";
import { pageInset } from "../theme";
import { Avatar } from "../ui/Avatar";
import { Button } from "../ui/Button";
import { Notice } from "../ui/Notice";
import { Page } from "../ui/Page";
import { Segmented } from "../ui/Segmented";
import { Select } from "../ui/Select";

function Group(props: { title: string; children?: JSX.Element }) {
  return (
    <View class="gap-2">
      <Text role="header" class="text-sm font-semibold text-muted-foreground">
        {props.title}
      </Text>
      <View class="rounded-lg border border-border-strong bg-card px-4">{props.children}</View>
    </View>
  );
}

function Row(props: { label: string; value: string }) {
  return (
    <View class="min-h-11 flex-row items-center justify-between gap-4 py-2">
      <Text class="text-sm text-foreground">{props.label}</Text>
      <Text class="shrink text-right text-sm text-muted-foreground">{props.value}</Text>
    </View>
  );
}

function Service(props: { label: string; value: string; children?: JSX.Element }) {
  return (
    <View class="min-h-14 flex-row items-center gap-3 py-2">
      <View class="min-w-0 flex-1">
        <Text class="text-sm font-medium text-foreground-strong">{props.label}</Text>
        <Text class="truncate text-xs text-muted-foreground">{props.value}</Text>
      </View>
      {props.children}
    </View>
  );
}

export function Settings() {
  const demo = () => mode() === "demo";
  const busy = signal(false);
  const notice = signal("");
  const sites = () => [savedRatingKeys().mdblist && "MDBList", savedRatingKeys().tvdb && "TheTVDB"].filter(Boolean).join(", ");

  async function attempt(action: () => Promise<void>) {
    busy.set(true);
    notice.set("");
    try {
      await action();
    } catch (error) {
      notice.set(errorText(error));
    } finally {
      busy.set(false);
    }
  }

  return (
    <Page title="Settings">
      <View class="gap-6 pb-10" style={{ maxWidth: 640 * scale() + pageInset() * 2, paddingHorizontal: pageInset() }}>
        <Group title="Account">
          <Row label="Server" value={demo() ? "Sample library" : serverUrl()} />
          <View class="h-px bg-border-strong" />
          <Row label="Signed in as" value={demo() ? "Demo" : username()} />
        </Group>
        <If when={otherAccounts().length > 0}>
          <Group title="Other Accounts">
            <Each of={otherAccounts()} key={(saved) => saved.id}>
              {(saved) => (
                <View class="min-h-14 flex-row items-center gap-3 py-2">
                  <Avatar name={saved().name} url={saved().avatarUrl} size={32 * scale()} />
                  <View class="min-w-0 flex-1">
                    <Text class="truncate text-sm font-medium text-foreground-strong">{saved().name}</Text>
                    <Text class="truncate text-xs text-muted-foreground">{host(saved().serverUrl)}</Text>
                  </View>
                  <Button
                    label="Remove"
                    accessibilityLabel={`Remove ${saved().name}, ${host(saved().serverUrl)}`}
                    variant="ghost"
                    onPress={() => void attempt(() => removeAccount(saved()))}
                  />
                </View>
              )}
            </Each>
          </Group>
        </If>
        <If when={!demo()}>
          <Group title="Services">
            <Service
              label="Seerr"
              value={
                seerrUser() ? [seerrUser()!.name, host(seerrUser()!.url)].filter(Boolean).join(" · ") : "Request movies and shows"
              }
            >
              <If
                when={seerrUser()}
                else={<Button label="Connect" accessibilityLabel="Connect Seerr" onPress={() => nav.push({ name: "connectSeerr" })} />}
              >
                <Button
                  variant="ghost"
                  label="Disconnect"
                  accessibilityLabel="Disconnect Seerr"
                  onPress={() => void attempt(disconnectSeerr)}
                />
              </If>
            </Service>
            <View class="h-px bg-border-strong" />
            <Service label="Ratings" value={sites() || "Scores from IMDb, Rotten Tomatoes and more"}>
              <Button
                label={sites() ? "Change" : "Set Up"}
                accessibilityLabel="Set up ratings"
                onPress={() => nav.push({ name: "ratingSites" })}
              />
            </Service>
            <If when={isAdmin()}>
              <View class="h-px bg-border-strong" />
              <Service
                label="Server Administration"
                value={
                  adminCapabilities()?.serverVersion
                    ? `Jellyfin ${adminCapabilities()!.serverVersion} · Tasks, sessions and plugins`
                    : "Tasks, sessions, libraries and plugins"
                }
              >
                <Button label="Open" onPress={() => openSection({ name: "admin" })} />
              </Service>
            </If>
          </Group>
        </If>
        <If when={platform.desktop}>
          <Group title="Playback">
            <View class="min-h-11 flex-row flex-wrap items-center justify-between gap-3 py-2">
              <View class="gap-0.5">
                <Text class="text-sm text-foreground">Video Engine</Text>
                <Text class="text-xs text-muted-foreground">
                  {mpvAvailable() ? "libmpv detected on this system" : "libmpv not found; using system player"}
                </Text>
              </View>
              <If when={mpvAvailable()}>
                <Segmented<PlayerBackendChoice>
                  label="Video Engine"
                  options={[
                    { value: "auto", label: "Auto" },
                    { value: "mpv", label: "libmpv" },
                    { value: "system", label: "System" },
                  ]}
                  value={playerBackendChoice()}
                  onChange={setPlayerBackendChoice}
                />
              </If>
            </View>
          </Group>
        </If>
        <Group title="Appearance">
          <View class="min-h-11 flex-row flex-wrap items-center justify-between gap-3 py-2">
            <Text class="text-sm text-foreground">Layout</Text>
            <If
              when={isCompact()}
              else={
                <Segmented label="Layout" options={layoutChoices} value={layoutChoice()} onChange={chooseLayout} />
              }
            >
              <Select label="Layout" options={layoutChoices} value={layoutChoice()} onChange={chooseLayout} />
            </If>
          </View>
        </Group>
        <Group title="About">
          <Row label="Version" value={FinshMeta.version()} />
        </Group>
        <View class="flex-row flex-wrap gap-3">
          <Button icon="users" label="Switch Account" onPress={() => openAccounts()} />
          <If
            when={demo()}
            else={<Button icon="logOut" label="Sign Out" busy={busy()} onPress={() => void attempt(signOut)} />}
          >
            <Button icon="logOut" label="Leave Demo" onPress={leaveDemo} />
          </If>
        </View>
        <If when={notice()}>{(text) => <Notice text={text()} />}</If>
      </View>
    </Page>
  );
}
