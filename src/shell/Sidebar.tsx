import { Scroll, Text, View } from "nsh";
import { Button } from "nsh/base";
import { currentSection, mode, openSection, sameSection, username } from "../store";
import { SIDEBAR_WIDTH } from "../theme";
import { focusRing } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { linkKey, useSidebarLinks } from "./sections";
import { WindowBar } from "./WindowBar";

export function Sidebar() {
  const links = useSidebarLinks();
  return (
    <View
      testID="sidebar"
      role="navigation"
      class="border-r border-sidebar-border bg-sidebar"
      style={{ width: SIDEBAR_WIDTH, paddingTop: "env(safe-area-inset-top)", paddingLeft: "env(safe-area-inset-left)" }}
    >
      <WindowBar class="px-5">
        <Text class="text-base font-bold text-foreground-strong">Finsh</Text>
      </WindowBar>
      <Scroll class="flex-1" contentClass="gap-0.5 px-2 py-2">
        <Each of={links()} key={linkKey}>
          {(link) => (
            <Button
              selected={sameSection(currentSection(), link().section)}
              onPress={() => openSection(link().section)}
              class={`group h-11 flex-row items-center gap-3 rounded-md px-3 transition-colors duration-100 hover:bg-sidebar-accent/60 active:bg-sidebar-accent selected:bg-sidebar-accent selected:hover:bg-sidebar-accent pointer-fine:h-9 ${focusRing}`}
            >
              <Icon
                name={link().icon}
                class="tint-sidebar-foreground group-hover:tint-foreground group-selected:tint-sidebar-primary group-selected:group-hover:tint-sidebar-primary"
              />
              <Text class="flex-1 truncate text-sm font-medium text-sidebar-foreground group-hover:text-foreground group-selected:text-sidebar-accent-foreground group-selected:group-hover:text-sidebar-accent-foreground">
                {link().label}
              </Text>
            </Button>
          )}
        </Each>
      </Scroll>
      <View class="border-t border-sidebar-border px-5 py-3">
        <Text class="truncate text-xs text-muted-foreground">{mode() === "demo" ? "Demo Preview" : username()}</Text>
      </View>
    </View>
  );
}
