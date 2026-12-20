import { expect, open, type OpenOptions, test } from "nsh/test";

const desktop: OpenOptions = { platform: "linux", width: 1280, height: 820 };
const phone: OpenOptions = { platform: "ios", width: 390, height: 844, safeArea: { top: 47, bottom: 34 } };

/** Opens the app signed out. The native session can't be faked, so a saved one would be the developer's own. */
async function start(options: OpenOptions) {
  const app = await open("./App.tsx", options);
  if (!app.shows("id:server-url")) {
    throw new Error("Finsh is signed in on this machine. Run the tests with XDG_DATA_HOME=$(mktemp -d).");
  }
  return app;
}

async function openDemo(options: OpenOptions) {
  const app = await start(options);
  await app.press("role:button[Demo Preview]");
  return app;
}

test("starts on the connect screen", async () => {
  const app = await start(desktop);
  expect(app.texts()).toContain("Finsh");
  expect(app.texts()).toContain("Connect a Jellyfin server");
  expect(app.shows("id:sidebar")).toBe(false);
});

test("rejects a server address without a scheme", async () => {
  const app = await start(desktop);
  await app.type("id:server-url", "jellyfin.local:8096");
  await app.press("role:button[Sign In]");
  expect(app.texts()).toContain("Enter a full address, starting with http:// or https://");
  expect(app.texts()).toContain("Enter your username");
});

test("shows the normalized server address", async () => {
  const app = await start(desktop);
  await app.type("id:server-url", "https://media.example.com/");
  expect(app.texts()).toContain("Connects to https://media.example.com");
});

test("sign-in reports a server that isn't there", async () => {
  const app = await start(desktop);
  await app.type("id:server-url", "http://127.0.0.1:9");
  await app.type("id:username", "ada");
  await app.type("id:password", "secret");
  await app.press("role:button[Sign In]");
  await app.waitFor("text:/Couldn't reach the server/");
  expect(app.shows("id:sidebar")).toBe(false);
  await app.press("role:tab[Quick Connect]");
  await app.press("role:button[Get Code]");
  await app.waitFor("text:/Couldn't reach the server/");
  expect(app.shows("id:quick-connect-code")).toBe(false);
});

test("quick connect has its own tab and checks the address", async () => {
  const app = await start(desktop);
  await app.press("role:tab[Quick Connect]");
  expect(app.shows("id:username")).toBe(false);
  await app.press("role:button[Get Code]");
  expect(app.texts()).toContain("Enter a full address, starting with http:// or https://");
});

test("Home starts with the libraries and what to watch next", async () => {
  const app = await openDemo(desktop);
  for (const rail of ["My Media", "Continue Watching", "Next Up"]) {
    const { y, height } = app.layout(`label:${rail}`)!;
    expect(y + height).toBeLessThan(821);
  }
  for (const library of ["Movies", "Shows", "Music"]) {
    expect(app.texts()).toContain(`Recently Added in ${library}`);
  }
  await app.press("label:My Media >> role:button[Shows]");
  expect(app.shows("role:header[Shows]")).toBe(true);
  await app.press("role:button[Back]");
  await app.press("role:button[Resume Signal North]");
  expect(app.shows("id:player")).toBe(true);
  expect(app.texts()).toContain("S2 E2 · Noise Floor");
});

test("the sidebar reaches every section", async () => {
  const app = await openDemo(desktop);
  expect(app.shows("id:tab-bar")).toBe(false);
  for (const section of ["Movies", "Shows", "Music", "Settings"]) {
    await app.press(`id:sidebar >> role:button[${section}]`);
    expect(app.shows(`role:header[${section}]`)).toBe(true);
  }
});

test("a phone gets a tab bar above the home indicator", async () => {
  const app = await openDemo(phone);
  expect(app.shows("id:sidebar")).toBe(false);
  const bar = app.layout("id:tab-bar >> role:tab[Home]")!;
  expect(bar.height).toBeGreaterThan(43);
  expect(bar.y + bar.height).toBe(844 - 34);
  await app.press("id:tab-bar >> role:tab[Libraries]");
  await app.press("role:button[Shows]");
  expect(app.shows("role:header[Shows]")).toBe(true);
  await app.press("id:tab-bar >> role:tab[Settings]");
  expect(app.shows("role:header[Settings]")).toBe(true);
});

test("the layout follows the window", async () => {
  const app = await openDemo(desktop);
  await app.setViewport(900, 820);
  expect(app.shows("id:sidebar")).toBe(false);
  expect(app.shows("id:nav-rail")).toBe(true);
  await app.press("id:nav-rail >> role:button[Movies]");
  expect(app.shows("role:header[Movies]")).toBe(true);
  await app.setViewport(600, 820);
  expect(app.shows("id:nav-rail")).toBe(false);
  expect(app.shows("id:tab-bar")).toBe(true);
});

test("Settings switches the layout and remembers it", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Settings]");
  await app.press("role:tab[Tablet]");
  expect(app.shows("id:nav-rail")).toBe(true);
  await app.press("role:tab[Automatic]");
  expect(app.shows("id:sidebar")).toBe(true);
  // A saved layout that can't fit gives way to the phone's.
  const saved = await openDemo({ ...desktop, storage: { layout: "tv" } });
  await saved.waitFor("id:top-nav");
  await saved.setViewport(500, 820);
  expect(saved.shows("id:tab-bar")).toBe(true);
});

test("a remote's arrows reach the rows, the details and the player", async () => {
  const app = await openDemo({ ...desktop, storage: { layout: "tv" } });
  await app.waitFor("id:top-nav");
  const arrow = async (key: string) => {
    await app.keyboard.press(key);
    await app.wait(60);
  };
  await arrow("down"); // The first library
  await arrow("down"); // Continue Watching
  await app.keyboard.press("enter");
  await app.waitFor("id:play");
  await arrow("down"); // The page's main button
  await app.keyboard.press("enter");
  expect(app.shows("id:player")).toBe(true);
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  expect(app.shows("label:My Media")).toBe(true);
  await arrow("up");
  await arrow("up");
  await arrow("up");
  await arrow("right");
  await app.keyboard.press("enter");
  expect(app.shows("role:header[Movies]")).toBe(true);
  await arrow("down"); // The watched filter
  await arrow("right");
  await arrow("right");
  await arrow("right"); // The sort menu, which mustn't keep Down
  await arrow("down");
  await app.keyboard.press("enter");
  await app.waitFor("id:detail");
});

test("a library counts and sorts its items", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Movies]");
  expect(app.texts()).toContain("12 movies");
  await app.press("label:Sort by");
  await app.press("text:Title");
  const first = app.layout("role:button[/^A Trip to the Moon/]")!;
  const second = app.layout("role:button[/^Big Buck Bunny/]")!;
  expect(first.y).toBe(second.y);
  expect(first.x).toBeLessThan(second.x);
  await app.press("role:tab[Watched]");
  expect(app.texts()).toContain("2 movies");
  expect(app.shows("role:button[/^Sintel/]")).toBe(true);
});

test("a genre opens everything in it, across libraries", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Movies]");
  await app.press("role:button[/^Metropolis/]");
  await app.press("role:button[Science Fiction]");
  expect(app.shows("role:header[Science Fiction]")).toBe(true);
  expect(app.texts()).toContain("4 items");
  expect(app.shows("role:button[/^Signal North/]")).toBe(true);
  await app.press("role:button[Back]");
  expect(app.shows("role:header[Metropolis]")).toBe(true);
});

test("an episode links to its show", async () => {
  const app = await openDemo(desktop);
  await app.press("label:Continue Watching >> role:button[/^Signal North/]");
  expect(app.shows("role:header[Noise Floor]")).toBe(true);
  await app.press("label:Go to Signal North");
  expect(app.shows("role:header[Signal North]")).toBe(true);
});

test("a show lists its seasons and goes back", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Shows]");
  await app.press("role:button[/^Signal North/]");
  expect(app.texts()).toContain("Resume S2 E2");
  expect(app.texts()).toContain("2. Noise Floor");
  expect(app.texts()).toContain("Dr. Maren Holt");
  await app.press("role:tab[Season 1]");
  expect(app.texts()).toContain("1. Carrier Wave");
  expect(app.texts()).toContain("Resume S2 E2");
  await app.press("role:button[Back]");
  expect(app.shows("role:header[Shows]")).toBe(true);
});

test("resume opens the player where the item was left", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Movies]");
  await app.press("role:button[/^Metropolis/]");
  await app.press("id:play");
  expect(app.shows("id:player")).toBe(true);
  expect(app.shows("id:player >> role:header[Metropolis]")).toBe(true);
  expect(app.texts()).toContain("1:04:00");
  expect(app.texts()).toContain("2:33:00");
  expect(app.texts()).toContain("End");
  await app.press("label:Chapters");
  await app.press("text:/Middle/");
  expect(app.texts()).toContain("0:12");
  await app.press("label:Subtitles");
  expect(app.texts()).toContain("Off");
  await app.press("text:English");
  await app.press("role:button[Close player]");
  expect(app.shows("id:player")).toBe(false);
  expect(app.shows("role:header[Metropolis]")).toBe(true);
});

test("a dropdown works from the keyboard, and escape leaves it as it was", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Movies]");
  await app.press("label:Sort by");
  await app.keyboard.press("down");
  await app.keyboard.press("escape");
  expect(app.shows("text:Newest first")).toBe(false);
  expect(app.shows("text:Recently added")).toBe(true);
  await app.press("label:Sort by");
  await app.keyboard.press("down");
  await app.keyboard.press("enter");
  expect(app.shows("text:Recently added")).toBe(false);
  expect(app.shows("text:Title")).toBe(true);
});

test("i shows and hides how the video is streamed", async () => {
  const app = await openDemo(desktop);
  await app.press("label:Continue Watching >> role:button[/^Metropolis/]");
  await app.press("id:play");
  expect(app.shows("id:player-info")).toBe(false);
  await app.keyboard.press("i");
  expect(app.shows("id:player-info >> text:/Direct play/")).toBe(true);
  await app.keyboard.press("i");
  expect(app.shows("id:player-info")).toBe(false);
});

test("a favorite shows on the Favorites page until its heart is pressed again", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Favorites]");
  expect(app.texts()).toContain("No favorites yet");
  await app.press("id:sidebar >> role:button[Movies]");
  await app.press("id:library-grid >> role:button[/^Charade/]");
  await app.press("role:button[Add to favorites]");
  await app.press("id:sidebar >> role:button[Favorites]");
  expect(app.texts()).toContain("1 item");
  await app.press("id:library-grid >> role:button[/^Charade/]");
  await app.press("role:button[Remove from favorites]");
  await app.press("id:sidebar >> role:button[Favorites]");
  expect(app.texts()).toContain("No favorites yet");
});

test("escape closes the player, not the page under it", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Shows]");
  await app.press("role:button[/^Signal North/]");
  await app.press("role:button[Play episode 2, Noise Floor]");
  expect(app.texts()).toContain("S2 E2 · Noise Floor");
  await app.keyboard.press("escape");
  expect(app.shows("id:player")).toBe(false);
  expect(app.shows("role:header[Signal North]")).toBe(true);
});

test("search waits for a pause in the typing", async () => {
  const app = await openDemo(desktop);
  await app.keyboard.press("mod+f");
  await app.type("id:search-input", "cary grant");
  await app.waitFor("text:2 results");
  expect(app.shows("role:button[/^Charade/]")).toBe(true);
  await app.press("role:button[Clear search]");
  expect(app.texts()).toContain("Browse a library");
  await app.type("id:search-input", "zzz");
  await app.waitFor("text:No results");
});

test("the palette runs actions and finds items", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Search]");
  expect(app.shows("id:palette")).toBe(true);
  expect(app.texts()).toContain("Resume Signal North");
  await app.keyboard.press("escape");
  expect(app.shows("id:palette")).toBe(false);

  await app.keyboard.press("mod+p");
  await app.type("label:Search commands and your library", "music");
  await app.keyboard.press("enter");
  expect(app.shows("id:palette")).toBe(false);
  expect(app.shows("role:header[Music]")).toBe(true);

  await app.keyboard.press("mod+p");
  await app.type("label:Search commands and your library", "metrop");
  await app.waitFor("text:Movie · 1927");
  await app.keyboard.press("mod+o");
  expect(app.shows("id:player >> role:header[Metropolis]")).toBe(true);
  // The player has the keyboard to itself.
  await app.keyboard.press("mod+p");
  expect(app.shows("id:palette")).toBe(false);
});

test("leaving the demo returns to connect", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Settings]");
  await app.press("role:button[Leave Demo]");
  expect(app.texts()).toContain("Connect a Jellyfin server");
});

test("adding an account opens over the app and goes back", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Switch Account]");
  expect(app.shows("role:header[Who's watching?]")).toBe(true);
  await app.press("role:button[Add Account]");
  expect(app.shows("id:server-url")).toBe(true);
  expect(app.shows("role:button[Demo Preview]")).toBe(false);
  await app.press("role:button[Back]");
  await app.press("role:button[Close]");
  expect(app.shows("label:My Media")).toBe(true);
});

test("watched and favorite marks show right away and stay", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Movies]");
  await app.press("id:library-grid >> role:button[/^Charade/]");
  const watched = app.shows("role:button[Mark as watched]");
  await app.press(`role:button[Mark as ${watched ? "watched" : "unwatched"}]`);
  await app.press("role:button[Add to favorites]");
  await app.waitFor(`role:button[Mark as ${watched ? "unwatched" : "watched"}]`);
  expect(app.shows("role:button[Remove from favorites]")).toBe(true);
  await app.wait(1200);
  expect(app.shows("role:button[Remove from favorites]")).toBe(true);
  expect(app.shows("label:More Like This")).toBe(true);
});

test("a person opens what else they made", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Movies]");
  await app.press("id:library-grid >> role:button[/^Charade/]");
  await app.press("label:Cast and Crew >> role:button[/Cary Grant/]");
  await app.waitFor("id:person-grid");
  expect(app.shows("role:button[/^His Girl Friday/]")).toBe(true);
});
