import type { ViewRef } from "nsh";
import { Button, type ButtonProps } from "nsh/base";
import { useFocusStop } from "../focus";
import { useHint } from "./Hint";
import type { Side } from "./place";

/**
 * `nsh/base`'s button, which a TV remote's arrows can also reach. One without
 * text on it needs a `hint`, and `keys` if a shortcut does the same.
 */
export function Press(
  props: ButtonProps & { nav?: boolean; primary?: boolean; hint?: string; keys?: string; hintSide?: Side },
) {
  const stop = useFocusStop({ nav: props.nav, primary: props.primary });
  const hint = useHint(() => (props.hint ? { text: props.hint, keys: props.keys, side: props.hintSide } : undefined));
  return (
    <Button
      {...props}
      {...hint.props()}
      ref={(ref: { node: ViewRef } | ViewRef) => {
        stop(ref);
        hint.attach("node" in ref ? ref.node : ref);
      }}
      onPress={() => {
        hint.hide();
        props.onPress?.();
      }}
    />
  );
}
