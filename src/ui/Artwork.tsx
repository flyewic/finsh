import { Image, type JSX, View, type ViewStyle } from "nsh";
import type { Art } from "../types";

/**
 * The picture area of a card or hero: the server's image when there is one, else
 * a wash of the item's colors. Children sit on top.
 */
export function Artwork(props: { art: Art; url?: string; class?: string; style?: ViewStyle; children?: JSX.Element }) {
  return (
    <View
      class={`overflow-hidden bg-muted ${props.class ?? ""}`}
      style={
        props.url
          ? props.style
          : {
              ...props.style,
              backgroundImage: `radial-gradient(circle at ${props.art.x}% ${props.art.y}%, ${props.art.glow}, ${props.art.glow}00 60%), linear-gradient(160deg, ${props.art.base}, #121214)`,
            }
      }
    >
      <If when={props.url}>{(url) => <Image src={url()} class="absolute inset-0 object-cover transition-transform duration-300 group-hover:scale-[1.04] motion-reduce:group-hover:scale-100" />}</If>
      {props.children}
    </View>
  );
}
