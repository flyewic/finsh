import { type JSX, Scroll, Text, View } from "nsh";
import { FinshMeta } from "finsh-native";
import { leaveDemo, mode, serverUrl, username } from "../store";
import { pageInset } from "../theme";
import { Button } from "../ui/Button";
import { Page } from "../ui/Page";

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
  return (
    <Page title="Settings">
      <Scroll class="flex-1">
        <View class="max-w-[640px] gap-6 pb-10" style={{ paddingHorizontal: pageInset() }}>
          <Group title="Account">
            <Row label="Server" value={demo() ? "Sample library" : serverUrl()} />
            <View class="h-px bg-border-strong" />
            <Row label="Signed in as" value={demo() ? "Demo" : username()} />
          </Group>
          <Group title="About">
            <Row label="Version" value={FinshMeta.version()} />
          </Group>
          <If when={demo()}>
            <Button icon="logOut" label="Leave Demo" onPress={leaveDemo} class="self-start" />
          </If>
        </View>
      </Scroll>
    </Page>
  );
}
