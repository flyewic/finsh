import type { Source } from "../data/source";
import type { ItemDetail, MediaItem } from "../types";

export interface AdjacentEpisodes {
  prev: MediaItem | null;
  next: MediaItem | null;
}

/** Finds the previous and next episodes around `currentId` in an ordered list. */
export function findAdjacentEpisodes(episodes: MediaItem[], currentId: string): AdjacentEpisodes {
  const index = episodes.findIndex((ep) => ep.id === currentId);
  if (index < 0) return { prev: null, next: null };
  return {
    prev: index > 0 ? episodes[index - 1]! : null,
    next: index + 1 < episodes.length ? episodes[index + 1]! : null,
  };
}

const byEpisodeNumber = (list: MediaItem[]) =>
  [...list].sort((a, b) => (a.episodeNumber ?? 0) - (b.episodeNumber ?? 0));

/**
 * Loads the previous and next episodes for an episode playback session, crossing
 * season boundaries cleanly when at the first or last episode of a season.
 * Fetches only the current season, plus an adjacent season when at a boundary.
 */
export async function loadAdjacentEpisodes(
  library: Source,
  itemId: string,
  seriesId?: string,
  detail?: ItemDetail,
): Promise<AdjacentEpisodes> {
  if (detail && detail.kind !== "episode") return { prev: null, next: null };

  let resolvedDetail: ItemDetail | null | undefined = detail;
  let showId = seriesId ?? detail?.seriesId;
  if (!showId || resolvedDetail?.seasonNumber === undefined) {
    if (!resolvedDetail) {
      resolvedDetail = await library.detail(itemId).catch(() => null);
      if (resolvedDetail && resolvedDetail.kind !== "episode") return { prev: null, next: null };
    }
    showId ??= resolvedDetail?.seriesId;
  }
  if (!showId) return { prev: null, next: null };

  const seasons = await library.seasons(showId).catch(() => []);
  if (!seasons.length) return { prev: null, next: null };

  const orderedSeasons = [...seasons].sort((a, b) => (a.seasonNumber ?? 0) - (b.seasonNumber ?? 0));
  const fetched = new Map<number, MediaItem[]>();
  const loadSeason = async (seasonIndex: number): Promise<MediaItem[]> => {
    const cached = fetched.get(seasonIndex);
    if (cached) return cached;
    const season = orderedSeasons[seasonIndex];
    if (!season) return [];
    const sorted = byEpisodeNumber(await library.episodes(showId, season.id).catch(() => []));
    fetched.set(seasonIndex, sorted);
    return sorted;
  };

  let seasonIdx =
    resolvedDetail?.seasonNumber !== undefined
      ? orderedSeasons.findIndex((s) => s.seasonNumber === resolvedDetail!.seasonNumber)
      : -1;
  let currentEpisodes: MediaItem[] = [];
  let currentIdx = -1;

  if (seasonIdx >= 0) {
    currentEpisodes = await loadSeason(seasonIdx);
    currentIdx = currentEpisodes.findIndex((ep) => ep.id === itemId);
  }
  if (currentIdx < 0) {
    for (let i = 0; i < orderedSeasons.length; i++) {
      if (fetched.has(i)) continue;
      const list = await loadSeason(i);
      const found = list.findIndex((ep) => ep.id === itemId);
      if (found >= 0) {
        seasonIdx = i;
        currentEpisodes = list;
        currentIdx = found;
        break;
      }
    }
  }
  if (currentIdx < 0) return { prev: null, next: null };

  let prev: MediaItem | null = currentIdx > 0 ? currentEpisodes[currentIdx - 1]! : null;
  if (!prev) {
    for (let i = seasonIdx - 1; i >= 0; i--) {
      const list = await loadSeason(i);
      if (list.length) {
        prev = list[list.length - 1]!;
        break;
      }
    }
  }

  let next: MediaItem | null = currentIdx + 1 < currentEpisodes.length ? currentEpisodes[currentIdx + 1]! : null;
  if (!next) {
    for (let i = seasonIdx + 1; i < orderedSeasons.length; i++) {
      const list = await loadSeason(i);
      if (list.length) {
        next = list[0]!;
        break;
      }
    }
  }

  return { prev, next };
}
