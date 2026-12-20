import { expect, open, type OpenOptions, test } from "nsh/test";

const desktop: OpenOptions = { platform: "linux", width: 1280, height: 820 };
const phone: OpenOptions = { platform: "ios", width: 390, height: 844, safeArea: { top: 47, bottom: 34 } };

async function openDemo(options: OpenOptions) {
  const app = await open("./App.tsx", options);
  await app.press("role:button[Demo Preview]");
  return app;
}

test("starts on the connect screen", async () => {
  const app = await open("./App.tsx", desktop);
  expect(app.texts()).toContain("Finsh");
  expect(app.texts()).toContain("Connect a Jellyfin server");
  expect(app.shows("id:sidebar")).toBe(false);
});

test("rejects a server address without a scheme", async () => {
  const app = await open("./App.tsx", desktop);
  await app.type("id:server-url", "jellyfin.local:8096");
  await app.press("role:button[Sign In]");
  expect(app.texts()).toContain("Enter a full address, starting with http:// or https://");
  expect(app.texts()).toContain("Enter your username");
});

test("shows the normalized server address", async () => {
  const app = await open("./App.tsx", desktop);
  await app.type("id:server-url", "https://media.example.com/");
  expect(app.texts()).toContain("Connects to https://media.example.com");
});

test("password sign-in says it isn't available yet", async () => {
  const app = await open("./App.tsx", desktop);
  await app.type("id:server-url", "https://media.example.com");
  await app.type("id:username", "ada");
  await app.type("id:password", "secret");
  await app.press("role:button[Sign In]");
  await app.waitFor("text:/isn't available in this build/");
  expect(app.shows("id:sidebar")).toBe(false);
});

test("quick connect has its own tab and checks the address", async () => {
  const app = await open("./App.tsx", desktop);
  await app.press("role:tab[Quick Connect]");
  expect(app.shows("id:username")).toBe(false);
  await app.press("role:button[Get Code]");
  expect(app.texts()).toContain("Enter a full address, starting with http:// or https://");
});

test("the sidebar reaches every section", async () => {
  const app = await openDemo(desktop);
  expect(app.shows("id:tab-bar")).toBe(false);
  for (const rail of ["Continue Watching", "Next Up", "Recently Added Movies"]) {
    expect(app.texts()).toContain(rail);
  }
  for (const section of ["Movies", "Shows", "Music", "Search", "Settings"]) {
    await app.press(`id:sidebar >> role:button[${section}]`);
    expect(app.shows(`role:header[${section}]`)).toBe(true);
  }
});

test("a phone gets a tab bar above the home indicator", async () => {
  const app = await openDemo(phone);
  expect(app.shows("id:sidebar")).toBe(false);
  expect(app.layout("id:tab-bar >> role:tab[Home]")!.height).toBeGreaterThan(43);
  const bar = app.layout("id:tab-bar >> role:tab[Home]")!;
  expect(bar.y + bar.height).toBe(844 - 34);
  await app.press("id:tab-bar >> role:tab[Shows]");
  expect(app.shows("role:header[Shows]")).toBe(true);
  await app.press("id:tab-bar >> role:tab[Home]");
  await app.press("role:button[Settings]");
  expect(app.shows("role:header[Settings]")).toBe(true);
});

test("resizing swaps the sidebar for the tab bar", async () => {
  const app = await openDemo(desktop);
  await app.setViewport(600, 820);
  expect(app.shows("id:sidebar")).toBe(false);
  expect(app.shows("id:tab-bar")).toBe(true);
});

test("library filters and sorts", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Movies]");
  expect(app.texts()).toContain("12 movies");
  await app.press("role:tab[Watched]");
  expect(app.texts()).toContain("2 movies");
  await app.press("role:tab[All]");
  await app.press("label:Sort by");
  await app.press("text:Title");
  expect(app.layout("role:button[/^A Trip to the Moon/]")!.y).toBe(app.layout("role:button[/^Big Buck Bunny/]")!.y);
  expect(app.layout("role:button[/^A Trip to the Moon/]")!.x).toBeLessThan(app.layout("role:button[/^Big Buck Bunny/]")!.x);
});

test("a show lists its seasons and goes back", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Shows]");
  await app.press("role:button[/^Signal North/]");
  expect(app.texts()).toContain("Resume S2 E2");
  expect(app.texts()).toContain("2. Noise Floor");
  await app.press("role:tab[Season 1]");
  expect(app.texts()).toContain("1. Carrier Wave");
  await app.press("id:play");
  expect(app.texts()).toContain("Playback isn't available in this build yet.");
  await app.press("role:button[Back]");
  expect(app.shows("role:header[Shows]")).toBe(true);
});

test("search filters as you type", async () => {
  const app = await openDemo(desktop);
  await app.keyboard.press("mod+k");
  await app.type("id:search-input", "cary grant");
  expect(app.texts()).toContain("2 results");
  expect(app.shows("role:button[/^Charade/]")).toBe(true);
  await app.press("role:button[Clear search]");
  expect(app.texts()).toContain("Browse by genre");
  await app.type("id:search-input", "zzz");
  expect(app.texts()).toContain("No results");
});

test("leaving the demo returns to connect", async () => {
  const app = await openDemo(desktop);
  await app.press("id:sidebar >> role:button[Settings]");
  await app.press("role:button[Leave Demo]");
  expect(app.texts()).toContain("Connect a Jellyfin server");
});
