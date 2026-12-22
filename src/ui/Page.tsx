import { type JSX, platform, Scroll, Text, View } from "nsh";
import { isTv, scale } from "../layout";
import { barInset, pageInset } from "../theme";

interface HeaderProps {
  title?: string;
  detail?: string;
  corner?: JSX.Element;
  tools?: JSX.Element;
}

/** A page's title and tools, clear of the title bar. They scroll away with what's under them. */
export function PageHeader(props: HeaderProps) {
  const hasTopRow = () => Boolean(props.title || props.detail || props.corner);
  const hasHeader = () => Boolean(hasTopRow() || props.tools);
  return (
    <View style={{ paddingTop: barInset() }}>
      <If when={hasHeader()}>
        <View class="gap-4 pb-4 pt-4">
          <If when={hasTopRow()}>
            {/* As tall as a button, so one that comes and goes in the corner doesn't move the page. */}
            <View
              class="min-h-11 flex-row items-center gap-3 pointer-fine:min-h-9"
              style={isTv() ? { minHeight: 38 * scale() } : undefined}
            >
              <View class="min-w-0 flex-1 flex-row items-baseline gap-3">
                <If when={props.title}>
                  {(title) => (
                    <Text role="header" class="text-2xl font-bold text-foreground-strong">
                      {title()}
                    </Text>
                  )}
                </If>
                <If when={props.detail}>{(detail) => <Text class="text-sm text-muted-foreground">{detail()}</Text>}</If>
              </View>
              {props.corner}
            </View>
          </If>
          {props.tools}
        </View>
      </If>
    </View>
  );
}

/** A page that scrolls as a whole, up to the window's top edge. A `MediaGrid` takes a `PageHeader` instead. */
export function Page(props: HeaderProps & { children?: JSX.Element; testID?: string }) {
  return (
    <View class="flex-1" style={{ paddingTop: "env(safe-area-inset-top)" }}>
      <Scroll testID={props.testID} bounces={!platform.desktop} class="flex-1" contentClass="min-h-full">
        <View style={{ paddingHorizontal: pageInset() }}>
          <PageHeader title={props.title} detail={props.detail} corner={props.corner} tools={props.tools} />
        </View>
        {props.children}
      </Scroll>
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
