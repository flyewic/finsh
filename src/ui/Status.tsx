import { cleanup, type JSX, signal, Text, View } from "nsh";
import { errorText } from "../data/bridge";
import { cardGap, pageInset } from "../theme";
import { Button } from "./Button";
import { Icon } from "./Icon";

/** A turning ring. `class` sizes it. */
export function Spinner(props: { class?: string }) {
  return (
    <View
      class={`size-6 animate-spin rounded-full border-2 border-white/20 border-t-primary ${props.class ?? ""}`}
    />
  );
}

const QUIET_MS = 250;

/** Grey blocks where a row of cards is about to be. */
export function SkeletonRow(props: { width: number; height: number; title?: boolean }) {
  return (
    <View class="gap-3 overflow-hidden" style={{ paddingHorizontal: pageInset() }}>
      <If when={props.title}>
        <View class="h-4 w-40 rounded-sm bg-muted" />
      </If>
      <View class="flex-row" style={{ gap: cardGap() }}>
        <Each of={[0, 1, 2, 3, 4, 5, 6, 7]}>
          {() => <View class="shrink-0 rounded-lg bg-muted" style={{ width: props.width, height: props.height }} />}
        </Each>
      </View>
    </View>
  );
}

/** Stands in for content that's on its way: `children` in its shape, or a spinner. Fast loads never show it. */
export function LoadingState(props: { label: string; children?: JSX.Element }) {
  const late = signal(false);
  const timer = setTimeout(() => late.set(true), QUIET_MS);
  cleanup(() => clearTimeout(timer));
  if (props.children) {
    return (
      <View class="flex-1 overflow-hidden">
        <If when={late()}>
          <View
            role="progressbar"
            accessibilityLabel={props.label}
            class="animate-pulse gap-6 pt-1 motion-reduce:animate-none"
          >
            {props.children}
          </View>
        </If>
      </View>
    );
  }
  return (
    <View class="min-h-[240px] flex-1 items-center justify-center">
      <If when={late()}>
        <View role="progressbar" accessibilityLabel={props.label}>
          <Spinner />
        </View>
      </If>
    </View>
  );
}

/** Stands in for content that didn't arrive. */
export function ErrorState(props: { title: string; error: unknown; onRetry: () => void }) {
  return (
    <View class="min-h-[240px] flex-1 items-center justify-center px-5">
      <View role="alert" class="max-w-[420px] items-center gap-2">
        <Icon name="circleAlert" class="size-6 tint-destructive" />
        <Text class="text-center text-base font-semibold text-foreground-strong">{props.title}</Text>
        <Text class="text-center text-sm text-muted-foreground">{errorText(props.error)}</Text>
        <Button label="Try Again" onPress={props.onRetry} class="mt-2" />
      </View>
    </View>
  );
}
