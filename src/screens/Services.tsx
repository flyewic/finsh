// The forms behind Settings that connect Seerr and the rating sites.
import { cleanup, type JSX, openUrl, signal, Text, View } from "nsh";
import { FinshMeta } from "finsh-native";
import { createAction } from "../data/async";
import { errorText } from "../data/bridge";
import { connectSeerr, connectSeerrWithPlex, savedRatingKeys, setRatingKeys } from "../integrations";
import { scale } from "../layout";
import { nav, username } from "../store";
import { pageInset } from "../theme";
import { Button } from "../ui/Button";
import { ConfirmButton } from "../ui/ConfirmButton";
import { Field } from "../ui/Field";
import { Notice } from "../ui/Notice";
import { OptionSwitch } from "../ui/OptionSwitch";
import { Page } from "../ui/Page";
import { Spinner } from "../ui/Status";

function Form(props: { title: string; intro: string; children?: JSX.Element }) {
  return (
    <Page title={props.title}>
      <View class="gap-5 pb-10" style={{ maxWidth: 440 * scale() + pageInset() * 2, paddingHorizontal: pageInset() }}>
        <Text class="text-sm leading-normal text-foreground">{props.intro}</Text>
        {props.children}
      </View>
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
  const userError = signal("");
  const email = signal("");
  const emailError = signal("");
  const secret = signal("");
  const secretError = signal("");
  const busy = signal(false);
  const notice = signal("");
  /** Plex's page, while Finsh waits for an answer from it. */
  const plexUrl = signal("");
  const normalized = () => FinshMeta.normalizeServerUrl(url());
  let attempt: AbortController | undefined;
  let disposed = false;
  const cancel = () => {
    attempt?.abort();
    attempt = undefined;
    if (!disposed) {
      plexUrl.set("");
      busy.set(false);
    }
  };
  cleanup(() => {
    disposed = true;
    attempt?.abort();
  });
  const browse = (page: string) =>
    openUrl(page).then(
      ({ opened }) => !disposed && (opened || notice.set("Couldn't open a browser on this device.")),
      () => !disposed && notice.set("Couldn't open a browser on this device."),
    );

  async function submit() {
    if (busy() || disposed) return;
    const address = normalized();
    const chosen = method();
    let valid = true;
    if (!address) {
      urlError.set("Enter your Seerr address, like https://seerr.example.com.");
      valid = false;
    }
    if (chosen === "jellyfin" && !user().trim()) {
      userError.set("Enter your Jellyfin username.");
      valid = false;
    }
    if (chosen === "local" && !email().trim()) {
      emailError.set("Enter your Seerr email address.");
      valid = false;
    }
    if (chosen === "key" && !secret().trim()) {
      secretError.set("Enter your Seerr API key.");
      valid = false;
    }
    if ((chosen === "jellyfin" || chosen === "local") && !secret()) {
      secretError.set("Enter your password.");
      valid = false;
    }
    if (!valid) return;

    attempt?.abort();
    const current = new AbortController();
    attempt = current;
    busy.set(true);
    notice.set("");
    try {
      if (chosen === "plex") {
        await connectSeerrWithPlex(
          address,
          (page) => {
            if (disposed || current.signal.aborted) return;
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
      if (!current.signal.aborted && !disposed) nav.pop();
    } catch (error) {
      if (current.signal.aborted || disposed) return;
      notice.set(errorText(error));
      cancel();
    } finally {
      if (attempt === current) cancel();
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
        hint={
          normalized().startsWith("http://")
            ? "Unencrypted HTTP: credentials will be sent in plain text."
            : undefined
        }
        error={urlError()}
        keyboardType="url"
      />
      <OptionSwitch
        label="Sign in with"
        fill
        options={methods}
        value={method()}
        onChange={(value) => {
          cancel();
          secret.set("");
          userError.set("");
          emailError.set("");
          secretError.set("");
          method.set(value);
        }}
      />
      <If when={method() === "jellyfin"}>
        <Field
          testID="seerr-user"
          label="Jellyfin username"
          value={user()}
          onChange={(value) => {
            user.set(value);
            userError.set("");
          }}
          error={userError()}
          autoComplete="username"
        />
      </If>
      <If when={method() === "local"}>
        <Field
          testID="seerr-email"
          label="Email"
          value={email()}
          onChange={(value) => {
            email.set(value);
            emailError.set("");
          }}
          error={emailError()}
          keyboardType="email-address"
        />
      </If>
      <If when={method() !== "plex"}>
        <Field
          testID="seerr-secret"
          label={method() === "key" ? "API key" : "Password"}
          hint={method() === "key" ? "In Seerr under Settings, General. Requests are made as its owner." : undefined}
          value={secret()}
          onChange={(value) => {
            secret.set(value);
            secretError.set("");
          }}
          error={secretError()}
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
  const action = createAction();
  const replaces = () => savedRatingKeys().tvdb || savedRatingKeys().mdblist;
  const wouldClear = () =>
    (savedRatingKeys().mdblist && !mdblist().trim()) || (savedRatingKeys().tvdb && !tvdb().trim());

  async function save() {
    await action.run(async () => {
      await setRatingKeys(tvdb().trim(), mdblist().trim());
      if (!action.disposed()) nav.pop();
    });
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
      <If
        when={wouldClear()}
        else={<Button variant="primary" label="Save" busy={action.busy()} onPress={() => void save()} />}
      >
        <ConfirmButton
          variant="primary"
          confirmVariant="primary"
          label="Save"
          confirmLabel="Confirm Save"
          busy={action.busy()}
          onConfirm={() => void save()}
        />
      </If>
      <If when={action.notice()}>{(text) => <Notice text={text()} />}</If>
    </Form>
  );
}
