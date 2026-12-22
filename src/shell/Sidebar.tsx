import { keymap, safeArea, Scroll, Text, View } from "nsh";
import { currentSection, openAccounts, openSection, sameSection } from "../store";
import { SIDEBAR_WIDTH } from "../theme";
import { Avatar } from "../ui/Avatar";
import { focusRing } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { Press } from "../ui/Press";
import { QuickAccounts } from "./AccountButton";
import { openPalette } from "./Palette";
import { accountDisplayName, activeAvatarUrl, linkKey, type SectionLink, settings, useSectionGroups } from "./sections";
import { WindowBar } from "./WindowBar";

/** How many accounts are one press away. The rest are behind the account row. */
const QUICK_ACCOUNTS = 2;

const row = `group h-11 flex-row items-center gap-3 rounded-md px-3 transition-colors duration-100 hover:bg-sidebar-accent/60 active:bg-sidebar-accent selected:bg-sidebar-accent selected:hover:bg-sidebar-accent pointer-fine:h-9 ${focusRing}`;

function NavRow(props: { link: SectionLink }) {
  return (
    <Press
      nav
      selected={sameSection(currentSection(), props.link.section)}
      onPress={() => openSection(props.link.section)}
      class={row}
    >
      <Icon
        name={props.link.icon}
        class="tint-sidebar-foreground group-hover:tint-foreground group-selected:tint-sidebar-primary group-selected:group-hover:tint-sidebar-primary"
      />
      <Text class="flex-1 truncate text-sm font-medium text-sidebar-foreground group-hover:text-foreground group-selected:text-sidebar-accent-foreground group-selected:group-hover:text-sidebar-accent-foreground">
        {props.link.label}
      </Text>
    </Press>
  );
}

export function Sidebar() {
  const sections = useSectionGroups();
  return (
    <View
      testID="sidebar"
      role="navigation"
      class="border-r border-sidebar-border bg-sidebar"
      style={{
        width: safeArea().left + SIDEBAR_WIDTH,
        paddingTop: "env(safe-area-inset-top)",
        paddingLeft: "env(safe-area-inset-left)",
        paddingBottom: "env(safe-area-inset-bottom)",
      }}
    >
      <WindowBar class="px-5">
        <Text class="text-base font-bold text-foreground-strong">Finsh</Text>
      </WindowBar>
      <View class="px-2 pb-1 pt-2">
        <Press
          accessibilityLabel="Search"
          onPress={openPalette}
          class={`group h-11 flex-row items-center gap-3 rounded-md border border-border-strong bg-background px-3 transition-colors duration-100 hover:bg-sidebar-accent active:bg-sidebar-accent pointer-fine:h-9 ${focusRing}`}
        >
          <Icon name="search" />
          <Text class="flex-1 text-sm text-muted-foreground group-hover:text-foreground">Search</Text>
          <Text class="text-xs text-muted-foreground">{keymap.label("mod+p")}</Text>
        </Press>
      </View>
      <Scroll class="flex-1" contentClass="gap-0.5 px-2 py-2">
        <Each of={sections().primary} key={linkKey}>
          {(link) => <NavRow link={link()} />}
        </Each>
        <If when={sections().libraries.length > 0}>
          <Text class="px-3 pb-1 pt-4 text-xs font-semibold text-muted-foreground">Libraries</Text>
        </If>
        <Each of={sections().libraries} key={linkKey}>
          {(link) => <NavRow link={link()} />}
        </Each>
        <If when={sections().server.length > 0}>
          <Text class="px-3 pb-1 pt-4 text-xs font-semibold text-muted-foreground">Server</Text>
          <Each of={sections().server} key={linkKey}>
            {(link) => <NavRow link={link()} />}
          </Each>
        </If>
      </Scroll>
      <View class="border-t border-sidebar-border p-2">
        <QuickAccounts max={QUICK_ACCOUNTS} rowClass={row} />
        <View class="flex-row items-center gap-1">
          <Press
            accessibilityLabel="Switch Account"
            hint="Switch Account"
            onPress={() => openAccounts()}
            class={`${row} h-12 min-w-0 flex-1 pointer-fine:h-11`}
          >
            <Avatar name={accountDisplayName()} url={activeAvatarUrl()} size={24} />
            <Text class="min-w-0 flex-1 truncate text-sm font-medium text-foreground">{accountDisplayName()}</Text>
          </Press>
          <Press
            accessibilityLabel="Settings"
            hint="Settings"
            keys="mod+,"
            selected={currentSection().name === "settings"}
            onPress={() => openSection(settings.section)}
            class={`group size-11 items-center justify-center rounded-md transition-colors duration-100 hover:bg-sidebar-accent/60 active:bg-sidebar-accent selected:bg-sidebar-accent ${focusRing}`}
          >
            <Icon
              name="settings"
              class="group-hover:tint-foreground group-selected:tint-sidebar-primary group-selected:group-hover:tint-sidebar-primary"
            />
          </Press>
        </View>
      </View>
    </View>
  );
}
