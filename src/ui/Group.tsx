import { type JSX, Text, View } from "nsh";

export interface CardGroupProps {
  title: string;
  /** Optional muted text on the right side of the header row. */
  detail?: string;
  /** Optional control rendered on the right side of the header row. */
  action?: JSX.Element;
  class?: string;
  children?: JSX.Element;
}

/** A titled section inside a bordered card container. */
export function CardGroup(props: CardGroupProps) {
  return (
    <View class={`gap-2 ${props.class ?? ""}`}>
      <View class="flex-row items-center justify-between gap-2">
        <View class="min-w-0 flex-1 flex-row items-baseline justify-between gap-2">
          <Text role="header" class="text-sm font-semibold text-muted-foreground">
            {props.title}
          </Text>
          <If when={props.detail}>{(detail) => <Text class="text-xs text-muted-foreground">{detail()}</Text>}</If>
        </View>
        {props.action}
      </View>
      <View class="rounded-lg border border-border-strong bg-card px-4">{props.children}</View>
    </View>
  );
}

export interface KeyValueRowProps {
  label: string;
  /** Optional secondary line under `label`. */
  detail?: string;
  /** Plain text value on the right. Ignored when `children` is provided. */
  value?: string;
  /** Custom trailing control (e.g. a switch, select, or button). */
  children?: JSX.Element;
}

/** A single key/value or key/control row inside a `CardGroup`. */
export function KeyValueRow(props: KeyValueRowProps) {
  return (
    <View class="min-h-11 flex-row flex-wrap items-center justify-between gap-3 py-2">
      <View class="gap-0.5">
        <Text class="text-sm text-foreground">{props.label}</Text>
        <If when={props.detail}>{(detail) => <Text class="text-xs text-muted-foreground">{detail()}</Text>}</If>
      </View>
      <If
        when={props.children !== undefined}
        else={<Text class="shrink text-right text-sm text-muted-foreground">{props.value ?? ""}</Text>}
      >
        {props.children}
      </If>
    </View>
  );
}
