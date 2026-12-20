import type { Art, Episode, MediaItem, Season, Track, WatchEntry } from "./types";

const MIN = 60_000;

const art = (base: string, glow: string, x: number, y: number): Art => ({ base, glow, x, y });

type MovieSeed = Pick<
  MediaItem,
  "id" | "title" | "subtitle" | "year" | "genres" | "overview" | "people" | "addedAt" | "art"
> & { minutes: number; resume?: number; played?: boolean; rating: string; score: number };

const movie = ({ minutes, resume = 0, played = false, rating, score, ...rest }: MovieSeed): MediaItem => ({
  ...rest,
  kind: "movie",
  runtimeMs: minutes * MIN,
  resumeMs: resume * MIN,
  played,
  officialRating: rating,
  communityRating: score,
});

type EpisodeSeed = [title: string, minutes: number, overview: string];

/** Builds a season with the first `watched` episodes played and the next one at `resume` minutes. */
const season = (series: string, number: number, seeds: EpisodeSeed[], watched = 0, resume = 0): Season => ({
  number,
  episodes: seeds.map(
    ([title, minutes, overview], i): Episode => ({
      id: `${series}-s${number}e${i + 1}`,
      number: i + 1,
      title,
      overview,
      runtimeMs: minutes * MIN,
      resumeMs: i === watched ? resume * MIN : 0,
      played: i < watched,
    }),
  ),
});

type SeriesSeed = Omit<MediaItem, "kind" | "runtimeMs" | "resumeMs" | "played" | "seasons"> & { seasons: Season[] };

const series = (seed: SeriesSeed): MediaItem => ({
  ...seed,
  kind: "series",
  runtimeMs: seed.seasons[0]?.episodes[0]?.runtimeMs ?? 0,
  resumeMs: 0,
  played: seed.seasons.every((s) => s.episodes.every((e) => e.played)),
});

type AlbumSeed = Pick<MediaItem, "id" | "title" | "subtitle" | "year" | "genres" | "overview" | "addedAt" | "art"> & {
  tracks: [title: string, seconds: number][];
};

const album = ({ tracks, ...rest }: AlbumSeed): MediaItem => {
  const list = tracks.map(([title, seconds], i): Track => ({ number: i + 1, title, runtimeMs: seconds * 1000 }));
  return {
    ...rest,
    kind: "album",
    runtimeMs: list.reduce((sum, t) => sum + t.runtimeMs, 0),
    resumeMs: 0,
    played: false,
    people: [],
    tracks: list,
  };
};

// Movies are openly licensed or public domain. Shows are invented.
export const movies: MediaItem[] = [
  movie({
    id: "tears-of-steel", title: "Tears of Steel", subtitle: "Ian Hubert", year: 2012, minutes: 12, resume: 5,
    rating: "PG-13", score: 6.4, genres: ["Science Fiction", "Action"], addedAt: "2026-12-18",
    overview: "Warriors and scientists gather at the Oude Kerk in Amsterdam to stage a moment from the past, in a desperate attempt to save the world from destructive robots.",
    people: [{ name: "Derek de Lint", role: "Old Thom" }, { name: "Sergio Hasselbaink", role: "Barley" }, { name: "Vanja Rukavina", role: "Young Thom" }, { name: "Denise Rebergen", role: "Celia" }],
    art: art("#13343d", "#5eaab5", 72, 30),
  }),
  movie({
    id: "metropolis", title: "Metropolis", subtitle: "Fritz Lang", year: 1927, minutes: 153, resume: 64,
    rating: "NR", score: 8.3, genres: ["Science Fiction", "Drama"], addedAt: "2026-12-15",
    overview: "In a city split between planners above and workers below, the son of its master falls for a prophet of the underground and learns what keeps the towers lit.",
    people: [{ name: "Brigitte Helm", role: "Maria" }, { name: "Gustav Fröhlich", role: "Freder" }, { name: "Alfred Abel", role: "Joh Fredersen" }, { name: "Rudolf Klein-Rogge", role: "Rotwang" }],
    art: art("#3a2a12", "#e6b04f", 50, 22),
  }),
  movie({
    id: "sintel", title: "Sintel", subtitle: "Colin Levy", year: 2010, minutes: 15, played: true,
    rating: "PG", score: 7.4, genres: ["Fantasy", "Animation"], addedAt: "2026-12-12",
    overview: "A lone young woman crosses mountains and deserts searching for the small dragon she once nursed back to health.",
    people: [{ name: "Halina Reijn", role: "Sintel" }, { name: "Thom Hoffman", role: "Shaman" }],
    art: art("#3d1c18", "#d9774f", 28, 34),
  }),
  movie({
    id: "nosferatu", title: "Nosferatu", subtitle: "F. W. Murnau", year: 1922, minutes: 94,
    rating: "NR", score: 7.8, genres: ["Horror", "Fantasy"], addedAt: "2026-12-10",
    overview: "An estate agent travels to the Carpathians to close a sale with Count Orlok, who takes an interest in the house, the town and the agent's wife.",
    people: [{ name: "Max Schreck", role: "Count Orlok" }, { name: "Greta Schröder", role: "Ellen" }, { name: "Gustav von Wangenheim", role: "Hutter" }],
    art: art("#1c2430", "#8fa3bd", 66, 24),
  }),
  movie({
    id: "cosmos-laundromat", title: "Cosmos Laundromat", subtitle: "Mathieu Auvray", year: 2015, minutes: 12,
    rating: "PG", score: 7.1, genres: ["Animation", "Fantasy"], addedAt: "2026-12-06",
    overview: "On a desolate island, a suicidal sheep named Franck meets a quirky salesman who offers him the gift of a lifetime.",
    people: [{ name: "Pierre Bokma", role: "Franck" }, { name: "Reinout Scholten van Aschat", role: "Victor" }],
    art: art("#2e2148", "#b08ed8", 40, 28),
  }),
  movie({
    id: "the-general", title: "The General", subtitle: "Buster Keaton", year: 1926, minutes: 78,
    rating: "NR", score: 8.1, genres: ["Comedy", "Action"], addedAt: "2026-11-29",
    overview: "When spies steal his locomotive with his sweetheart aboard, an engineer chases them across enemy lines on his own.",
    people: [{ name: "Buster Keaton", role: "Johnnie Gray" }, { name: "Marion Mack", role: "Annabelle Lee" }],
    art: art("#33291c", "#c79a62", 30, 60),
  }),
  movie({
    id: "charade", title: "Charade", subtitle: "Stanley Donen", year: 1963, minutes: 113, played: true,
    rating: "NR", score: 7.9, genres: ["Mystery", "Comedy"], addedAt: "2026-11-21",
    overview: "Pursued through Paris by men who want her late husband's fortune, Regina trusts a charming stranger whose name keeps changing.",
    people: [{ name: "Audrey Hepburn", role: "Regina Lampert" }, { name: "Cary Grant", role: "Peter Joshua" }, { name: "Walter Matthau", role: "Bartholomew" }],
    art: art("#42182a", "#d9739f", 70, 36),
  }),
  movie({
    id: "night-of-the-living-dead", title: "Night of the Living Dead", subtitle: "George A. Romero", year: 1968, minutes: 96,
    rating: "NR", score: 7.8, genres: ["Horror"], addedAt: "2026-11-14",
    overview: "Seven strangers barricade themselves in a Pennsylvania farmhouse while the recently dead gather outside.",
    people: [{ name: "Duane Jones", role: "Ben" }, { name: "Judith O'Dea", role: "Barbra" }],
    art: art("#1b2a20", "#7fae86", 48, 70),
  }),
  movie({
    id: "big-buck-bunny", title: "Big Buck Bunny", subtitle: "Sacha Goedegebure", year: 2008, minutes: 10,
    rating: "G", score: 6.5, genres: ["Animation", "Comedy"], addedAt: "2026-11-02",
    overview: "A gentle giant rabbit has had enough of three bullying rodents and plans an elaborate revenge.",
    people: [],
    art: art("#24401c", "#a3c95c", 62, 26),
  }),
  movie({
    id: "his-girl-friday", title: "His Girl Friday", subtitle: "Howard Hawks", year: 1940, minutes: 92,
    rating: "NR", score: 7.8, genres: ["Comedy", "Romance"], addedAt: "2026-10-25",
    overview: "A newspaper editor has one day to stop his ace reporter, and ex-wife, from leaving the business and marrying someone else.",
    people: [{ name: "Cary Grant", role: "Walter Burns" }, { name: "Rosalind Russell", role: "Hildy Johnson" }],
    art: art("#2c2c34", "#b9b4a6", 34, 24),
  }),
  movie({
    id: "spring", title: "Spring", subtitle: "Andy Goralczyk", year: 2019, minutes: 8,
    rating: "PG", score: 7.0, genres: ["Animation", "Fantasy"], addedAt: "2026-10-11",
    overview: "A shepherd girl and her dog face ancient spirits to continue the cycle of life.",
    people: [],
    art: art("#17383a", "#8fd0b0", 46, 20),
  }),
  movie({
    id: "a-trip-to-the-moon", title: "A Trip to the Moon", subtitle: "Georges Méliès", year: 1902, minutes: 13,
    rating: "NR", score: 8.1, genres: ["Science Fiction", "Fantasy"], addedAt: "2026-09-30",
    overview: "Six astronomers are fired from a cannon to the Moon, where the locals are not pleased to see them.",
    people: [{ name: "Georges Méliès", role: "Professor Barbenfouillis" }],
    art: art("#20244a", "#e6cc77", 64, 32),
  }),
];

export const shows: MediaItem[] = [
  series({
    id: "signal-north", title: "Signal North", subtitle: "Polar One", year: 2024,
    officialRating: "TV-14", communityRating: 8.4, genres: ["Science Fiction", "Mystery"], addedAt: "2026-12-19",
    overview: "The night crew of an Arctic listening station picks up a broadcast of their own voices, dated eleven days from now.",
    people: [{ name: "Ines Varga", role: "Dr. Maren Holt" }, { name: "Tobias Lund", role: "Elias" }, { name: "Amara Osei", role: "Commander Reyes" }],
    art: art("#10233f", "#5197ed", 68, 24),
    seasons: [
      season("signal-north", 1, [
        ["Carrier Wave", 52, "A routine calibration picks up a transmission nobody sent."],
        ["Dead Air", 48, "The station loses contact with the mainland, and gains it with something closer."],
        ["Eleven Days", 50, "Maren plays the recording to the end."],
      ], 3),
      season("signal-north", 2, [
        ["Thaw", 54, "The supply ship arrives early, with a passenger who is not on the manifest."],
        ["Noise Floor", 49, "Elias finds a second signal buried under the first."],
        ["Line of Sight", 51, "Two teams cross the ice toward the same light."],
        ["Handshake", 56, "The station answers."],
      ], 1, 31),
    ],
  }),
  series({
    id: "harbor-lights", title: "Harbor Lights", subtitle: "Channel 6", year: 2021,
    officialRating: "TV-PG", communityRating: 7.7, genres: ["Drama"], addedAt: "2026-12-14",
    overview: "Three siblings inherit a failing ferry company and the debts, rivalries and passengers that come with it.",
    people: [{ name: "Noor Haddad", role: "Samira" }, { name: "Callum Reid", role: "Jude" }],
    art: art("#1c3040", "#e0975a", 30, 58),
    seasons: [
      season("harbor-lights", 1, [
        ["Slack Water", 44, "The will is read on the car deck."],
        ["Crossing", 43, "A storm, a full boat and no captain."],
        ["The Other Company", 45, "Jude takes a meeting he shouldn't."],
        ["Last Boat", 47, "Samira decides who stays ashore."],
      ], 2),
    ],
  }),
  series({
    id: "paper-planets", title: "Paper Planets", subtitle: "Studio Kite", year: 2023,
    officialRating: "TV-Y7", communityRating: 8.1, genres: ["Animation", "Comedy"], addedAt: "2026-12-08",
    overview: "Two cousins fold a spaceship out of homework and discover that everywhere they draw exists.",
    people: [{ name: "Mika Arai", role: "Juno" }],
    art: art("#3a1f4d", "#ea9a6c", 56, 30),
    seasons: [
      season("paper-planets", 1, [
        ["First Fold", 23, "Juno fails maths and reaches orbit."],
        ["The Eraser", 22, "Something is tidying up the galaxy."],
        ["Margins", 24, "The cousins get lost at the edge of the page."],
      ], 0, 9),
    ],
  }),
  series({
    id: "cold-kitchen", title: "Cold Kitchen", subtitle: "Larder", year: 2022,
    officialRating: "TV-MA", communityRating: 7.9, genres: ["Crime", "Drama"], addedAt: "2026-11-27",
    overview: "A disgraced inspector takes a job washing dishes in the restaurant at the centre of her last case.",
    people: [{ name: "Petra Nowak", role: "Inspector Vale" }],
    art: art("#1f2b29", "#cb7676", 44, 66),
    seasons: [
      season("cold-kitchen", 1, [
        ["Prep", 58, "Vale starts at the bottom of the kitchen."],
        ["Service", 55, "A regular doesn't make it to dessert."],
      ]),
    ],
  }),
  series({
    id: "field-notes", title: "Field Notes", subtitle: "Open Wild", year: 2020,
    officialRating: "TV-G", communityRating: 8.8, genres: ["Documentary"], addedAt: "2026-11-09",
    overview: "One valley, one year, and the small animals most documentaries cut away from.",
    people: [],
    art: art("#25351c", "#d3c36b", 72, 22),
    seasons: [
      season("field-notes", 1, [
        ["Frost", 50, "The voles have a plan for winter."],
        ["Flood", 49, "The river moves and everyone moves with it."],
      ], 2),
    ],
  }),
];

export const albums: MediaItem[] = [
  album({
    id: "goldberg", title: "The Open Goldberg Variations", subtitle: "Kimiko Ishizaka", year: 2012,
    genres: ["Classical"], addedAt: "2026-12-17", overview: "Bach's BWV 988, recorded and released into the public domain.",
    art: art("#2b2233", "#c9a8e0", 50, 40),
    tracks: [["Aria", 301], ["Variatio 1 a 1 Clav.", 113], ["Variatio 2 a 1 Clav.", 97], ["Variatio 3 a 1 Clav. Canone all'Unisuono", 128], ["Variatio 4 a 1 Clav.", 67]],
  }),
  album({
    id: "well-tempered", title: "The Well-Tempered Clavier, Book 1", subtitle: "Kimiko Ishizaka", year: 2015,
    genres: ["Classical"], addedAt: "2026-12-03", overview: "Twenty-four preludes and fugues, one for every key.",
    art: art("#16302b", "#6dbb9a", 34, 30),
    tracks: [["Prelude No. 1 in C major", 134], ["Fugue No. 1 in C major", 118], ["Prelude No. 2 in C minor", 97], ["Fugue No. 2 in C minor", 94]],
  }),
  album({
    id: "night-ferry", title: "Night Ferry", subtitle: "Low Tide Assembly", year: 2025,
    genres: ["Ambient", "Electronic"], addedAt: "2026-11-30", overview: "Slow synths and engine hum, recorded between two ports.",
    art: art("#11283c", "#5eaab5", 60, 62),
    tracks: [["Cast Off", 342], ["Breakwater", 417], ["Deck Lights", 288], ["Arrivals", 503]],
  }),
  album({
    id: "copper-wire", title: "Copper Wire", subtitle: "The Switchboard", year: 2019,
    genres: ["Jazz"], addedAt: "2026-10-18", overview: "A quartet session cut live in a disused telephone exchange.",
    art: art("#40240f", "#e08a4a", 28, 36),
    tracks: [["Operator", 263], ["Party Line", 318], ["Long Distance", 441]],
  }),
];

export const allItems: MediaItem[] = [...movies, ...shows, ...albums];

const byId = new Map(allItems.map((item) => [item.id, item]));
export const findItem = (id: string): MediaItem | undefined => byId.get(id);

/** The episode to play next: the one in progress, else the first unplayed. */
export function nextEpisode(item: MediaItem): { season: number; episode: Episode } | undefined {
  for (const s of item.seasons ?? []) {
    const episode = s.episodes.find((e) => !e.played);
    if (episode) return { season: s.number, episode };
  }
  return undefined;
}

const watching = shows.flatMap((item): WatchEntry[] => {
  const next = nextEpisode(item);
  return next ? [{ id: next.episode.id, item, ...next }] : [];
});

export const continueWatching: WatchEntry[] = [
  ...watching.filter((entry) => entry.episode!.resumeMs > 0),
  ...movies.filter((item) => item.resumeMs > 0).map((item) => ({ id: item.id, item })),
];

export const nextUp: WatchEntry[] = watching.filter((entry) => entry.episode!.resumeMs === 0);

export const recentlyAdded = (items: MediaItem[], count = 10): MediaItem[] =>
  [...items].sort((a, b) => b.addedAt.localeCompare(a.addedAt)).slice(0, count);

export const featured = shows[0];
