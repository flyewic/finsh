import { Text, View } from "nsh";
import { seerrStatusOf } from "../integrations";
import { openTitle } from "../store";
import type { SeerrStatus, SeerrTitle } from "../types";
import { CardFrame } from "./Cards";

const statusLabel: Record<SeerrStatus, string> = {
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
    <CardFrame
      title={props.title.title}
      subtitle={detail()}
      accessibilityLabel={[props.title.title, detail(), statusLabel[status()]].filter(Boolean).join(", ")}
      shape="poster"
      art={props.title.art}
      url={props.title.posterUrl}
      onPress={() => openTitle(props.title)}
    >
      <StatusBadge status={status()} class="absolute bottom-2 left-2" />
    </CardFrame>
  );
}
