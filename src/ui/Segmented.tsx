import { Text } from "nsh";
import { Tab, Tabs } from "nsh/base";
import { useFocusStop } from "../focus";
import { focusRing } from "./Button";

export interface Option<T extends string> {
  value: T;
  label: string;
}

/** One choice out of a few, all visible. The selection slides between segments. */
export function Segmented<T extends string>(props: {
  label: string;
  options: Option<T>[];
  value: T;
  onChange: (value: T) => void;
  /** Segments share the full width. */
  fill?: boolean;
}) {
  return (
    <Tabs
      orientation="horizontal"
      accessibilityLabel={props.label}
      class={`flex-row rounded-md border border-border-strong bg-card p-0.5 ${props.fill ? "" : "self-start"}`}
      indicatorClass="inset-y-0.5 rounded-sm bg-border-strong"
    >
      <Each of={props.options} key={(option) => option.value}>
        {(option) => (
          <Tab
            ref={useFocusStop()}
            selected={props.value === option().value}
            onPress={() => props.onChange(option().value)}
            class={`group min-h-10 cursor-pointer items-center justify-center rounded-sm px-3 pointer-fine:min-h-8 ${focusRing} ${props.fill ? "flex-1" : ""}`}
          >
            <Text class="text-sm font-medium text-muted-foreground group-hover:text-foreground group-selected:text-foreground-strong group-selected:group-hover:text-foreground-strong">
              {option().label}
            </Text>
          </Tab>
        )}
      </Each>
    </Tabs>
  );
}
