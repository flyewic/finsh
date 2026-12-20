import { expect, open, test } from "nsh/test";

test("renders initial finsh shell", async () => {
  const app = await open("./App.tsx");
  expect(app.texts()).toContain("Finsh");
  expect(app.texts()).toContain("Connect a Jellyfin server");
});
