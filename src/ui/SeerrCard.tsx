import { Text, View } from "nsh";
import { seerrStatusOf } from "../integrations";
import { isTv } from "../layout";
import { openTitle } from "../store";
import { ASPECT } from "../theme";
import type { SeerrStatus, SeerrTitle } from "../types";
import { Artwork } from "./Artwork";
import { focusLift, focusRing } from "./Button";
import { Press } from "./Press";

export const statusLabel: Record<SeerrStatus, string> = {
  unknown: "",
  pending: "Waiting for approval",
  processing: "Requested",
  partially_available: "Partly in library",
  available: "In library",
  declined: "Declined",
};

export function StatusBadge(props: { status: SeerrStatus; class?: string }) {
  return (
    <If when={statusLabel[props.status]}>
      {(label) => (
        <View
          class={`self-start rounded-sm px-1.5 py-0.5 ${props.status === "available" || props.status === "partially_available" ? "bg-primary" : "bg-black/80"} ${props.class ?? ""}`}
        >
          <Text
            class={`text-xs font-semibold ${props.status === "available" || props.status === "partially_available" ? "text-primary-foreground" : "text-white"}`}
          >
            {label()}
          </Text>
        </View>
      )}
    </If>
  );
}

/** Something Seerr knows, with whether it's here or on its way. */
export function SeerrCard(props: { title: SeerrTitle }) {
  const status = () => seerrStatusOf(props.title);
  const detail = () => [props.title.kind === "movie" ? "Movie" : "Show", props.title.year].filter(Boolean).join(" · ");
  return (
    <Press
      accessibilityLabel={[props.title.title, detail(), statusLabel[status()]].filter(Boolean).join(", ")}
      onPress={() => openTitle(props.title)}
      class={`group gap-2 rounded-lg transition-transform duration-150 active:scale-[0.97] motion-reduce:active:scale-100 ${focusRing} ${isTv() ? focusLift : ""}`}
    >
      <View style={{ aspectRatio: ASPECT.poster }}>
        <Artwork
          art={props.title.art}
          url={props.title.posterUrl}
          class="flex-1 rounded-lg border border-white/10 group-hover:border-white/40"
        >
          <StatusBadge status={status()} class="absolute bottom-2 left-2" />
        </Artwork>
      </View>
      <View class="gap-0.5">
        <Text class="truncate text-sm font-medium text-foreground-strong">{props.title.title}</Text>
        <Text class="truncate text-xs text-muted-foreground">{detail()}</Text>
      </View>
    </Press>
  );
}
