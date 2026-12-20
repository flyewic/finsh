import { Text, View } from "nsh";
import { Tab, Tabs } from "nsh/base";
import { currentSection, openSection } from "../store";
import { focusRing } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { sections } from "./sections";

// Five tabs fit a phone. Settings opens from Home.
const tabs = sections.filter((section) => section.id !== "settings");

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
        <Each of={tabs}>
          {(section) => (
            <Tab
              selected={currentSection() === section().id}
              onPress={() => openSection(section().id)}
              class={`group flex-1 items-center justify-center gap-1 rounded-md active:opacity-70 ${focusRing}`}
            >
              <Icon name={section().icon} class="size-5 tint-sidebar-foreground group-selected:tint-sidebar-primary" />
              <Text class="text-xs font-medium text-sidebar-foreground group-selected:text-sidebar-accent-foreground">
                {section().label}
              </Text>
            </Tab>
          )}
        </Each>
      </Tabs>
    </View>
  );
}
