import { type JSX, platform } from "nsh";
import { TitleBar } from "nsh/base";
import { TITLE_BAR_HEIGHT } from "../theme";

/** The app-drawn title bar row: drags the window. Nothing on phones. */
export function WindowBar(props: { class?: string; children?: JSX.Element }) {
  return (
    <If when={platform.desktop}>
      <TitleBar class={`flex-row items-center ${props.class ?? ""}`} style={{ height: TITLE_BAR_HEIGHT }}>
        {props.children}
      </TitleBar>
    </If>
  );
}
