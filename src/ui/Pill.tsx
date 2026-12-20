import { Text, View } from "nsh";
import { Icon, type IconName } from "./Icon";

/** A small piece of metadata: a rating, a year, a runtime. */
export function Pill(props: { label: string; icon?: IconName; iconClass?: string; accessibilityLabel?: string }) {
  return (
    <View accessibilityLabel={props.accessibilityLabel} class="h-6 flex-row items-center gap-1 rounded-sm border border-border-strong bg-card/70 px-2">
      <If when={props.icon}>{(name) => <Icon name={name()} class={`size-3 ${props.iconClass ?? ""}`} />}</If>
      <Text class="text-xs font-medium text-foreground">{props.label}</Text>
    </View>
  );
}
