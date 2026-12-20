import { cleanup, Scroll, signal, Text, View } from "nsh";
import { FinshMeta } from "finsh-native";
import { Cancelled } from "../data/auth";
import { errorText } from "../data/bridge";
import { serverUrl, signInWithPassword, signInWithQuickConnect, startDemo } from "../store";
import { Button } from "../ui/Button";
import { Field } from "../ui/Field";
import { Notice } from "../ui/Notice";
import { Spinner } from "../ui/Status";
import { Segmented } from "../ui/Segmented";

type Method = "password" | "quick";

export function Connect() {
  const url = signal(serverUrl());
  const user = signal("");
  const password = signal("");
  const method = signal<Method>("password");
  const urlError = signal("");
  const userError = signal("");
  const notice = signal("");
  const busy = signal(false);

  const normalized = () => FinshMeta.normalizeServerUrl(url());

  const code = signal("");
  let attempt: AbortController | undefined;

  function cancel() {
    attempt?.abort();
    attempt = undefined;
    code.set("");
    busy.set(false);
  }
  cleanup(() => attempt?.abort());

  async function submit(authenticate: (abort: AbortSignal) => Promise<void>) {
    cancel();
    const current = new AbortController();
    attempt = current;
    notice.set("");
    busy.set(true);
    try {
      await authenticate(current.signal);
    } catch (error) {
      if (!current.signal.aborted && !(error instanceof Cancelled)) notice.set(errorText(error));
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
              urlError.set("");
            }}
            hint={normalized() && normalized() !== url() ? `Connects to ${normalized()}` : undefined}
            error={urlError()}
            keyboardType="url"
          />

          <Segmented
            label="Sign-in method"
            fill
            options={[
              { value: "password", label: "Password" },
              { value: "quick", label: "Quick Connect" },
            ]}
            value={method()}
            onChange={(value) => {
              cancel();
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

          <View class="h-px bg-border-strong" />
          <View class="gap-2">
            <Button icon="eye" label="Demo Preview" onPress={startDemo} />
            <Text class="text-center text-xs text-muted-foreground">Browse a sample library without a server</Text>
          </View>
        </View>
      </View>
    </Scroll>
  );
}
