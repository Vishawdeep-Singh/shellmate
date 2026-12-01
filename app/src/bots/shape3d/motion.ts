// How a shape bot moves: an always-on float with blinks and glances, and tricks layered on top that ease back to rest.

export type TrickKind = "jump" | "spin" | "flip" | "squish" | "wobble" | "dizzy" | "peek" | "surprised";

export const TRICK_KINDS: TrickKind[] = ["jump", "spin", "flip", "squish", "wobble", "dizzy", "peek", "surprised"];
export const CELEBRATIONS: TrickKind[] = ["jump", "flip", "spin"];

export interface Pose {
  x: number;
  y: number;
  rotX: number;
  rotY: number;
  rotZ: number;
  stretch: number;
  eyeLift: number;
  eyeOpen: number;
  gaze: number;
}

interface Trick {
  duration: number;
  apply: (pose: Pose, progress: number) => void;
}

const clamp01 = (t: number) => Math.min(1, Math.max(0, t));
const hop = (t: number) => Math.sin(Math.PI * clamp01(t));
const easeInOut = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);

function landing(progress: number): number {
  if (progress < 0.15) return 1 - 0.2 * hop(progress / 0.15);
  if (progress > 0.85) return 1 - 0.16 * hop((progress - 0.85) / 0.15);
  return 1.07;
}

function glanceAt(time: number): number {
  const moment = Math.floor(time / 2.7);
  const noise = Math.abs(Math.sin(moment * 12.9898) * 43758.5453) % 1;
  return noise < 0.4 ? 0 : noise < 0.7 ? -1 : 1;
}

export function idlePose(time: number): Pose {
  const isBlinking = time % 4.1 < 0.11 || (time + 0.3) % 9.7 < 0.1;
  return {
    x: 0,
    y: Math.sin(time * 1.8) * 0.07,
    rotX: 0,
    rotY: 0,
    rotZ: Math.sin(time * 1.1) * 0.04,
    stretch: 1 + Math.sin(time * 1.8) * 0.02,
    eyeLift: 0,
    eyeOpen: isBlinking ? 0.1 : 1,
    gaze: glanceAt(time),
  };
}

export const TRICKS: Record<TrickKind, Trick> = {
  jump: {
    duration: 1.0,
    apply(pose, p) {
      const air = clamp01((p - 0.15) / 0.7);
      pose.y += hop(air) * 0.8;
      pose.stretch = landing(p);
      pose.eyeLift = 0.05 * hop(air);
    },
  },
  spin: {
    duration: 1.2,
    apply(pose, p) {
      pose.rotY += Math.PI * 2 * easeInOut(p);
      pose.y += hop(p) * 0.25;
    },
  },
  flip: {
    duration: 1.4,
    apply(pose, p) {
      const air = clamp01((p - 0.15) / 0.7);
      pose.y += hop(air) * 1.1;
      pose.rotX -= Math.PI * 2 * easeInOut(air);
      pose.stretch = landing(p);
    },
  },
  squish: {
    duration: 1.0,
    apply(pose, p) {
      const fade = 1 - p;
      pose.stretch = 1 + Math.sin(p * Math.PI * 5) * 0.22 * fade;
      pose.eyeOpen = Math.min(pose.eyeOpen, 1 - 0.6 * hop(p * 2));
    },
  },
  wobble: {
    duration: 1.4,
    apply(pose, p) {
      const fade = 1 - p;
      pose.rotZ = Math.sin(p * Math.PI * 7) * 0.3 * fade;
      pose.x = Math.sin(p * Math.PI * 7) * 0.08 * fade;
    },
  },
  dizzy: {
    duration: 2.4,
    apply(pose, p) {
      const wobble = 1 - p;
      pose.rotY += Math.PI * 6 * easeInOut(clamp01(p / 0.7));
      pose.rotZ = Math.sin(p * Math.PI * 7) * 0.2 * wobble;
      pose.gaze = Math.sin(p * Math.PI * 6);
      pose.eyeOpen = p > 0.7 ? 0.35 : pose.eyeOpen;
    },
  },
  peek: {
    duration: 2.4,
    apply(pose, p) {
      const lean = Math.sin(p * Math.PI * 2) * hop(p) ** 0.5;
      pose.rotZ = lean * 0.35;
      pose.x = -lean * 0.3;
      pose.gaze = -Math.sign(lean);
    },
  },
  surprised: {
    duration: 1.4,
    apply(pose, p) {
      const shock = p < 0.15 ? p / 0.15 : 1 - clamp01((p - 0.6) / 0.4);
      pose.y += hop(clamp01(p / 0.4)) * 0.4;
      pose.rotX -= 0.2 * shock;
      pose.eyeOpen = 1 + 0.4 * shock;
      pose.eyeLift = 0.06 * shock;
      pose.stretch = 1 + 0.12 * shock;
    },
  },
};

const ANGLES = new Set<keyof Pose>(["rotX", "rotY", "rotZ"]);

function shortestTurn(from: number, to: number): number {
  const difference = to - from;
  return Math.atan2(Math.sin(difference), Math.cos(difference));
}

export function settle(current: Pose, target: Pose, seconds: number): void {
  const follow = 1 - Math.exp(-seconds * 14);
  const fast = 1 - Math.exp(-seconds * 40);
  for (const key of Object.keys(target) as (keyof Pose)[]) {
    const step = key === "eyeOpen" ? fast : follow;
    const distance = ANGLES.has(key) ? shortestTurn(current[key], target[key]) : target[key] - current[key];
    current[key] += distance * step;
  }
}
