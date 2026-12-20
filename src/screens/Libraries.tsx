import { Text, View } from "nsh";
import { collections, libraryIcon, useLibraries } from "../shell/sections";
import { Hub, openFavorites, openLibrary, openSection } from "../store";
import { pageInset } from "../theme";
import { focusRing } from "../ui/Button";
import { Icon, type IconName } from "../ui/Icon";
import { Empty, Page } from "../ui/Page";
import { ErrorState, LoadingState } from "../ui/Status";
import { Press } from "../ui/Press";

function Row(props: { icon: IconName; label: string; onPress: () => void }) {
  return (
    <Press
      onPress={props.onPress}
      class={`min-h-14 flex-row items-center gap-3 rounded-lg border border-border-strong bg-card px-4 hover:bg-accent active:bg-secondary ${focusRing}`}
    >
      <Icon name={props.icon} class="size-5 tint-primary" />
      <Text class="flex-1 text-base font-medium text-foreground-strong">{props.label}</Text>
      <Icon name="chevronRight" />
    </Press>
  );
}

/** Favorites and every library on the server. Phones reach them from here, wide windows from the sidebar. */
export function Libraries() {
  const hub = Hub()!;
  const libraries = useLibraries();
  return (
    <Page title="Libraries">
      <If
        when={hub()}
        else={
          <If when={hub.error()} else={<LoadingState label="Loading libraries" />}>
            <ErrorState title="Couldn't load the libraries" error={hub.error()} onRetry={hub.refetch} />
          </If>
        }
      >
        <View class="gap-2 pb-8" style={{ paddingHorizontal: pageInset() }}>
          <Row icon="heart" label="Favorites" onPress={openFavorites} />
          <Row icon={collections.icon} label="Collections" onPress={() => openSection({ name: "collections" })} />
          <If when={libraries().length === 0}>
            <Empty title="No libraries" hint="This account can't see any libraries on the server." />
          </If>
          <Each of={libraries()} key={(library) => library.id}>
            {(library) => (
              <Row icon={libraryIcon[library().kind]} label={library().name} onPress={() => openLibrary(library().id)} />
            )}
          </Each>
        </View>
      </If>
    </Page>
  );
}
