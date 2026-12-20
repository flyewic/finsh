import { Text, View } from "nsh";
import { Tab, Tabs } from "nsh/base";
import { currentSection, openSection } from "../store";
import { focusRing } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { linkKey, tabs } from "./sections";

const selectedTab = () => {
  const { name } = currentSection();
  return name === "library" || name === "favorites" || name === "collections" ? "libraries" : name;
};

export function BottomBar() {
  return (
    <View
      testID="tab-bar"
      class="border-t border-border-strong bg-sidebar"
      style={{
        paddingBottom: "env(safe-area-inset-bottom)",
        paddingLeft: "env(safe-area-inset-left)",
        paddingRight: "env(safe-area-inset-right)",
      }}
    >
      <Tabs orientation="horizontal" accessibilityLabel="Sections" class="h-14 flex-row">
        <Each of={tabs()} key={linkKey}>
          {(link) => (
            <Tab
              selected={selectedTab() === link().section.name}
              onPress={() => openSection(link().section)}
              class={`group flex-1 items-center justify-center gap-1 rounded-md active:opacity-70 ${focusRing}`}
            >
              <Icon name={link().icon} class="size-5 tint-sidebar-foreground group-selected:tint-sidebar-primary" />
              <Text class="text-xs font-medium text-sidebar-foreground group-selected:text-sidebar-accent-foreground">
                {link().label}
              </Text>
            </Tab>
          )}
        </Each>
      </Tabs>
    </View>
  );
}
