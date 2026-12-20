import { Text, View } from "nsh";
import { Icon } from "./Icon";

/** An inline message next to the control it's about. */
export function Notice(props: { text: string }) {
  return (
    <View role="alert" class="flex-row items-start gap-2 rounded-md border border-border-strong bg-muted p-3">
      <Icon name="info" class="mt-0.5 tint-primary" />
      <Text class="flex-1 text-sm text-foreground">{props.text}</Text>
    </View>
  );
}
