import { Scroll, Text, View } from "nsh";
import { scale } from "../layout";
import { currentSection, openSection, sameSection } from "../store";
import { pageInset } from "../theme";
import { focusRing } from "../ui/Button";
import { Press } from "../ui/Press";
import { AccountButton } from "./AccountButton";
import { collections, discoverLinks, favorites, home, linkKey, search, settings, useLibraryLinks } from "./sections";

/** A TV's navigation: one row above the page, so Up always leads to it. */
export function TopNav() {
  const libraries = useLibraryLinks();
  return (
    <View testID="top-nav" role="navigation" style={{ paddingTop: 12 * scale(), paddingBottom: 12 * scale() }}>
      <Scroll horizontal scrollbar={false}>
        <View
          class="flex-row items-center py-1"
          style={{ paddingHorizontal: pageInset() - 14 * scale(), gap: 4 * scale() }}
        >
          <Each of={[home, ...libraries(), favorites, collections, ...discoverLinks(), search, settings]} key={linkKey}>
            {(link) => (
              <Press
                nav
                selected={sameSection(currentSection(), link().section)}
                onPress={() => openSection(link().section)}
                style={{ height: 34 * scale(), paddingHorizontal: 14 * scale() }}
                class={`group items-center justify-center rounded-full hover:bg-accent focus-visible:bg-foreground-strong selected:bg-accent selected:focus-visible:bg-foreground-strong ${focusRing}`}
              >
                <Text class="text-sm font-semibold text-muted-foreground group-selected:text-foreground-strong group-focus-visible:text-background group-selected:group-focus-visible:text-background">
                  {link().label}
                </Text>
              </Press>
            )}
          </Each>
          <AccountButton nav size={28 * scale()} />
        </View>
      </Scroll>
    </View>
  );
}
