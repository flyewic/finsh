import { Scroll, signal, Text, View } from "nsh";
import { FinshMeta } from "finsh-native";
import { type AuthResult, serverUrl, signInWithPassword, startDemo, startQuickConnect } from "../store";
import { Button } from "../ui/Button";
import { Field } from "../ui/Field";
import { Notice } from "../ui/Notice";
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

  async function submit(authenticate: (url: string) => Promise<AuthResult>) {
    notice.set("");
    busy.set(true);
    try {
      const result = await authenticate(normalized());
      if (!result.ok) notice.set(result.message);
    } catch {
      notice.set("Couldn't reach the server. Check the address and try again.");
    } finally {
      busy.set(false);
    }
  }

  function checkUrl(): boolean {
    urlError.set(normalized() ? "" : "Enter a full address, starting with http:// or https://");
    return !urlError();
  }

  function signIn() {
    const urlOk = checkUrl();
    userError.set(user().trim() ? "" : "Enter your username");
    if (urlOk && !userError()) submit((server) => signInWithPassword(server, user().trim(), password()));
  }

  function quickConnect() {
    if (checkUrl()) submit(startQuickConnect);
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
              method.set(value);
              notice.set("");
            }}
          />

          <If
            when={method() === "password"}
            else={
              <View class="gap-4">
                <Text class="text-sm leading-normal text-foreground">
                  Get a code here, then enter it under Quick Connect in the settings of a device that's already signed in.
                </Text>
                <Button variant="primary" label="Get Code" busy={busy()} onPress={quickConnect} />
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
