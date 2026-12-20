import { platform, signal, Storage } from "nsh";
import { FinshMeta } from "finsh-native";

export type PlayerBackendChoice = "auto" | "mpv" | "system";

const BACKEND_KEY = "finsh.playerBackend";

const choice = signal<PlayerBackendChoice>("auto");

void Storage.getItem(BACKEND_KEY)
  .then((saved) => {
    if (saved === "auto" || saved === "mpv" || saved === "system") {
      choice.set(saved);
    }
  })
  .catch(() => {});

/** Whether the host machine has `libmpv` available at runtime. */
export const mpvAvailable = (): boolean => platform.desktop && FinshMeta.mpvAvailable();

export const playerBackendChoice = (): PlayerBackendChoice => choice();

export function setPlayerBackendChoice(next: PlayerBackendChoice) {
  choice.set(next);
  Storage.setItem(BACKEND_KEY, next).catch(() => {});
}

/** Whether playback should use the embedded `libmpv` GPU surface. */
export const useMpv = (): boolean => {
  if (!mpvAvailable()) return false;
  return choice() !== "system";
};
