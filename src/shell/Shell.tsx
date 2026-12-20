import { keymap, resource, View } from "nsh";
import { NavPage, NavStack } from "nsh/base";
import { Detail } from "../screens/Detail";
import { Home } from "../screens/Home";
import { Libraries } from "../screens/Libraries";
import { Genre, Library } from "../screens/Library";
import { Search } from "../screens/Search";
import { Settings } from "../screens/Settings";
import { dataVersion, Hub, nav, openSection, type Route, source } from "../store";
import { isCompact } from "../theme";
import { IconButton } from "../ui/Button";
import { BottomBar } from "./BottomBar";
import { useSidebarLinks } from "./sections";
import { Sidebar } from "./Sidebar";
import { WindowBar } from "./WindowBar";

function Screen(props: { route: Route }) {
  const { route } = props; // A page's route never changes.
  switch (route.name) {
    case "home":
      return <Home />;
    case "libraries":
      return <Libraries />;
    case "library":
      return <Library id={route.id} />;
    case "genre":
      return <Genre genre={route.genre} />;
    case "search":
      return <Search />;
    case "settings":
      return <Settings />;
    case "item":
      return <Detail id={route.id} />;
  }
}

const renderRoute = (route: Route) => (
  <NavPage headerVisible={false} class="flex-1 bg-background" animation={route.name === "item" || route.name === "genre" ? "default" : "none"}>
    <Screen route={route} />
  </NavPage>
);

function Frame() {
  const links = useSidebarLinks();
  keymap.bind("mod+k", () => openSection({ name: "search" }));
  keymap.bind("mod+,", () => openSection({ name: "settings" }));
  for (let i = 0; i < 9; i++) {
    keymap.bind(`mod+${i + 1}`, () => {
      const link = links()[i];
      if (link) openSection(link.section);
    });
  }

  return (
    <View class="flex-1 flex-row bg-background">
      <If when={!isCompact()}>
        <Sidebar />
      </If>
      <View class="min-w-0 flex-1">
        <WindowBar class="px-3">
          <If when={nav.routes().length > 1}>
            <IconButton icon="arrowLeft" label="Back" onPress={() => nav.pop()} />
          </If>
        </WindowBar>
        <NavStack state={nav} class="flex-1">
          {renderRoute}
        </NavStack>
        <If when={isCompact()}>
          <BottomBar />
        </If>
      </View>
    </View>
  );
}

/** The open library: sidebar on wide windows, bottom tab bar on narrow ones. */
export function Shell() {
  const library = source();
  const hub = resource(dataVersion, () => library.home());
  return (
    <Hub.Provider value={hub}>
      <Frame />
    </Hub.Provider>
  );
}
