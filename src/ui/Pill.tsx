import { Text, View } from "nsh";
import { focusRing } from "./Button";
import { Icon, type IconName } from "./Icon";
import { Press } from "./Press";

const look = "min-h-6 flex-row items-center gap-1 rounded-sm border border-border-strong bg-card/70 px-2";

/** A small piece of metadata: a rating, a year, a runtime. With `onPress`, a way to more like it. */
export function Pill(props: {
  label: string;
  icon?: IconName;
  iconClass?: string;
  accessibilityLabel?: string;
  onPress?: () => void;
}) {
  const content = (
    <>
      <If when={props.icon}>{(name) => <Icon name={name()} class={`size-3 ${props.iconClass ?? ""}`} />}</If>
      <Text class="text-xs font-medium text-foreground">{props.label}</Text>
    </>
  );
  if (props.onPress) {
    return (
      <Press
        accessibilityLabel={props.accessibilityLabel}
        onPress={props.onPress}
        hitSlop={8}
        class={`${look} hover:bg-accent active:bg-secondary ${focusRing}`}
      >
        {content}
      </Press>
    );
  }
  return (
    <View accessibilityLabel={props.accessibilityLabel} class={look}>
      {content}
    </View>
  );
}
