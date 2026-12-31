import { expect, test } from "nsh/test";
import { toRatings, toTitle, unique } from "./seerr";

const none = {
  tvdb_score: null,
  imdb_score: null,
  imdb_votes: null,
  rotten_tomatoes_critics: null,
  rotten_tomatoes_audience: null,
  metacritic: null,
  tmdb_score: null,
  anilist_score: null,
};

test("ratings keep the order and the writing of their sites, and drop what's missing", () => {
  expect(toRatings(none)).toEqual([]);
  expect(toRatings({ ...none, imdb_score: 8, rotten_tomatoes_critics: 92, metacritic: 79, tvdb_score: 0 })).toEqual([
    { site: "IMDb", score: "8.0" },
    { site: "Rotten Tomatoes", score: "92%" },
    { site: "Metacritic", score: "79" },
  ]);
});

test("a movie and a show with one TMDB id stay apart, repeats don't", () => {
  const wire = {
    id: 10,
    tmdb_id: 1,
    media_type: "movie" as const,
    title: null,
    poster_url: null,
    rating: 0,
    status: "unknown" as const,
    requested_by: null,
  };
  const movie = toTitle(wire);
  expect(movie.title).toBe("Untitled");
  expect(movie.rating).toBe(undefined);
  expect(unique([movie, toTitle({ ...wire, media_type: "tv" }), movie]).map((title) => title.id)).toEqual(["movie:1", "tv:1"]);
});
