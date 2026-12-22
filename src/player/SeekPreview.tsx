import { Image, signal, Text, View } from "nsh";
import { clock } from "../format";
import { isCompact, scale } from "../layout";
import type { Chapter, Trickplay } from "../types";
import { thumbAt } from "./trickplay";

/** The moment under the mouse or the thumb, over the timeline. `left` and `width` are the timeline's. */
export function SeekPreview(props: {
  ms: number;
  left: number;
  width: number;
  chapter?: Chapter;
  trickplay?: Trickplay;
  sheetUrl: (trickplay: Trickplay, sheet: number) => string;
}) {
  const own = signal(0);
  const left = () => Math.max(0, Math.min(props.left - own() / 2, props.width - own()));
  return (
    <View
      testID="seek-preview"
      onLayout={({ bounds }) => own() !== bounds.size.width && own.set(bounds.size.width)}
      class="pointer-events-none absolute bottom-full mb-1 items-center gap-1 rounded-lg bg-black/80 p-1.5"
      style={{ left: left(), opacity: own() ? 1 : 0 }}
    >
      <If when={props.trickplay && props.trickplay.width > 0 ? props.trickplay : undefined}>
        {(trickplay) => {
          const width = () => (isCompact() ? 160 : 240) * scale();
          const height = () => (width() * trickplay().height) / trickplay().width;
          const thumb = () => thumbAt(trickplay(), props.ms);
          return (
            <View class="overflow-hidden rounded-md bg-muted" style={{ width: width(), height: height() }}>
              <If when={thumb()}>
                {(at) => (
                  <Image
                    src={props.sheetUrl(trickplay(), at().sheet)}
                    fadeDuration={0}
                    class="absolute object-fill"
                    style={{
                      left: -at().column * width(),
                      top: -at().row * height(),
                      width: trickplay().columns * width(),
                      height: trickplay().rows * height(),
                    }}
                  />
                )}
              </If>
            </View>
          );
        }}
      </If>
      <If when={props.chapter}>
        {(chapter) => (
          <Text class="truncate px-1 text-xs text-white/75" style={{ maxWidth: 240 * scale() }}>
            {chapter().name}
          </Text>
        )}
      </If>
      <Text class="px-1 text-xs font-semibold tabular-nums text-white">{clock(props.ms)}</Text>
    </View>
  );
}
