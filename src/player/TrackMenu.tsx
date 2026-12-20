import { isTv, scale } from "../layout";
import { focusRing } from "../ui/Button";
import { Dropdown } from "../ui/Dropdown";
import { Icon, type IconName } from "../ui/Icon";

/** The tracks or chapters to choose from, behind an icon in the player's controls. */
export function TrackMenu(props: {
  icon: IconName;
  label: string;
  options: { value: number; title: string }[];
  value: number;
  align?: "start" | "end";
  onChange: (value: number) => void;
  onOpenChange: (open: boolean) => void;
}) {
  return (
    <Dropdown
      label={props.label}
      hint
      items={props.options.map((option) => ({ value: String(option.value), title: option.title }))}
      value={String(props.value)}
      onChange={(value) => props.onChange(Number(value))}
      onOpenChange={props.onOpenChange}
      side="top"
      align={props.align ?? "end"}
      gap={8}
      minWidth={isTv() ? 280 * scale() : 240}
      triggerClass={`size-11 items-center justify-center rounded-md hover:bg-white/15 active:bg-white/25 ${focusRing}`}
    >
      <Icon name={props.icon} class="size-5 tint-white" />
    </Dropdown>
  );
}
