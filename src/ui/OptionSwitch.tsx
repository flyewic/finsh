import { isCompact } from "../layout";
import { type Option, Segmented } from "./Segmented";
import { Select } from "./Select";

export interface OptionSwitchProps<T extends string> {
  label: string;
  options: Option<T>[];
  value: T;
  onChange: (value: T) => void;
  /** Segments share the full width when rendered as `Segmented`. */
  fill?: boolean;
  /** Maximum number of options before falling back to `Select` even on wide layouts. */
  maxSegmented?: number;
  /** Force `Select` regardless of layout or option count. */
  compact?: boolean;
}

/** Shows options as a `Segmented` control on wide layouts and a `Select` dropdown when compact or crowded. */
export function OptionSwitch<T extends string>(props: OptionSwitchProps<T>) {
  const useSelect = () =>
    Boolean(props.compact) ||
    isCompact() ||
    (props.maxSegmented !== undefined && props.options.length > props.maxSegmented);

  return (
    <If
      when={useSelect()}
      else={
        <Segmented
          label={props.label}
          options={props.options}
          value={props.value}
          onChange={props.onChange}
          fill={props.fill}
        />
      }
    >
      <Select label={props.label} options={props.options} value={props.value} onChange={props.onChange} />
    </If>
  );
}
