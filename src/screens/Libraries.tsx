import { Scroll, Text, View } from "nsh";
import { Button } from "nsh/base";
import { libraryIcon, useLibraries } from "../shell/sections";
import { Hub, openLibrary } from "../store";
import { pageInset } from "../theme";
import { focusRing } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { Empty, Page } from "../ui/Page";
import { ErrorState, LoadingState } from "../ui/Status";

/** Every library on the server. Phones reach them from here, wide windows from the sidebar. */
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
        <Scroll class="flex-1">
          <View class="gap-2 pb-8" style={{ paddingHorizontal: pageInset() }}>
            <If when={libraries().length === 0}>
              <Empty title="No libraries" hint="This account can't see any libraries on the server." />
            </If>
            <Each of={libraries()} key={(library) => library.id}>
              {(library) => (
                <Button
                  onPress={() => openLibrary(library().id)}
                  class={`min-h-14 flex-row items-center gap-3 rounded-lg border border-border-strong bg-card px-4 hover:bg-accent active:bg-secondary ${focusRing}`}
                >
                  <Icon name={libraryIcon[library().kind]} class="size-5 tint-primary" />
                  <Text class="flex-1 text-base font-medium text-foreground-strong">{library().name}</Text>
                  <Icon name="chevronRight" />
                </Button>
              )}
            </Each>
          </View>
        </Scroll>
      </If>
    </Page>
  );
}
