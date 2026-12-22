import { keymap, platform, untracked, View } from "nsh";
import { NavPage, NavStack } from "nsh/base";
import { createCachedResource } from "../data/async";
import { Admin } from "../screens/Admin";
import { Collections } from "../screens/Collections";
import { Detail } from "../screens/Detail";
import { Discover } from "../screens/Discover";
import { Home } from "../screens/Home";
import { Libraries } from "../screens/Libraries";
import { Favorites, Genre, Library } from "../screens/Library";
import { Person } from "../screens/Person";
import { Search } from "../screens/Search";
import { ConnectSeerr, RatingSites } from "../screens/Services";
import { Settings } from "../screens/Settings";
import { Title } from "../screens/Title";
import { loadIntegrations } from "../integrations";
import { dataVersion, Hub, invalidateData, isPushed, nav, openSearch, openSection, rootNav, type Route, source, swapBack } from "../store";
import { bindArrows, FocusScope, moveFocus } from "../focus";
import { isTv, layout } from "../layout";
import { IconButton } from "../ui/Button";
import { BottomBar } from "./BottomBar";
import { MiniPlayer } from "./MiniPlayer";
import { closePalette, Palette, paletteOpen } from "./Palette";
import { stopMusic } from "../player/music";
import { home, settings, useLibraryLinks } from "./sections";
import { Sidebar } from "./Sidebar";
import { NavRail } from "./NavRail";
import { TopNav } from "./TopNav";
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
    case "favorites":
      return <Favorites />;
    case "collections":
      return <Collections />;
    case "genre":
      return <Genre genre={route.genre} />;
    case "person":
      return <Person id={route.id} name={route.personName} />;
    case "search":
      return <Search text={route.text} />;
    case "discover":
      return <Discover text={route.text} />;
    case "title":
      return <Title title={route.title} />;
    case "connectSeerr":
      return <ConnectSeerr />;
    case "ratingSites":
      return <RatingSites />;
    case "admin":
      return <Admin />;
    case "settings":
      return <Settings />;
    case "item":
      return <Detail id={route.id} />;
  }
}

/** The player isn't open over the shell. */
const atShell = () => rootNav.routes().length === 1;

const renderRoute = (route: Route) => (
  <NavPage
    headerVisible={false}
    class="flex-1 bg-background"
    animation={isPushed(route) ? "default" : "none"}
  >
    <FocusScope.Provider value={() => atShell() && nav.routes().at(-1) === route}>
      <Screen route={route} />
    </FocusScope.Provider>
  </NavPage>
);

function PageBar(props: { class?: string }) {
  return (
    <WindowBar class={`px-3 ${props.class ?? ""}`}>
      <If when={nav.routes().length > 1}>
        <IconButton
          icon="arrowLeft"
          label="Back"
          onPress={() => nav.pop()}
          class="hover:bg-foreground-strong/15"
        />
      </If>
    </WindowBar>
  );
}

function Frame() {
  const libraries = useLibraryLinks();
  const links = () => [home, ...libraries(), settings];
  const canShortcut = () => atShell() && !paletteOpen();
  keymap.bind("mod+f", () => {
    if (canShortcut()) openSearch();
  });
  keymap.bind("mod+r", () => {
    if (canShortcut()) invalidateData();
  });
  keymap.bind("mod+,", () => {
    if (canShortcut()) openSection({ name: "settings" });
  });
  keymap.bind("mod+shift+p", () => {
    if (canShortcut()) swapBack();
  });
  for (let i = 0; i < 9; i++) {
    keymap.bind(`mod+${i + 1}`, () => {
      if (!canShortcut()) return;
      const link = links()[i];
      if (link) openSection(link.section);
    });
  }

  bindArrows(canShortcut, moveFocus);

  return (
    <View class="flex-1 flex-row bg-background">
      <Palette />
      <If when={layout() === "desktop"}>
        <Sidebar />
      </If>
      <If when={layout() === "tablet"}>
        <NavRail />
      </If>
      <View class="min-w-0 flex-1">
        <If when={isTv()}>
          <PageBar />
          <TopNav />
        </If>
        <NavStack state={nav} class="flex-1">
          {renderRoute}
        </NavStack>
        {/* Pages scroll up to the window's edge. Only shade the bar when a back button floats over content. */}
        <If when={platform.desktop && !isTv()}>
          <If when={nav.routes().length > 1}>
            <View class="pointer-events-none absolute inset-x-0 top-0 h-16 bg-linear-to-b from-background/90 to-transparent" />
          </If>
          <PageBar class="absolute inset-x-0 top-0" />
        </If>
        <MiniPlayer />
        <If when={layout() === "phone"}>
          <BottomBar />
        </If>
      </View>
    </View>
  );
}

/** Another account starts over: nothing of the last one may stay on screen. */
export function Shell() {
  return <Each of={[source()]}>{() => <Open />}</Each>;
}

/** The open library: sidebar on wide windows, bottom tab bar on narrow ones. */
function Open() {
  const library = source();
  untracked(() => {
    closePalette();
    stopMusic();
    void loadIntegrations();
  });
  const hub = createCachedResource(
    dataVersion,
    library.cachedHome ? () => library.cachedHome!() : undefined,
    () => library.home(),
  );
  return (
    <Hub.Provider value={hub}>
      <FocusScope.Provider value={atShell}>
        <Frame />
      </FocusScope.Provider>
    </Hub.Provider>
  );
}
