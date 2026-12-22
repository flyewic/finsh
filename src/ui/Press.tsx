import type { ViewRef } from "nsh";
import { Button, type ButtonProps } from "nsh/base";
import { useFocusStop } from "../focus";
import { useHint } from "./Hint";
import type { Side } from "./place";

/** Subtle press scale and transition shared by interactive controls. */
export const pressTransition = "transition duration-150 active:scale-[0.97] motion-reduce:active:scale-100";

/**
 * `nsh/base`'s button, which a TV remote's arrows can also reach. One without
 * text on it needs a `hint`, and `keys` if a shortcut does the same.
 */
export function Press(
  props: ButtonProps & { nav?: boolean; primary?: boolean; hint?: string; keys?: string; hintSide?: Side },
) {
  const stop = useFocusStop({ nav: props.nav, primary: props.primary });
  const hasHint = props.hint !== undefined;
  const hint = hasHint
    ? useHint(() => (props.hint ? { text: props.hint, keys: props.keys, side: props.hintSide } : undefined))
    : null;
  const buttonProps = (): ButtonProps => {
    const { nav: _nav, primary: _primary, hint: _hint, keys: _keys, hintSide: _hintSide, ...rest } = props;
    return rest;
  };
  if (!hint) {
    return (
      <Button
        {...buttonProps()}
        class={`cursor-pointer disabled:cursor-default ${props.class ?? ""}`}
        ref={(ref: { node: ViewRef } | ViewRef) => stop(ref)}
      />
    );
  }
  const hintProps = () => {
    const hp = hint.props();
    const onEnter =
      "onMouseEnter" in hp && hp.onMouseEnter
        ? props.onMouseEnter
          ? (...args: Parameters<NonNullable<ButtonProps["onMouseEnter"]>>) => {
              hp.onMouseEnter();
              props.onMouseEnter?.(...args);
            }
          : hp.onMouseEnter
        : undefined;
    const onLeave =
      "onMouseLeave" in hp && hp.onMouseLeave
        ? props.onMouseLeave
          ? (...args: Parameters<NonNullable<ButtonProps["onMouseLeave"]>>) => {
              hp.onMouseLeave();
              props.onMouseLeave?.(...args);
            }
          : hp.onMouseLeave
        : undefined;
    return {
      ...hp,
      ...(onEnter ? { onMouseEnter: onEnter } : {}),
      ...(onLeave ? { onMouseLeave: onLeave } : {}),
    };
  };
  return (
    <Button
      {...buttonProps()}
      {...hintProps()}
      class={`cursor-pointer disabled:cursor-default ${props.class ?? ""}`}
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
