import { cleanup, signal } from "nsh";
import { invalidateData, source } from "../store";
import type { MediaItem } from "../types";
import { focusRing } from "./Button";
import { Icon } from "./Icon";
import { Press, pressTransition } from "./Press";

/**
 * A mark the user sets on an item. It shows at once, and goes back when the
 * server refuses it. `onError` gets what to say then.
 */
function createMark(saved: () => boolean, save: (next: boolean) => Promise<void>, onError: (error: unknown) => void) {
  const wanted = signal<boolean | null>(null);
  let inFlight = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let disposed = false;
  cleanup(() => {
    disposed = true;
    clearTimeout(timer);
  });
  return {
    on: () => wanted() ?? saved(),
    async toggle() {
      if (inFlight) return;
      clearTimeout(timer);
      timer = undefined;
      inFlight = true;
      const next = !(wanted() ?? saved());
      wanted.set(next);
      try {
        await save(next);
        // What's on screen is loaded again and then agrees. Lists elsewhere depend on it too.
        invalidateData();
      } catch (error) {
        onError(error);
        if (!disposed) wanted.set(null);
        return;
      } finally {
        inFlight = false;
      }
      if (!disposed) {
        timer = setTimeout(() => {
          timer = undefined;
          wanted.set(null);
        }, SETTLE_MS);
      }
    },
  };
}
/** How long a saved mark outlives its request, so the reload doesn't show the old one first. */
const SETTLE_MS = 800;

const round = `items-center justify-center rounded-full border border-border-strong bg-secondary hover:bg-border-strong ${pressTransition} ${focusRing}`;

export function WatchedButton(props: { item: MediaItem; onError: (error: unknown) => void; class: string; name?: string }) {
  const library = source();
  const mark = createMark(
    () => props.item.played,
    (next) => library.setPlayed(props.item.id, next),
    (error) => props.onError(error),
  );
  return (
    <Press
      hint={mark.on() ? "Mark as unwatched" : "Mark as watched"}
      accessibilityLabel={`Mark ${props.name ? `${props.name} ` : ""}as ${mark.on() ? "unwatched" : "watched"}`}
      onPress={() => void mark.toggle()}
      class={`${round} ${props.class}`}
    >
      <Icon name="check" class={`size-5 ${mark.on() ? "tint-primary" : "tint-muted-foreground"}`} />
    </Press>
  );
}

export function FavoriteButton(props: { item: MediaItem; onError: (error: unknown) => void; class: string }) {
  const library = source();
  const mark = createMark(
    () => props.item.isFavorite,
    (next) => library.setFavorite(props.item.id, next),
    (error) => props.onError(error),
  );
  return (
    <Press
      hint={mark.on() ? "Remove from favorites" : "Add to favorites"}
      accessibilityLabel={mark.on() ? "Remove from favorites" : "Add to favorites"}
      onPress={() => void mark.toggle()}
      class={`${round} ${props.class}`}
    >
      <Icon
        name={mark.on() ? "heartFilled" : "heart"}
        class={`size-5 ${mark.on() ? "tint-destructive" : "tint-muted-foreground"}`}
      />
    </Press>
  );
}
