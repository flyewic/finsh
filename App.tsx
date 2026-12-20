import { effect, mount, setTheme, View } from "nsh";
import { NavPage, NavStack } from "nsh/base";
import { Window } from "nsh/desktop";
import { Connect } from "./src/screens/Connect";
import { Player } from "./src/screens/Player";
import { Shell } from "./src/shell/Shell";
import { WindowBar } from "./src/shell/WindowBar";
import { mode, rootNav, type RootRoute } from "./src/store";
import { loadLayout } from "./src/layout";
import { TITLE_BAR_HEIGHT, tvTheme } from "./src/theme";

// The player is a page over the whole shell, so closing it finds the app as it was left.
const renderRoot = (route: RootRoute) =>
  route.name === "player" ? (
    <NavPage headerVisible={false} class="flex-1 bg-black">
      <Player request={route.request} />
    </NavPage>
  ) : (
    <NavPage headerVisible={false} class="flex-1 bg-background">
      <Shell />
    </NavPage>
  );

function App() {
  void loadLayout();
  effect(() => setTheme(tvTheme()));
  return (
    <If
      when={mode() === "signedOut"}
      else={
        <NavStack state={rootNav} class="flex-1">
          {renderRoot}
        </NavStack>
      }
    >
      <View class="flex-1 bg-background" style={{ paddingTop: "env(safe-area-inset-top)" }}>
        <WindowBar />
        <Connect />
      </View>
    </If>
  );
}

mount(() => (
  <Window
    id="main"
    title="Finsh"
    titleBar={{ style: "hidden", height: TITLE_BAR_HEIGHT }}
    defaultSize={{ width: 1280, height: 820 }}
    minSize={{ width: 360, height: 520 }}
  >
    <App />
  </Window>
));
