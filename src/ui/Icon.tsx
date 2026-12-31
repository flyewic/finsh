import { Image } from "nsh";
import { isTv, scale } from "../layout";
import arrowLeft from "../assets/icons/arrow-left.svg";
import check from "../assets/icons/check.svg";
import chevronDown from "../assets/icons/chevron-down.svg";
import chevronLeft from "../assets/icons/chevron-left.svg";
import chevronRight from "../assets/icons/chevron-right.svg";
import circleAlert from "../assets/icons/circle-alert.svg";
import eye from "../assets/icons/eye.svg";
import film from "../assets/icons/film.svg";
import home from "../assets/icons/house.svg";
import info from "../assets/icons/info.svg";
import logOut from "../assets/icons/log-out.svg";
import music from "../assets/icons/music.svg";
import play from "../assets/icons/play.svg";
import search from "../assets/icons/search.svg";
import settings from "../assets/icons/settings.svg";
import star from "../assets/icons/star.svg";
import tv from "../assets/icons/tv.svg";
import audioLines from "../assets/icons/audio-lines.svg";
import captions from "../assets/icons/captions.svg";
import library from "../assets/icons/library.svg";
import maximize from "../assets/icons/maximize.svg";
import minimize from "../assets/icons/minimize.svg";
import pause from "../assets/icons/pause.svg";
import skipBack from "../assets/icons/rotate-ccw.svg";
import skipForward from "../assets/icons/rotate-cw.svg";
import volume from "../assets/icons/volume-2.svg";
import volumeOff from "../assets/icons/volume-x.svg";
import chapters from "../assets/icons/list-video.svg";
import refresh from "../assets/icons/refresh-cw.svg";
import layoutIcon from "../assets/icons/panels-top-left.svg";
import plus from "../assets/icons/plus.svg";
import users from "../assets/icons/users.svg";
import heart from "../assets/icons/heart.svg";
import heartFilled from "../assets/icons/heart-filled.svg";
import compass from "../assets/icons/compass.svg";
import close from "../assets/icons/x.svg";

const icons = {
  arrowLeft, check, chevronDown, chevronLeft, chevronRight, circleAlert, close, eye, film,
  home, info, layout: layoutIcon, logOut, music, play, search, settings, star, tv,
  audioLines, captions, chapters, library, maximize, minimize, compass, heart, heartFilled, pause, plus, refresh, users, skipBack, skipForward, volume, volumeOff,
};
export type IconName = keyof typeof icons;

const DEFAULT_SIZE = 16;

function iconSize(className?: string, size?: number): number {
  if (size !== undefined) return size;
  if (!className) return DEFAULT_SIZE;
  let found = DEFAULT_SIZE;
  for (const match of className.matchAll(/\bsize-(?:\[(\d+(?:\.\d+)?)px\]|(\d+(?:\.\d+)?))\b/g)) {
    found = match[1] ? Number(match[1]) : Number(match[2]) * 4;
  }
  return found;
}

/** A Lucide icon, 16pt and muted unless `class` or `size` sizes or tints it. */
export function Icon(props: { name: IconName; class?: string; size?: number }) {
  // Text grows on a TV, so icons do too, with room on both sides for the difference.
  const grow = () => Math.min(1.6, scale());
  const style = () => {
    const tvMode = isTv();
    if (!tvMode && props.size === undefined) return undefined;
    return {
      ...(props.size !== undefined ? { width: props.size, height: props.size } : {}),
      ...(tvMode ? { transform: [{ scale: grow() }], marginHorizontal: ((grow() - 1) * iconSize(props.class, props.size)) / 2 } : {}),
    };
  };
  return (
    <Image
      src={icons[props.name]}
      class={`size-4 tint-muted-foreground ${props.class ?? ""}`}
      style={style()}
    />
  );
}
