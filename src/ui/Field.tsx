import { Text, type InputRef, View } from "nsh";
import { useFocusStop } from "../focus";
import { Input, type InputProps } from "nsh/base";

/** A labelled text input with an optional hint or error line under it. */
export function Field(props: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  onSubmit?: () => void;
  placeholder?: string;
  hint?: string;
  error?: string;
  masked?: boolean;
  keyboardType?: InputProps["keyboardType"];
  autoComplete?: InputProps["autoComplete"];
  testID?: string;
  inputRef?: (ref: InputRef) => void;
}) {
  const stop = useFocusStop();
  return (
    <View class="gap-1.5">
      <Text class="text-sm font-medium text-foreground">{props.label}</Text>
      <Input
        ref={(node) => {
          stop(node);
          props.inputRef?.(node);
        }}
        testID={props.testID}
        accessibilityLabel={props.label}
        accessibilityState={{ invalid: !!props.error }}
        value={props.value}
        onChange={({ value }) => props.onChange(value)}
        onSubmit={() => props.onSubmit?.()}
        placeholder={props.placeholder}
        masked={props.masked}
        keyboardType={props.keyboardType}
        autoComplete={props.autoComplete}
        autoCapitalize="none"
        autoCorrect={false}
        class="h-12 rounded-md border border-input bg-card px-3 text-base text-foreground-strong placeholder:text-muted-foreground focus:border-ring focus:ring-1 focus:ring-ring aria-invalid:border-destructive pointer-fine:h-10 pointer-fine:text-sm"
      />
      <If when={props.error || props.hint}>
        {(line) => (
          <Text class={`text-xs ${props.error ? "text-destructive" : "text-muted-foreground"}`}>{line()}</Text>
        )}
      </If>
    </View>
  );
}
