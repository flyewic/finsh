import { signal, cleanup, Text, View } from "nsh";
import { errorText } from "../data/bridge";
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

/** Stands in for content that's on its way. Fast loads never show it. */
export function LoadingState(props: { label: string }) {
  const late = signal(false);
  const timer = setTimeout(() => late.set(true), QUIET_MS);
  cleanup(() => clearTimeout(timer));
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
