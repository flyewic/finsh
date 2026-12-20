import { Text } from "nsh";
import { Avatar as BaseAvatar } from "nsh/base";

/** A round portrait, or initials. Decorative: the name stands next to it. */
export function Avatar(props: { name: string; url?: string; size: number; class?: string }) {
  return (
    <BaseAvatar
      src={props.url}
      name={props.name}
      accessibilityLabel=""
      class={`overflow-hidden rounded-full ${props.class ?? ""}`}
      style={{ width: props.size, height: props.size }}
      imageClass="object-cover"
      fallbackClass="items-center justify-center bg-primary/20"
      fallback={
        <Text class="font-bold text-primary" style={{ fontSize: Math.round(props.size * 0.4) }}>
          {(props.name[0] ?? "?").toUpperCase()}
        </Text>
      }
    />
  );
}
