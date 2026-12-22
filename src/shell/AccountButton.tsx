import { keymap, Text } from "nsh";
import { openAccounts, otherAccounts, swapTo } from "../store";
import { Avatar } from "../ui/Avatar";
import { focusRing } from "../ui/Button";
import { Press } from "../ui/Press";
import { accountDisplayName, activeAvatarUrl } from "./sections";

/** Who's signed in. Opens the saved accounts, with the last used one focused on a TV. */
export function AccountButton(props: { size: number; nav?: boolean; class?: string; hintSide?: "right" | "bottom" }) {
  return (
    <Press
      nav={props.nav}
      accessibilityLabel="Switch Account"
      hint="Switch Account"
      hintSide={props.hintSide}
      onPress={() => openAccounts()}
      class={`items-center justify-center rounded-full active:opacity-70 ${focusRing} ${props.class ?? ""}`}
    >
      <Avatar name={accountDisplayName()} url={activeAvatarUrl()} size={props.size} />
    </Press>
  );
}

/** Quick-switch buttons for the most recently used other accounts. */
export function QuickAccounts(props: { max: number; compact?: boolean; rowClass?: string }) {
  return (
    <Each of={otherAccounts().slice(0, props.max)} key={(saved) => saved.id}>
      {(saved, index) =>
        props.compact ? (
          <Press
            nav
            hint={`Switch to ${saved().name}`}
            keys={index() === 0 ? "mod+shift+p" : undefined}
            hintSide="right"
            accessibilityLabel={`Switch to ${saved().name}`}
            onPress={() => void swapTo(saved())}
            class={`min-h-14 items-center justify-center gap-1 rounded-lg px-1 hover:bg-sidebar-accent/60 active:bg-sidebar-accent ${focusRing}`}
          >
            <Avatar name={saved().name} url={saved().avatarUrl} size={24} class="opacity-70" />
            <Text class="w-full truncate text-center text-xs font-medium text-sidebar-foreground">{saved().name}</Text>
          </Press>
        ) : (
          <Press
            accessibilityLabel={`Switch to ${saved().name}`}
            onPress={() => void swapTo(saved())}
            class={props.rowClass}
          >
            <Avatar name={saved().name} url={saved().avatarUrl} size={24} class="opacity-70 group-hover:opacity-100" />
            <Text class="min-w-0 flex-1 truncate text-sm font-medium text-sidebar-foreground group-hover:text-foreground">
              {saved().name}
            </Text>
            <If when={index() === 0}>
              <Text class="text-xs text-muted-foreground">{keymap.label("mod+shift+p")}</Text>
            </If>
          </Press>
        )
      }
    </Each>
  );
}
