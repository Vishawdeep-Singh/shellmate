// Picks a bot's jelly color from a number, so its icon and its 3D jelly always match.

const COLORS = [
  "#ff5c8a", "#7c5cff", "#2fd3a6", "#ffb020", "#3d8bff", "#ff6b3d",
  "#b45cff", "#18c6e8", "#a3e635", "#f43f5e", "#f472b6", "#facc15",
] as const;

export const SHELLMATE_COLOR = "#7c5cff";

export function colorFor(seed: number): string {
  return COLORS[(seed >>> 0) % COLORS.length];
}

/** Picks a color none of the most recent chats use; `recentSeeds` is newest first. */
export function newFaceSeed(recentSeeds: number[]): number {
  const taken = new Set(recentSeeds.slice(0, COLORS.length - 1).map((seed) => (seed >>> 0) % COLORS.length));
  const free = COLORS.map((_, index) => index).filter((index) => !taken.has(index));
  return free[Math.floor(Math.random() * free.length)];
}
