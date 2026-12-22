// The real bridge against the mock server. Not part of `nsh test`, which needs no server:
//   malm run mock-server
//   XDG_DATA_HOME=$(mktemp -d) nsh test .e2e/live.test.tsx
// Without XDG_DATA_HOME it would sign in with your own Finsh data folder.
import { type App, expect, open, test } from "nsh/test";

const SERVER = "http://127.0.0.1:8096";

async function connect(): Promise<App> {
  const app = await open("../App.tsx", { platform: "linux", width: 1280, height: 820 });
  // An earlier test may have left its session for this launch.
  if (!app.shows("id:server-url")) {
    await app.press("id:sidebar >> role:button[Settings]");
    await app.press("role:button[Sign Out]");
    await app.waitFor("id:server-url");
  }
  // Signing out leaves the last address in the field.
  await app.clear("id:server-url");
  await app.type("id:server-url", SERVER);
  return app;
}

async function signIn(): Promise<App> {
  const app = await connect();
  await app.type("id:username", "ada");
  await app.type("id:password", "secret");
  await app.press("role:button[Sign In]");
  await app.waitFor("label:My Media");
  return app;
}

test("a wrong password says so", async () => {
  const app = await connect();
  await app.type("id:username", "ada");
  await app.type("id:password", "wrong");
  await app.press("role:button[Sign In]");
  await app.waitFor("text:/don't match an account/");
});

test("signs in, shows the server's libraries and signs out", async () => {
  const app = await signIn();
  for (const library of ["Movies", "TV Shows", "Anime", "Music"]) {
    expect(app.shows(`id:sidebar >> role:button[${library}]`)).toBe(true);
  }
  await app.press("id:sidebar >> role:button[Anime]");
  await app.waitFor("text:1 show");
  await app.press("id:sidebar >> role:button[Settings]");
  expect(app.texts()).toContain("ada");
  await app.press("role:button[Sign Out]");
  await app.waitFor("text:Connect a Jellyfin server");
});

test("the playlist button doesn't move the page", async () => {
  const app = await signIn();
  await app.press("id:sidebar >> role:button[Collections]");
  await app.waitFor("role:tab[Playlists]");
  const top = app.layout("role:tab[Playlists]")!.y;
  await app.press("role:tab[Playlists]");
  await app.waitFor("role:button[New Playlist]");
  expect(app.layout("role:tab[Playlists]")!.y).toBe(top);
  await app.press("id:sidebar >> role:button[Settings]");
  await app.press("role:button[Sign Out]");
  await app.waitFor("id:server-url");
});

test("quick connect shows a code and signs in once it's approved", async () => {
  const app = await connect();
  await app.press("role:tab[Quick Connect]");
  await app.press("role:button[Get Code]");
  await app.waitFor("id:quick-connect-code");
  await app.press("role:button[Cancel]");
  expect(app.shows("role:button[Get Code]")).toBe(true);
  await app.press("role:button[Get Code]");
  await app.waitFor("id:quick-connect-code");
  await app.waitFor("id:home", { timeout: 15_000 });
});

test("a movie shows its scores, cast and tracks", async () => {
  const app = await signIn();
  await app.press("id:sidebar >> role:button[Movies]");
  await app.waitFor("role:button[/^Dune: Part Two/]");
  await app.press("role:button[/^Dune: Part Two/]");
  await app.waitFor("text:Critics 92%");
  for (const text of ["8.5", "Timothee Chalamet", "Legendary Pictures, Warner Bros."]) {
    expect(app.texts()).toContain(text);
  }
  expect(app.shows("text:/TrueHD/")).toBe(true);
});

test("a show plays its next episode", async () => {
  const app = await signIn();
  await app.press("id:sidebar >> role:button[TV Shows]");
  await app.waitFor("role:button[/^Severance/]");
  await app.press("role:button[/^Severance/]");
  await app.waitFor("text:Resume S1 E2");
  await app.press("id:play");
  await app.waitFor("text:S1 E2 · Half Loop");
  await app.press("role:button[Close player]");
  expect(app.shows("text:Resume S1 E2")).toBe(true);
});

test("search asks the server", async () => {
  const app = await signIn();
  await app.keyboard.press("mod+f");
  await app.type("id:search-input", "arrival");
  await app.waitFor("text:1 result");
  expect(app.shows("role:button[/^Arrival/]")).toBe(true);
});

test("Home keeps each library's new items apart", async () => {
  const app = await signIn();
  for (const library of ["Movies", "TV Shows", "Anime", "Music"]) {
    await app.waitFor(`label:Recently Added in ${library}`);
  }
  const anime = "label:Recently Added in Anime >> role:button";
  expect(app.shows(`${anime}[/^Frieren/]`)).toBe(true);
  expect(app.shows(`label:Recently Added in TV Shows >> role:button[/^Frieren/]`)).toBe(false);
});

test("filters reach the server", async () => {
  const app = await signIn();
  await app.press("id:sidebar >> role:button[TV Shows]");
  await app.waitFor("text:1 show");
  await app.press("role:tab[Watched]");
  await app.waitFor("text:Nothing watched");
  await app.press("id:sidebar >> role:button[Movies]");
  await app.waitFor("role:button[/^Spirited Away/]");
  await app.press("role:button[/^Spirited Away/]");
  await app.waitFor("role:button[Animation]");
  await app.press("role:button[Animation]");
  await app.waitFor("text:1 item");
});

test("the next launch is still signed in", async () => {
  const first = await signIn();
  first.dispose();
  const second = await open("../App.tsx", { platform: "linux", width: 1280, height: 820 });
  await second.waitFor("label:My Media");
  expect(second.texts()).toContain("ada");
  await second.press("id:sidebar >> role:button[Settings]");
  await second.press("role:button[Sign Out]");
  await second.waitFor("text:Connect a Jellyfin server");
});

test("accounts switch without a password, and the last one stays a press away", async () => {
  const app = await signIn();
  await app.press("id:sidebar >> role:button[Movies]");
  await app.press("id:sidebar >> role:button[Switch Account]");
  await app.press("role:button[Add Account]");
  // The server's own list of people. Kids has no password.
  await app.waitFor("label:People on this server >> role:button[Kids]");
  await app.press("label:People on this server >> role:button[Kids]");
  await app.waitFor("label:My Media");
  await app.waitFor("id:sidebar >> role:button[Switch to ada]");
  expect(app.shows("id:sidebar >> role:button[Switch to Kids]")).toBe(false);

  await app.press("id:sidebar >> role:button[Switch Account]");
  await app.press("role:button[/^ada,/]");
  await app.waitFor("label:My Media");
  await app.waitFor("id:sidebar >> role:button[Switch to Kids]");
  expect(app.shows("id:sidebar >> role:button[Switch to ada]")).toBe(false);

  // The shortcut flips between the last two, and a restart keeps who was last.
  await app.keyboard.press("mod+shift+p");
  await app.waitFor("id:sidebar >> role:button[Switch to ada]");
  await app.press("id:sidebar >> role:button[Switch to ada]");
  await app.waitFor("id:sidebar >> role:button[Switch to Kids]");
  const again = await open("../App.tsx", { platform: "linux", width: 1280, height: 820, storage: app.storage() });
  try {
    await again.waitFor("id:sidebar >> role:button[Switch to Kids]");
    expect(again.texts()).toContain("ada");
  } finally {
    again.dispose();
  }

  // Signing out of one leaves the other.
  await app.press("id:sidebar >> role:button[Settings]");
  expect(app.shows("role:button[/^Remove Kids/]")).toBe(true);
  await app.press("role:button[Sign Out]");
  await app.waitFor("id:accounts");
  expect(app.shows("role:button[/^ada,/]")).toBe(false);
  await app.press("role:button[/^Kids,/]");
  await app.waitFor("label:My Media");
  await app.press("id:sidebar >> role:button[Settings]");
  await app.press("role:button[Sign Out]");
  await app.waitFor("id:server-url");
});

test("marks reach the server, and people have pages", async () => {
  const app = await signIn();
  await app.press("id:sidebar >> role:button[Movies]");
  await app.press("role:button[/^Dune/]");
  await app.waitFor("role:button[/^Mark as/]");
  if (app.shows("role:button[Remove from favorites]")) await app.press("role:button[Remove from favorites]");
  await app.waitFor("role:button[Add to favorites]");
  await app.wait(1000);
  await app.press("role:button[Add to favorites]");
  await app.wait(1500);
  expect(app.shows("role:button[Remove from favorites]")).toBe(true);
  await app.press("role:button[Remove from favorites]");
  await app.waitFor("label:More Like This");
  await app.press("label:Cast and Crew >> role:button[/^Zendaya/]");
  await app.waitFor("id:person-grid");
});

test("favorites come from every library, and can be narrowed and sorted", async () => {
  const app = await signIn();
  await app.press("id:sidebar >> role:button[Favorites]");
  await app.waitFor("text:/^[0-9]+ items?$/");
  await app.press("label:Sort by");
  await app.press("text:Title");
  await app.press("role:tab[Watched]");
  await app.wait(500);
  expect(app.shows("text:/Something went wrong|Couldn't load/")).toBe(false);
});

test("Seerr connects, finds, requests and stays with its account", async () => {
  const app = await signIn();
  expect(app.shows("id:sidebar >> role:button[Discover]")).toBe(false);
  await app.press("id:sidebar >> role:button[Settings]");
  await app.press("role:button[Connect Seerr]");
  await app.type("id:seerr-url", "http://127.0.0.1:8096");
  await app.type("id:seerr-secret", "pw");
  await app.press("role:button[Connect]");
  await app.waitFor("role:button[Disconnect Seerr]");
  await app.press("id:sidebar >> role:button[Discover]");
  await app.waitFor("label:Trending");

  await app.type("id:discover-input", "neuro");
  await app.waitFor("id:seerr-results");
  expect(app.shows("id:seerr-results >> role:button[/Hail Mary/]")).toBe(false);
  await app.press("id:seerr-results >> role:button[/^Neuromancer.*Waiting for approval/]");
  expect(app.shows("role:button[/^Request/]")).toBe(false);

  await app.press("id:sidebar >> role:button[Discover]");
  await app.press("role:button[Clear search]");
  await app.waitFor("label:Popular Movies");
  await app.press("label:Popular Movies >> role:button[/^Project Hail Mary/]");
  await app.press("role:button[Request]");
  await app.waitFor("text:Requested");
  expect(app.shows("role:button[Request]")).toBe(false);

  // Another launch still has it. Another account doesn't.
  const again = await open("../App.tsx", { platform: "linux", width: 1280, height: 820 });
  try {
    await again.waitFor("id:sidebar >> role:button[Discover]");
  } finally {
    again.dispose();
  }
  await app.press("id:sidebar >> role:button[Switch Account]");
  await app.press("role:button[Add Account]");
  await app.waitFor("label:People on this server >> role:button[Kids]");
  await app.press("label:People on this server >> role:button[Kids]");
  await app.waitFor("label:My Media");
  await app.wait(500);
  expect(app.shows("id:sidebar >> role:button[Discover]")).toBe(false);
});
