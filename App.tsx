import { mount, View } from "nsh";
import { Window } from "nsh/desktop";
import { Connect } from "./src/screens/Connect";
import { Shell } from "./src/shell/Shell";
import { WindowBar } from "./src/shell/WindowBar";
import { mode } from "./src/store";
import { TITLE_BAR_HEIGHT } from "./src/theme";

function App() {
  return (
    <If when={mode() === "signedOut"} else={<Shell />}>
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
