import { mode, openAccounts, username } from "../store";
import { Avatar } from "../ui/Avatar";
import { focusRing } from "../ui/Button";
import { Press } from "../ui/Press";

/** Who's signed in. Opens the saved accounts, with the last used one focused on a TV. */
export function AccountButton(props: { size: number; nav?: boolean; class?: string }) {
  return (
    <Press
      nav={props.nav}
      accessibilityLabel="Switch Account"
      onPress={() => openAccounts()}
      class={`items-center justify-center rounded-full active:opacity-70 ${focusRing} ${props.class ?? ""}`}
    >
      <Avatar name={mode() === "demo" ? "Demo Preview" : username()} size={props.size} />
    </Press>
  );
}
