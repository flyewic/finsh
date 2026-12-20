import { type JSX, Text, View } from "nsh";
import { pageInset } from "../theme";

/** A screen with a title, an optional tools row and content that fills the rest. */
export function Page(props: { title?: string; detail?: string; corner?: JSX.Element; tools?: JSX.Element; children?: JSX.Element }) {
  return (
    <View class="flex-1" style={{ paddingTop: "env(safe-area-inset-top)" }}>
      <If when={props.title}>
        {(title) => (
          <View class="gap-4 pb-4 pt-4" style={{ paddingHorizontal: pageInset() }}>
            <View class="flex-row items-center gap-3">
              <View class="min-w-0 flex-1 flex-row items-baseline gap-3">
              <Text role="header" class="text-2xl font-bold text-foreground-strong">
                {title()}
              </Text>
              <If when={props.detail}>{(detail) => <Text class="text-sm text-muted-foreground">{detail()}</Text>}</If>
              </View>
              {props.corner}
            </View>
            {props.tools}
          </View>
        )}
      </If>
      {props.children}
    </View>
  );
}

/** What a grid shows when nothing matches. */
export function Empty(props: { title: string; hint: string }) {
  return (
    <View class="items-center gap-1 py-16">
      <Text class="text-base font-semibold text-foreground-strong">{props.title}</Text>
      <Text class="text-center text-sm text-muted-foreground">{props.hint}</Text>
    </View>
  );
}
