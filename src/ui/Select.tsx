import { Text } from "nsh";
import { focusRing } from "./Button";
import { Dropdown } from "./Dropdown";
import { Icon } from "./Icon";
import type { Option } from "./Segmented";

/** One of a few settings, shown by its name. */
export function Select<T extends string>(props: {
  label: string;
  options: Option<T>[];
  value: T;
  onChange: (value: T) => void;
}) {
  return (
    <Dropdown
      label={props.label}
      items={props.options.map((option) => ({ value: option.value, title: option.label }))}
      value={props.value}
      onChange={(value) => props.onChange(value as T)}
      triggerClass={`h-11 flex-row items-center gap-2 rounded-md border border-border-strong bg-card px-3 hover:bg-accent active:bg-secondary pointer-fine:h-9 ${focusRing}`}
    >
      <Text class="text-sm text-foreground">
        {props.options.find((option) => option.value === props.value)?.label ?? props.label}
      </Text>
      <Icon name="chevronDown" />
    </Dropdown>
  );
}
