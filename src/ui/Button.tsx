import { Text } from "nsh";
import { isTv, scale } from "../layout";
import { Icon, type IconName } from "./Icon";
import { Press } from "./Press";

/** The focus ring every control shares. */
export const focusRing = "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";
/** On a TV the focused card also grows: the ring alone is small from a sofa. */
export const focusLift =
  "focus-visible:scale-[1.05] motion-reduce:focus-visible:scale-100";
const press = "transition duration-150 active:scale-[0.97] motion-reduce:active:scale-100";

type Variant = "primary" | "secondary" | "ghost";
type Size = "md" | "lg";

const variants: Record<Variant, { box: string; ink: string; tint: string }> = {
  primary: {
    box: "bg-primary hover:bg-primary-hover active:bg-primary-active",
    ink: "text-primary-foreground",
    tint: "tint-primary-foreground",
  },
  secondary: {
    box: "bg-secondary border border-border-strong hover:bg-border-strong active:bg-accent",
    ink: "text-foreground-strong",
    tint: "tint-foreground-strong",
  },
  ghost: {
    box: "hover:bg-accent active:bg-secondary",
    ink: "text-foreground",
    tint: "tint-foreground",
  },
};

// Touch targets stay at 44pt or more; a mouse gets the compact size, a TV its own.
const sizes: Record<Size, string> = {
  md: "h-11 pointer-fine:h-9 px-4",
  lg: "h-12 pointer-fine:h-11 px-6",
};
const tvSize = (size: Size) =>
  isTv() ? { height: (size === "lg" ? 44 : 38) * scale(), paddingHorizontal: 20 * scale() } : undefined;

export function Button(props: {
  label: string;
  /** Says more than `label` where several buttons share one. */
  accessibilityLabel?: string;
  onPress: () => void;
  variant?: Variant;
  size?: Size;
  icon?: IconName;
  busy?: boolean;
  class?: string;
  testID?: string;
  /** The page's main control, where a remote starts. */
  primary?: boolean;
}) {
  const look = () => variants[props.variant ?? "secondary"];
  return (
    <Press
      testID={props.testID}
      primary={props.primary}
      accessibilityLabel={props.accessibilityLabel}
      busy={props.busy}
      disabled={props.busy}
      onPress={props.onPress}
      style={tvSize(props.size ?? "md")}
      class={`flex-row items-center justify-center gap-2 rounded-md disabled:opacity-50 ${press} ${focusRing} ${sizes[props.size ?? "md"]} ${look().box} ${props.class ?? ""}`}
    >
      <If when={props.icon}>{(name) => <Icon name={name()} class={look().tint} />}</If>
      <Text class={`text-sm font-semibold ${look().ink}`}>{props.label}</Text>
    </Press>
  );
}

export function IconButton(props: {
  icon: IconName;
  /** Read by screen readers, and shown while the mouse rests on it. */
  label: string;
  keys?: string;
  onPress: () => void;
  disabled?: boolean;
  class?: string;
}) {
  return (
    <Press
      accessibilityLabel={props.label}
      hint={props.label}
      keys={props.keys}
      disabled={props.disabled}
      onPress={props.onPress}
      hitSlop={6}
      class={`size-8 items-center justify-center rounded-md hover:bg-accent active:bg-secondary disabled:opacity-30 ${press} ${focusRing} ${props.class ?? ""}`}
    >
      <Icon name={props.icon} class="tint-foreground" />
    </Press>
  );
}
