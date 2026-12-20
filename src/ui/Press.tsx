import { Button, type ButtonProps } from "nsh/base";
import { useFocusStop } from "../focus";

/** `nsh/base`'s button, which a TV remote's arrows can also reach. */
export function Press(props: ButtonProps & { nav?: boolean; primary?: boolean }) {
  return <Button {...props} ref={useFocusStop({ nav: props.nav, primary: props.primary })} />;
}
