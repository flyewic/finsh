import { safeArea, Scroll, Text, View } from "nsh";
import { currentSection, openSection, otherAccounts, sameSection, swapTo } from "../store";
import { NAV_RAIL_WIDTH } from "../theme";
import { Avatar } from "../ui/Avatar";
import { focusRing } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { Press } from "../ui/Press";
import { AccountButton } from "./AccountButton";
import { adminLinks, collections, discoverLinks, favorites, home, linkKey, search, type SectionLink, settings, useLibraryLinks } from "./sections";
import { WindowBar } from "./WindowBar";

function RailButton(props: { link: SectionLink }) {
  return (
    <Press
      nav
      selected={sameSection(currentSection(), props.link.section)}
      onPress={() => openSection(props.link.section)}
      class={`group min-h-14 items-center justify-center gap-1 rounded-lg px-1 transition-colors duration-100 hover:bg-sidebar-accent/60 active:bg-sidebar-accent selected:bg-sidebar-accent ${focusRing}`}
    >
      <Icon
        name={props.link.icon}
        class="size-5 tint-sidebar-foreground group-hover:tint-foreground group-selected:tint-sidebar-primary group-selected:group-hover:tint-sidebar-primary"
      />
      <Text class="w-full truncate text-center text-xs font-medium text-sidebar-foreground group-selected:text-sidebar-accent-foreground">
        {props.link.label}
      </Text>
    </Press>
  );
}

/** A tablet's navigation: every library under a thumb, without a sidebar's width. */
export function NavRail() {
  const libraries = useLibraryLinks();
  return (
    <View
      testID="nav-rail"
      role="navigation"
      class="border-r border-sidebar-border bg-sidebar"
      style={{
        width: safeArea().left + NAV_RAIL_WIDTH,
        paddingTop: "env(safe-area-inset-top)",
        paddingLeft: "env(safe-area-inset-left)",
        paddingBottom: "env(safe-area-inset-bottom)",
      }}
    >
      <WindowBar />
      <Scroll class="flex-1" contentClass="gap-1 px-2 py-2">
        <Each of={[home, search, favorites, collections, ...discoverLinks(), ...libraries(), ...adminLinks()]} key={linkKey}>
          {(link) => <RailButton link={link()} />}
        </Each>
      </Scroll>
      <View class="items-stretch gap-1 p-2">
        <Each of={otherAccounts().slice(0, 1)} key={(saved) => saved.id}>
          {(saved) => (
            <Press
              nav
              hint={`Switch to ${saved().name}`}
              keys="mod+shift+p"
              hintSide="right"
              accessibilityLabel={`Switch to ${saved().name}`}
              onPress={() => void swapTo(saved())}
              class={`min-h-14 items-center justify-center gap-1 rounded-lg px-1 hover:bg-sidebar-accent/60 active:bg-sidebar-accent ${focusRing}`}
            >
              <Avatar name={saved().name} url={saved().avatarUrl} size={24} class="opacity-70" />
              <Text class="w-full truncate text-center text-xs font-medium text-sidebar-foreground">{saved().name}</Text>
            </Press>
          )}
        </Each>
        <AccountButton nav hintSide="right" size={32} class="h-12" />
        <RailButton link={settings} />
      </View>
    </View>
  );
}
