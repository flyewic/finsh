import { keymap, View } from "nsh";
import { NavPage, NavStack } from "nsh/base";
import { Detail } from "../screens/Detail";
import { Home } from "../screens/Home";
import { Library } from "../screens/Library";
import { Search } from "../screens/Search";
import { Settings } from "../screens/Settings";
import { nav, openSection, type Route, type Section } from "../store";
import { isCompact } from "../theme";
import { IconButton } from "../ui/Button";
import { BottomBar } from "./BottomBar";
import { sections } from "./sections";
import { Sidebar } from "./Sidebar";
import { WindowBar } from "./WindowBar";

function SectionScreen(props: { section: Section }) {
  switch (props.section) {
    case "home":
      return <Home />;
    case "search":
      return <Search />;
    case "settings":
      return <Settings />;
    case "movies":
    case "shows":
    case "music":
      return <Library section={props.section} />;
  }
}

const renderRoute = (route: Route) => (
  <NavPage headerVisible={false} class="flex-1 bg-background" animation={route.name === "item" ? "default" : "none"}>
    {route.name === "item" ? <Detail id={route.id} /> : <SectionScreen section={route.section} />}
  </NavPage>
);

/** The signed-in app: sidebar on wide windows, bottom tab bar on narrow ones. */
export function Shell() {
  keymap.bind("mod+k", () => openSection("search"));
  keymap.bind("mod+,", () => openSection("settings"));
  sections.slice(0, 5).forEach((section, i) => keymap.bind(`mod+${i + 1}`, () => openSection(section.id)));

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
