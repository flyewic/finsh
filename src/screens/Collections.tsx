import { signal, Text, View } from "nsh";
import { errorText } from "../data/bridge";
import { createPager } from "../data/pager";
import { plural } from "../format";
import { invalidateData, mode, source } from "../store";
import type { MediaKind } from "../types";
import { Button } from "../ui/Button";
import { Field } from "../ui/Field";
import { MediaGrid } from "../ui/MediaGrid";
import { Notice } from "../ui/Notice";
import { Empty, PageHeader } from "../ui/Page";
import { Segmented } from "../ui/Segmented";

type Tab = "box_set" | "playlist";

const TABS: { value: Tab; label: string }[] = [
  { value: "box_set", label: "Collections" },
  { value: "playlist", label: "Playlists" },
];

export function Collections() {
  const tab = signal<Tab>("box_set");
  const creating = signal(false);
  const newName = signal("");
  const busy = signal(false);
  const notice = signal("");
  const kinds = (): MediaKind[] => [tab()];
  const pager = createPager(() => ({ kinds: kinds(), sort: "title" }));

  async function create() {
    const trimmed = newName().trim();
    if (!trimmed || busy()) return;
    busy.set(true);
    notice.set("");
    try {
      await source().createPlaylist(trimmed, []);
      newName.set("");
      creating.set(false);
      invalidateData();
    } catch (err) {
      notice.set(errorText(err));
    } finally {
      busy.set(false);
    }
  }

  return (
    <MediaGrid
      testID="collections-grid"
      pager={pager}
      header={
        <PageHeader
          title="Collections"
          detail={
            pager.starting() || pager.error()
              ? undefined
              : plural(pager.total(), tab() === "box_set" ? "collection" : "playlist")
          }
          corner={
            <If when={tab() === "playlist" && mode() === "signedIn"}>
              <Button
                icon="plus"
                label="New Playlist"
                onPress={() => {
                  creating.set(!creating());
                  notice.set("");
                }}
              />
            </If>
          }
          tools={
            <View class="gap-3">
              <Segmented label="Collections or playlists" options={TABS} value={tab()} onChange={tab.set} />
              <If when={creating() && tab() === "playlist"}>
                <View class="max-w-[440px] flex-row items-end gap-2">
                  <View class="flex-1">
                    <Field
                      label="Playlist name"
                      placeholder="Weekend Watchlist"
                      value={newName()}
                      onChange={newName.set}
                      onSubmit={() => void create()}
                    />
                  </View>
                  <Button variant="primary" label="Create" busy={busy()} onPress={() => void create()} />
                </View>
              </If>
              <If when={notice()}>{(msg) => <Notice text={msg()} />}</If>
            </View>
          }
        />
      }
      empty={
        <Empty
          title={tab() === "box_set" ? "No collections yet" : "No playlists yet"}
          hint={
            tab() === "box_set"
              ? "Box sets created in Jellyfin appear here."
              : "Create a playlist here or add titles from any details page."
          }
        />
      }
    />
  );
}
