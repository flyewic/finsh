import { View } from "nsh";
import { Select } from "nsh/base";
import { useFocusStop, usePopup } from "../focus";
import { isTv, scale } from "../layout";
import { focusRing } from "../ui/Button";
import { Icon, type IconName } from "../ui/Icon";
import { popupItemStyle, popupLook } from "../ui/Select";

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
  const popup = usePopup();
  return (
    <Select
      accessibilityLabel={props.label}
      items={props.options.map((option) => ({ value: String(option.value), title: option.title }))}
      value={String(props.value)}
      onChange={({ value }) => value !== null && props.onChange(Number(value))}
      onOpenChange={({ open }) => {
        popup(open);
        props.onOpenChange(open);
      }}
      placement="top"
      align={props.align ?? "end"}
      cover={false}
      offset={8}
      trigger={
        <View
          ref={useFocusStop()}
          class={`size-11 items-center justify-center rounded-md hover:bg-white/15 active:bg-white/25 ${focusRing}`}
        >
          <Icon name={props.icon} class="size-5 tint-white" />
        </View>
      }
      {...popupLook}
      popupClass={`min-w-[240px] ${popupLook.popupClass}`}
      popupStyle={isTv() ? { minWidth: 280 * scale() } : undefined}
      itemStyle={popupItemStyle()}
    />
  );
}
