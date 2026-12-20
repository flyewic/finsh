import type { Source } from "../data/source";
import type { MediaItem } from "../types";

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

/**
 * Loads the previous and next episodes for an episode playback session, crossing
 * season boundaries cleanly when at the first or last episode of a season.
 */
export async function loadAdjacentEpisodes(
  library: Source,
  itemId: string,
  seriesId?: string,
): Promise<AdjacentEpisodes> {
  let showId = seriesId;
  if (!showId) {
    const detail = await library.detail(itemId).catch(() => null);
    if (!detail || detail.kind !== "episode" || !detail.seriesId) return { prev: null, next: null };
    showId = detail.seriesId;
  }
  const seasons = await library.seasons(showId).catch(() => []);
  if (!seasons.length) return { prev: null, next: null };

  const orderedSeasons = [...seasons].sort((a, b) => (a.seasonNumber ?? 0) - (b.seasonNumber ?? 0));
  const episodeLists = await Promise.all(orderedSeasons.map((season) => library.episodes(showId!, season.id).catch(() => [])));
  const flat: MediaItem[] = [];
  for (const list of episodeLists) {
    const sorted = [...list].sort((a, b) => (a.episodeNumber ?? 0) - (b.episodeNumber ?? 0));
    flat.push(...sorted);
  }
  return findAdjacentEpisodes(flat, itemId);
}
