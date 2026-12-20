import { type JSX, Scroll, signal, Text, View } from "nsh";
import { FinshMeta } from "finsh-native";
import { errorText } from "../data/bridge";
import { chooseLayout, isCompact, layoutChoice, layoutChoices, scale } from "../layout";
import { leaveDemo, mode, serverUrl, signOut, username } from "../store";
import { pageInset } from "../theme";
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

export function Settings() {
  const demo = () => mode() === "demo";
  const busy = signal(false);
  const notice = signal("");

  async function leave() {
    busy.set(true);
    notice.set("");
    try {
      await signOut();
    } catch (error) {
      notice.set(errorText(error));
    } finally {
      busy.set(false);
    }
  }

  return (
    <Page title="Settings">
      <Scroll class="flex-1">
        <View class="gap-6 pb-10" style={{ maxWidth: 640 * scale() + pageInset() * 2, paddingHorizontal: pageInset() }}>
          <Group title="Account">
            <Row label="Server" value={demo() ? "Sample library" : serverUrl()} />
            <View class="h-px bg-border-strong" />
            <Row label="Signed in as" value={demo() ? "Demo" : username()} />
          </Group>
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
          <If
            when={demo()}
            else={<Button icon="logOut" label="Sign Out" busy={busy()} onPress={leave} class="self-start" />}
          >
            <Button icon="logOut" label="Leave Demo" onPress={leaveDemo} class="self-start" />
          </If>
          <If when={notice()}>{(text) => <Notice text={text()} />}</If>
        </View>
      </Scroll>
    </Page>
  );
}
