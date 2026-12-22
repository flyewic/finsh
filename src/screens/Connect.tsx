import { cleanup, resource, Scroll, signal, Text, type InputRef, untracked, View } from "nsh";
import { FinshMeta } from "finsh-native";
import { createDebouncedSignal } from "../data/async";
import { Cancelled } from "../data/auth";
import { errorText } from "../data/bridge";
import { type ConnectPrefill, publicUsers, serverUrl, signInWithPassword, signInWithQuickConnect, startDemo } from "../store";
import type { PublicUser } from "../types";
import { Avatar } from "../ui/Avatar";
import { Button, focusRing } from "../ui/Button";
import { Field } from "../ui/Field";
import { Notice } from "../ui/Notice";
import { Press } from "../ui/Press";
import { Spinner } from "../ui/Status";
import { Segmented } from "../ui/Segmented";

type Method = "password" | "quick";
const TYPING_PAUSE_MS = 400;
const SIGN_IN_METHODS: { value: Method; label: string }[] = [
  { value: "password", label: "Password" },
  { value: "quick", label: "Quick Connect" },
];

/** The people the server shows on its sign-in page. `null` while there's no server to ask. */
function useUsers(initial: string) {
  const asked = createDebouncedSignal(initial, TYPING_PAUSE_MS);
  // Servers can hide their users, and half an address has none. The form works either way.
  const users = resource(
    () => asked.value() || null,
    async (server) => ({ server, list: await publicUsers(server).catch(() => []) }),
  );
  return {
    ask: (server: string) => asked.set(server),
    list: (server: string) => (users()?.server === server ? users()!.list : []),
  };
}

/** Signs in to a server. `onBack` leaves without doing so. */
export function Connect(props: { prefill?: ConnectPrefill; onBack?: () => void }) {
  const url = signal(props.prefill?.serverUrl ?? serverUrl());
  const user = signal(props.prefill?.username ?? "");
  const password = signal("");
  const method = signal<Method>("password");
  const urlError = signal("");
  const userError = signal("");
  const notice = signal("");
  const busy = signal(false);

  const normalized = () => FinshMeta.normalizeServerUrl(url());
  const users = useUsers(untracked(normalized));
  let passwordField: InputRef | undefined;

  function pick(person: PublicUser) {
    user.set(person.name);
    userError.set("");
    password.set("");
    if (person.hasPassword) passwordField?.focus();
    else signIn();
  }

  const code = signal("");
  let attempt: AbortController | undefined;
  let disposed = false;

  function cancel() {
    attempt?.abort();
    attempt = undefined;
    if (!disposed) {
      code.set("");
      busy.set(false);
    }
  }
  cleanup(() => {
    disposed = true;
    attempt?.abort();
  });

  async function submit(authenticate: (abort: AbortSignal) => Promise<void>) {
    cancel();
    const current = new AbortController();
    attempt = current;
    notice.set("");
    busy.set(true);
    try {
      await authenticate(current.signal);
    } catch (error) {
      if (!disposed && !current.signal.aborted && !(error instanceof Cancelled)) notice.set(errorText(error));
    } finally {
      if (attempt === current) cancel();
    }
  }

  function checkUrl(): boolean {
    urlError.set(normalized() ? "" : "Enter a full address, starting with http:// or https://");
    return !urlError();
  }

  function signIn() {
    const urlOk = checkUrl();
    userError.set(user().trim() ? "" : "Enter your username");
    if (urlOk && !userError()) submit((abort) => signInWithPassword(normalized(), user().trim(), password(), abort));
  }

  function quickConnect() {
    if (checkUrl()) submit((abort) => signInWithQuickConnect(normalized(), (value) => code.set(value), abort));
  }

  return (
    <Scroll class="flex-1">
      <View
        class="items-center px-5 py-10"
        style={{ paddingBottom: "calc(env(safe-area-inset-bottom) + 40px)" }}
      >
        <View class="w-full max-w-[400px] gap-6">
          <View class="gap-1.5">
            <Text class="text-3xl font-bold text-foreground-strong">Finsh</Text>
            <Text class="text-base text-muted-foreground">Connect a Jellyfin server</Text>
          </View>

          <Field
            testID="server-url"
            label="Server address"
            placeholder="https://jellyfin.example.com"
            value={url()}
            onChange={(value) => {
              if (busy()) cancel(); // That attempt was for another server.
              url.set(value);
              password.set("");
              users.ask(normalized());
              urlError.set("");
            }}
            hint={normalized() && normalized() !== url() ? `Connects to ${normalized()}` : undefined}
            error={urlError()}
            keyboardType="url"
          />

          <Segmented
            label="Sign-in method"
            fill
            options={SIGN_IN_METHODS}
            value={method()}
            onChange={(value) => {
              cancel();
              password.set("");
              method.set(value);
              notice.set("");
            }}
          />

          <If
            when={method() === "password"}
            else={
              <View class="gap-4">
                <If
                  when={code()}
                  else={
                    <View class="gap-4">
                      <Text class="text-sm leading-normal text-foreground">
                        Get a code here, then enter it under Quick Connect in the settings of a device that's already signed in.
                      </Text>
                      <Button variant="primary" label="Get Code" busy={busy()} onPress={quickConnect} />
                    </View>
                  }
                >
                  <View class="items-center gap-3 rounded-lg border border-border-strong bg-card p-5">
                    <Text class="text-center text-sm text-foreground">Enter this code on your other device</Text>
                    <Text
                      testID="quick-connect-code"
                      accessibilityLabel={`Code ${[...code()].join(" ")}`}
                      class="text-4xl font-bold leading-tight tabular-nums tracking-widest text-foreground-strong"
                    >
                      {code()}
                    </Text>
                    <View class="flex-row items-center gap-2">
                      <Spinner class="size-4" />
                      <Text class="text-sm text-muted-foreground">Waiting for approval</Text>
                    </View>
                    <Button label="Cancel" onPress={cancel} />
                  </View>
                </If>
              </View>
            }
          >
            <View class="gap-4">
              <If when={users.list(normalized()).length > 0}>
                <View role="group" accessibilityLabel="People on this server" class="flex-row flex-wrap gap-2">
                  <Each of={users.list(normalized())} key={(person) => person.id}>
                    {(person) => (
                      <Press
                        selected={user() === person().name}
                        disabled={busy()}
                        onPress={() => pick(person())}
                        class={`w-[84px] items-center gap-1.5 rounded-lg p-2 hover:bg-accent active:bg-secondary selected:bg-accent ${focusRing}`}
                      >
                        <Avatar name={person().name} url={person().avatarUrl} size={48} />
                        <Text class="w-full truncate text-center text-xs font-medium text-foreground">{person().name}</Text>
                      </Press>
                    )}
                  </Each>
                </View>
              </If>
              <Field
                testID="username"
                label="Username"
                value={user()}
                onChange={(value) => {
                  user.set(value);
                  userError.set("");
                }}
                error={userError()}
                autoComplete="username"
              />
              <Field
                testID="password"
                inputRef={(node) => (passwordField = node)}
                label="Password"
                value={password()}
                onChange={(value) => password.set(value)}
                onSubmit={signIn}
                masked
                autoComplete="current-password"
              />
              <Button variant="primary" label="Sign In" busy={busy()} onPress={signIn} />
            </View>
          </If>

          <If when={notice()}>{(text) => <Notice text={text()} />}</If>

          <If
            when={props.onBack}
            else={
              <View class="gap-6">
                <View class="h-px bg-border-strong" />
                <View class="gap-2">
                  <Button icon="eye" label="Demo Preview" onPress={startDemo} />
                  <Text class="text-center text-xs text-muted-foreground">
                    Browse a sample library without a server
                  </Text>
                </View>
              </View>
            }
          >
            <Button label="Back" onPress={() => props.onBack?.()} />
          </If>
        </View>
      </View>
    </Scroll>
  );
}
