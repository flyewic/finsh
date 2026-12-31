import { type JSX, platform, resource, signal, Text, View } from "nsh";
import { FinshMeta } from "finsh-native";
import { createAction } from "../data/async";
import { formatBytes, host, plural } from "../format";
import { adminCapabilities, disconnectSeerr, isAdmin, savedRatingKeys, seerrUser } from "../integrations";
import { chooseLayout, layoutChoice, layoutChoices, scale } from "../layout";
import {
  embeddedMpvAvailable,
  externalMpvAvailable,
  playerBackendChoice,
  setPlayerBackendChoice,
  type PlayerBackendChoice,
} from "../player/backend";
import { leaveDemo, mode, nav, openAccounts, openSection, otherAccounts, removeAccount, serverUrl, signOut, source, username } from "../store";
import { pageInset } from "../theme";
import { Avatar } from "../ui/Avatar";
import { Button } from "../ui/Button";
import { ConfirmButton } from "../ui/ConfirmButton";
import { CardGroup, KeyValueRow } from "../ui/Group";
import { Notice } from "../ui/Notice";
import { OptionSwitch } from "../ui/OptionSwitch";
import { Page } from "../ui/Page";

const videoEngineOptions = (): { value: PlayerBackendChoice; label: string }[] => {
  const options: { value: PlayerBackendChoice; label: string }[] = [{ value: "system", label: "Built-in" }];
  if (embeddedMpvAvailable()) options.push({ value: "embedded_mpv", label: "Embedded mpv" });
  if (externalMpvAvailable()) options.push({ value: "external_mpv", label: "External mpv" });
  return options;
};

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
  const action = createAction();
  const cacheTick = signal(0);
  const cacheRes = resource(cacheTick, async () => {
    const fn = source().cacheStats;
    return fn ? fn() : null;
  });
  const sites = () => [savedRatingKeys().mdblist && "MDBList", savedRatingKeys().tvdb && "TheTVDB"].filter(Boolean).join(", ");

  return (
    <Page title="Settings">
      <View class="gap-6 pb-10" style={{ maxWidth: 640 * scale() + pageInset() * 2, paddingHorizontal: pageInset() }}>
        <CardGroup title="Account">
          <KeyValueRow label="Server" value={demo() ? "Sample library" : serverUrl()} />
          <View class="h-px bg-border-strong" />
          <KeyValueRow label="Signed in as" value={demo() ? "Demo" : username()} />
        </CardGroup>
        <If when={otherAccounts().length > 0}>
          <CardGroup title="Other Accounts">
            <Each of={otherAccounts()} key={(saved) => saved.id}>
              {(saved) => (
                <View class="min-h-14 flex-row items-center gap-3 py-2">
                  <Avatar name={saved().name} url={saved().avatarUrl} size={32 * scale()} />
                  <View class="min-w-0 flex-1">
                    <Text class="truncate text-sm font-medium text-foreground-strong">{saved().name}</Text>
                    <Text class="truncate text-xs text-muted-foreground">{host(saved().serverUrl)}</Text>
                  </View>
                  <ConfirmButton
                    label="Remove"
                    confirmLabel="Confirm Remove"
                    accessibilityLabel={`Remove ${saved().name}, ${host(saved().serverUrl)}`}
                    confirmAccessibilityLabel={`Confirm remove ${saved().name}, ${host(saved().serverUrl)}`}
                    variant="ghost"
                    busy={action.busy()}
                    onConfirm={() => void action.run(() => removeAccount(saved()))}
                  />
                </View>
              )}
            </Each>
          </CardGroup>
        </If>
        <If when={!demo()}>
          <CardGroup title="Services">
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
                <ConfirmButton
                  variant="ghost"
                  label="Disconnect"
                  confirmLabel="Confirm Disconnect"
                  accessibilityLabel="Disconnect Seerr"
                  confirmAccessibilityLabel="Confirm disconnect Seerr"
                  busy={action.busy()}
                  onConfirm={() => void action.run(disconnectSeerr)}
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
          </CardGroup>
        </If>
        <If when={platform.desktop}>
          <CardGroup title="Playback">
            <KeyValueRow
              label="Video Engine"
              detail={
                embeddedMpvAvailable() || externalMpvAvailable()
                  ? "Built-in video, embedded libmpv OpenGL surface, or external mpv window"
                  : "Using built-in hardware video player (install libmpv or mpv for direct-play)"
              }
            >
              <If when={embeddedMpvAvailable() || externalMpvAvailable()}>
                <OptionSwitch<PlayerBackendChoice>
                  label="Video Engine"
                  options={videoEngineOptions()}
                  value={playerBackendChoice()}
                  onChange={setPlayerBackendChoice}
                />
              </If>
            </KeyValueRow>
          </CardGroup>
        </If>
        <CardGroup title="Appearance">
          <KeyValueRow label="Layout">
            <OptionSwitch label="Layout" options={layoutChoices} value={layoutChoice()} onChange={chooseLayout} />
          </KeyValueRow>
        </CardGroup>
        <If when={!demo() && source().clearCache}>
          <CardGroup title="Local Cache">
            <KeyValueRow
              label="Cached Metadata & Artwork"
              detail={
                cacheRes()
                  ? `${plural(cacheRes()!.itemCount, "item")} · ${plural(cacheRes()!.imageCount, "image")} (${formatBytes(cacheRes()!.imageBytes)})`
                  : "SQLite metadata & disk artwork cache"
              }
            >
              <ConfirmButton
                label="Clear Cache"
                confirmLabel="Clear"
                busy={action.busy()}
                onConfirm={() => {
                  void action.run(async () => {
                    await source().clearCache?.();
                    cacheTick.set(cacheTick() + 1);
                    action.setNotice("Local cache cleared.");
                  });
                }}
              />
            </KeyValueRow>
          </CardGroup>
        </If>
        <CardGroup title="About">
          <KeyValueRow label="Version" value={FinshMeta.version()} />
        </CardGroup>
        <View class="flex-row flex-wrap gap-3">
          <Button icon="users" label="Switch Account" onPress={() => openAccounts()} />
          <If
            when={demo()}
            else={<Button icon="logOut" label="Sign Out" busy={action.busy()} onPress={() => void action.run(signOut)} />}
          >
            <Button icon="logOut" label="Leave Demo" onPress={leaveDemo} />
          </If>
        </View>
        <If when={action.notice()}>{(text) => <Notice text={text()} />}</If>
      </View>
    </Page>
  );
}
