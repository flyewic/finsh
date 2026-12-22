import { effect, type JSX, mount, setTheme, signal, View } from "nsh";
import { NavPage, NavStack } from "nsh/base";
import { Window } from "nsh/desktop";
import { bindArrows, FocusScope, moveFocus } from "./src/focus";
import { Accounts } from "./src/screens/Accounts";
import { Connect } from "./src/screens/Connect";
import { Player } from "./src/screens/Player";
import { Shell } from "./src/shell/Shell";
import { HintLayer } from "./src/ui/Hint";
import { WindowBar } from "./src/shell/WindowBar";
import { accounts, type ConnectPrefill, loadAccounts, mode, rootNav, type RootRoute } from "./src/store";
import { loadLayout } from "./src/layout";
import { TITLE_BAR_HEIGHT, tvTheme } from "./src/theme";

// The player is a page over the whole shell, so closing it finds the app as it was left.
const renderRoot = (route: RootRoute) => {
  switch (route.name) {
    case "player":
      return (
        <NavPage headerVisible={false} class="flex-1 bg-black">
          <FocusScope.Provider value={() => rootNav.routes().at(-1) === route}>
            <Player request={route.request} />
          </FocusScope.Provider>
        </NavPage>
      );
    case "accounts":
    case "connect":
      return (
        <NavPage headerVisible={false} class="flex-1 bg-background">
          <FocusScope.Provider value={() => rootNav.routes().at(-1) === route}>
            <Bare>
              {route.name === "accounts" ? (
                <Accounts notice={route.notice} />
              ) : (
                <Connect prefill={route.prefill} onBack={() => rootNav.pop()} />
              )}
            </Bare>
          </FocusScope.Provider>
        </NavPage>
      );
    case "shell":
      return (
        <NavPage headerVisible={false} class="flex-1 bg-background">
          <Shell />
        </NavPage>
      );
  }
};

/** A screen without the navigation. */
function Bare(props: { children: JSX.Element }) {
  return (
    <View class="flex-1 bg-background" style={{ paddingTop: "env(safe-area-inset-top)" }}>
      <WindowBar />
      {props.children}
    </View>
  );
}

/** The saved accounts, or the sign-in form when there are none or the user wants another. */
function SignedOut() {
  const adding = signal<{ prefill?: ConnectPrefill } | null>(null);
  return (
    <Bare>
      <If
        when={accounts().length > 0 && !adding()}
        else={<Connect prefill={adding()?.prefill} onBack={accounts().length > 0 ? () => adding.set(null) : undefined} />}
      >
        <Accounts onAdd={(prefill) => adding.set({ prefill })} />
      </If>
    </Bare>
  );
}

const isAccountPage = () => {
  const top = rootNav.routes().at(-1)?.name;
  return top === "accounts" || top === "connect";
};

function App() {
  void loadLayout();
  void loadAccounts();
  // The shell binds its own, for its pages.
  bindArrows(() => mode() === "signedOut" || isAccountPage(), moveFocus);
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
      <SignedOut />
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
    <HintLayer />
  </Window>
));
