import { cleanup, computed, type JSX, Scroll, signal, Text, View } from "nsh";
import { errorText } from "../data/bridge";
import { host } from "../format";
import { scale } from "../layout";
import { accounts, type ConnectPrefill, expired, isActive, openConnect, otherAccounts, prefillFor, rootNav, switchAccount } from "../store";
import type { SavedAccount } from "../types";
import { Avatar } from "../ui/Avatar";
import { focusRing, IconButton } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { Notice } from "../ui/Notice";
import { Press } from "../ui/Press";
import { Spinner } from "../ui/Status";

const PICTURE = 96;

function Tile(props: {
  label: string;
  title: string;
  detail: string;
  disabled?: boolean;
  primary?: boolean;
  onPress: () => void;
  children: JSX.Element;
}) {
  return (
    <Press
      accessibilityLabel={props.label}
      disabled={props.disabled}
      primary={props.primary}
      onPress={props.onPress}
      style={{ width: 144 * scale() }}
      class={`group items-center gap-3 rounded-xl p-3 transition duration-150 hover:bg-accent active:scale-[0.97] motion-reduce:active:scale-100 disabled:opacity-50 ${focusRing}`}
    >
      {props.children}
      <View class="w-full gap-0.5">
        <Text class="truncate text-center text-base font-semibold text-foreground-strong">{props.title}</Text>
        <Text class="truncate text-center text-xs text-muted-foreground">{props.detail}</Text>
      </View>
    </Press>
  );
}

/** Who's watching: every saved sign-in, one press away. `onAdd` replaces opening the form on top. */
export function Accounts(props: { notice?: string; onAdd?: (prefill?: ConnectPrefill) => void }) {
  const busy = signal<string | null>(null);
  const notice = signal(props.notice ?? "");
  const firstOtherId = computed(() => (otherAccounts()[0] ?? accounts()[0])?.id);
  const add = (prefill?: ConnectPrefill) => (props.onAdd ? props.onAdd(prefill) : openConnect(prefill));
  const canClose = () => rootNav.routes().at(-1)?.name === "accounts";
  let disposed = false;
  cleanup(() => {
    disposed = true;
  });

  async function choose(saved: SavedAccount) {
    if (busy() !== null || disposed) return;
    if (isActive(saved)) return void rootNav.pop();
    busy.set(saved.id);
    notice.set("");
    try {
      await switchAccount(saved);
    } catch (error) {
      if (disposed) return;
      if (expired(error)) add(prefillFor(saved));
      else notice.set(errorText(error));
    } finally {
      if (!disposed) busy.set(null);
    }
  }

  return (
    <Scroll testID="accounts" class="flex-1" contentClass="min-h-full items-center justify-center gap-8 px-5 py-10">
      <Text role="header" class="text-center text-3xl font-bold leading-tight text-foreground-strong">
        Who's watching?
      </Text>
      <View class="flex-row flex-wrap justify-center gap-4" style={{ maxWidth: 800 * scale() }}>
        <Each of={accounts()} key={(saved) => saved.id}>
          {(saved) => (
            <Tile
              label={`${saved().name}, ${host(saved().serverUrl)}${isActive(saved()) ? ", current" : ""}`}
              title={saved().name}
              detail={host(saved().serverUrl)}
              primary={saved().id === firstOtherId()}
              disabled={busy() !== null}
              onPress={() => void choose(saved())}
            >
              <View>
                <Avatar
                  name={saved().name}
                  url={saved().avatarUrl}
                  size={PICTURE * scale()}
                  class={isActive(saved()) ? "border-2 border-primary" : "border border-white/10"}
                />
                <If when={busy() === saved().id}>
                  <View class="absolute inset-0 items-center justify-center rounded-full bg-black/60">
                    <Spinner />
                  </View>
                </If>
              </View>
            </Tile>
          )}
        </Each>
        <Tile
          label="Add Account"
          title="Add Account"
          detail="Any server"
          disabled={busy() !== null}
          onPress={() => add()}
        >
          <View
            class="items-center justify-center rounded-full border border-border-strong bg-card"
            style={{ width: PICTURE * scale(), height: PICTURE * scale() }}
          >
            <Icon name="plus" class="size-6 group-hover:tint-foreground-strong" />
          </View>
        </Tile>
      </View>
      <If when={notice()}>{(text) => <Notice text={text()} />}</If>
      <If when={canClose()}>
        <IconButton icon="close" label="Close" onPress={() => rootNav.pop()} class="size-11" />
      </If>
    </Scroll>
  );
}
