import { View } from "nsh";
import { Input } from "nsh/base";
import { useFocusStop } from "../focus";
import { IconButton } from "./Button";
import { Icon } from "./Icon";

/** A page's search box, with a button that empties it. */
export function SearchField(props: {
  label: string;
  placeholder: string;
  value: string;
  onChange: (value: string) => void;
  onSubmit: () => void;
  autoFocus?: boolean;
  testID?: string;
}) {
  return (
    <View class="h-12 max-w-[560px] flex-row items-center gap-2 rounded-md border border-input bg-card pl-3 pr-1 focus-within:border-ring focus-within:ring-1 focus-within:ring-ring pointer-fine:h-10">
      <Icon name="search" />
      <Input
        ref={useFocusStop()}
        testID={props.testID}
        accessibilityLabel={props.label}
        placeholder={props.placeholder}
        value={props.value}
        onChange={({ value }) => props.onChange(value)}
        onSubmit={props.onSubmit}
        autoFocus={props.autoFocus}
        autoCapitalize="none"
        autoCorrect={false}
        returnKeyType="search"
        class="flex-1 text-base text-foreground-strong placeholder:text-muted-foreground pointer-fine:text-sm"
      />
      <If when={props.value !== ""}>
        <IconButton icon="close" label="Clear search" onPress={() => props.onChange("")} />
      </If>
    </View>
  );
}
