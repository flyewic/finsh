// The forms behind Settings that connect Seerr and the rating sites.
import { cleanup, type JSX, openUrl, Scroll, signal, Text, View } from "nsh";
import { FinshMeta } from "finsh-native";
import { errorText } from "../data/bridge";
import { connectSeerr, connectSeerrWithPlex, savedRatingKeys, setRatingKeys } from "../integrations";
import { isCompact, scale } from "../layout";
import { nav, username } from "../store";
import { pageInset } from "../theme";
import { Button } from "../ui/Button";
import { Field } from "../ui/Field";
import { Notice } from "../ui/Notice";
import { Page } from "../ui/Page";
import { Segmented } from "../ui/Segmented";
import { Select } from "../ui/Select";
import { Spinner } from "../ui/Status";

function Form(props: { title: string; intro: string; children?: JSX.Element }) {
  return (
    <Page title={props.title}>
      <Scroll class="flex-1">
        <View class="gap-5 pb-10" style={{ maxWidth: 440 * scale() + pageInset() * 2, paddingHorizontal: pageInset() }}>
          <Text class="text-sm leading-normal text-foreground">{props.intro}</Text>
          {props.children}
        </View>
      </Scroll>
    </Page>
  );
}

type Method = "jellyfin" | "plex" | "local" | "key";
const methods: { value: Method; label: string }[] = [
  { value: "jellyfin", label: "Jellyfin" },
  { value: "plex", label: "Plex" },
  { value: "local", label: "Email" },
  { value: "key", label: "API Key" },
];

export function ConnectSeerr() {
  const url = signal("");
  const urlError = signal("");
  const method = signal<Method>("jellyfin");
  const user = signal(username());
  const email = signal("");
  const secret = signal("");
  const busy = signal(false);
  const notice = signal("");
  /** Plex's page, while Finsh waits for an answer from it. */
  const plexUrl = signal("");
  let attempt: AbortController | undefined;
  const cancel = () => {
    attempt?.abort();
    plexUrl.set("");
    busy.set(false);
  };
  cleanup(() => attempt?.abort());
  const browse = (page: string) =>
    openUrl(page).then(
      ({ opened }) => opened || notice.set("Couldn't open a browser on this device."),
      () => notice.set("Couldn't open a browser on this device."),
    );

  async function submit() {
    const address = FinshMeta.normalizeServerUrl(url());
    if (!address) return urlError.set("Enter your Seerr address, like https://seerr.example.com.");
    attempt?.abort();
    const current = new AbortController();
    attempt = current;
    busy.set(true);
    notice.set("");
    try {
      const chosen = method();
      if (chosen === "plex") {
        await connectSeerrWithPlex(
          address,
          (page) => {
            plexUrl.set(page);
            void browse(page);
          },
          current.signal,
        );
      } else if (chosen === "key") await connectSeerr(address, { method: "key", key: secret().trim() });
      else
        await connectSeerr(address, {
          method: chosen,
          user: (chosen === "jellyfin" ? user() : email()).trim(),
          password: secret(),
        });
      if (!current.signal.aborted) nav.pop();
    } catch (error) {
      if (current.signal.aborted) return;
      notice.set(errorText(error));
      cancel();
    }
  }

  return (
    <Form title="Connect Seerr" intro="Find movies and shows you don't have yet, and request them. Works with Seerr, Jellyseerr and Overseerr.">
      <Field
        testID="seerr-url"
        label="Seerr address"
        placeholder="https://seerr.example.com"
        value={url()}
        onChange={(value) => {
          url.set(value);
          urlError.set("");
        }}
        error={urlError()}
        keyboardType="url"
      />
      <If
        when={isCompact()}
        else={
          <Segmented
            label="Sign in with"
            fill
            options={methods}
            value={method()}
            onChange={(value) => {
              cancel();
              secret.set("");
              method.set(value);
            }}
          />
        }
      >
        <View class="flex-row">
          <Select
            label="Sign in with"
            options={methods}
            value={method()}
            onChange={(value) => {
              cancel();
              secret.set("");
              method.set(value);
            }}
          />
        </View>
      </If>
      <If when={method() === "jellyfin"}>
        <Field testID="seerr-user" label="Jellyfin username" value={user()} onChange={(value) => user.set(value)} autoComplete="username" />
      </If>
      <If when={method() === "local"}>
        <Field testID="seerr-email" label="Email" value={email()} onChange={(value) => email.set(value)} keyboardType="email-address" />
      </If>
      <If when={method() !== "plex"}>
        <Field
          testID="seerr-secret"
          label={method() === "key" ? "API key" : "Password"}
          hint={method() === "key" ? "In Seerr under Settings, General. Requests are made as its owner." : undefined}
          value={secret()}
          onChange={(value) => secret.set(value)}
          onSubmit={() => void submit()}
          masked
        />
      </If>
      <If
        when={plexUrl()}
        else={
          <Button
            variant="primary"
            label={method() === "plex" ? "Continue with Plex" : "Connect"}
            busy={busy()}
            onPress={() => void submit()}
          />
        }
      >
        {(page) => (
          <View class="gap-3 rounded-lg border border-border-strong bg-card p-4">
            <View class="flex-row items-center gap-2">
              <Spinner class="size-4" />
              <Text class="flex-1 text-sm text-foreground">Approve Finsh on the Plex page in your browser.</Text>
            </View>
            <View class="flex-row gap-2">
              <Button label="Open Again" onPress={() => void browse(page())} />
              <Button variant="ghost" label="Cancel" onPress={cancel} />
            </View>
          </View>
        )}
      </If>
      <If when={notice()}>{(text) => <Notice text={text()} />}</If>
    </Form>
  );
}

export function RatingSites() {
  const mdblist = signal("");
  const tvdb = signal("");
  const busy = signal(false);
  const notice = signal("");
  const replaces = () => savedRatingKeys().tvdb || savedRatingKeys().mdblist;

  async function save() {
    busy.set(true);
    notice.set("");
    try {
      await setRatingKeys(tvdb().trim(), mdblist().trim());
      nav.pop();
    } catch (error) {
      notice.set(errorText(error));
      busy.set(false);
    }
  }

  return (
    <Form title="Ratings" intro="With a free API key from these sites, details pages show their scores.">
      <Field
        testID="mdblist-key"
        label="MDBList key"
        hint="IMDb, Rotten Tomatoes, Metacritic, TMDB and AniList"
        value={mdblist()}
        onChange={(value) => mdblist.set(value)}
        masked
      />
      <Field testID="tvdb-key" label="TheTVDB key" hint="TheTVDB" value={tvdb()} onChange={(value) => tvdb.set(value)} masked />
      <If when={replaces()}>
        <Text class="text-sm text-muted-foreground">Saving replaces both saved keys. An empty field removes that one.</Text>
      </If>
      <Button variant="primary" label="Save" busy={busy()} onPress={() => void save()} />
      <If when={notice()}>{(text) => <Notice text={text()} />}</If>
    </Form>
  );
}
