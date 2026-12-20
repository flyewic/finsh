import { Text, View } from "nsh";
import { Select as BaseSelect } from "nsh/base";
import { focusRing } from "./Button";
import { Icon } from "./Icon";
import type { Option } from "./Segmented";

/** How every drop-down's list looks. */
export const popupLook = {
  popupClass: "rounded-lg border border-border-strong bg-popover p-1 shadow-lg",
  backdropClass: "bg-black/60",
  itemClass:
    "h-11 justify-center rounded-sm px-3 text-sm text-foreground focus:bg-border-strong selected:text-primary pointer-fine:h-8",
};

/** A drop-down on desktop, a bottom sheet on phones. */
export function Select<T extends string>(props: {
  label: string;
  options: Option<T>[];
  value: T;
  onChange: (value: T) => void;
}) {
  return (
    <BaseSelect
      accessibilityLabel={props.label}
      items={props.options.map((option) => ({ value: option.value, title: option.label }))}
      value={props.value}
      onChange={({ value }) => value !== null && props.onChange(value as T)}
      trigger={
        <View
          class={`h-11 flex-row items-center gap-2 rounded-md border border-border-strong bg-card px-3 hover:bg-accent active:bg-secondary pointer-fine:h-9 ${focusRing}`}
        >
          <Text class="text-sm text-foreground">
            {props.options.find((option) => option.value === props.value)?.label ?? props.label}
          </Text>
          <Icon name="chevronDown" />
        </View>
      }
      {...popupLook}
    />
  );
}
