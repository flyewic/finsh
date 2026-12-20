import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { FinshMeta, FinshSession } from "finsh-native";

const session = new FinshSession();

function App() {
  const version = FinshMeta.version();
  const status = signal(
    session.isSignedIn ? `Signed in as ${session.username}` : "Connect a Jellyfin server",
  );

  return (
    <View
      class="flex-1 bg-background items-center justify-center gap-3"
      style={{
        paddingTop: "env(safe-area-inset-top)",
        paddingRight: "env(safe-area-inset-right)",
        paddingBottom: "env(safe-area-inset-bottom)",
        paddingLeft: "env(safe-area-inset-left)",
      }}
    >
      <Text class="text-foreground font-semibold" style={{ fontSize: 28 }}>
        Finsh
      </Text>
      <Text class="text-muted-foreground" style={{ fontSize: 15 }}>
        {status()}
      </Text>
      <Text class="text-muted-foreground" style={{ fontSize: 12 }}>
        {`v${version}`}
      </Text>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
