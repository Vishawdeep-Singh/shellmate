// A bot's jelly as a small shaded SVG with bead eyes, for lists where a live 3D view per row would be too heavy.

import { useId } from "react";
import { colorFor } from "./traits";

const INK = "#16121b";
const JELLY = "M50 14 C72 12 88 28 87 50 C86 72 70 86 48 85 C27 84 12 70 13 49 C14 28 29 15 50 14 Z";

export function FaceSvg({ color, size }: { color: string; size: number }) {
  const id = useId().replace(/[^a-zA-Z0-9_-]/g, "");
  return (
    <svg width={size} height={size} viewBox="0 0 100 100" aria-hidden="true" className="bot-face">
      <defs>
        <radialGradient id={`light-${id}`} gradientUnits="userSpaceOnUse" cx={34} cy={26} r={70}>
          <stop offset="0%" stopColor="#ffffff" stopOpacity={0.45} />
          <stop offset="50%" stopColor="#ffffff" stopOpacity={0} />
        </radialGradient>
        <linearGradient id={`shade-${id}`} gradientUnits="userSpaceOnUse" x1={0} y1={10} x2={0} y2={92}>
          <stop offset="50%" stopColor="#000000" stopOpacity={0} />
          <stop offset="100%" stopColor="#000000" stopOpacity={0.25} />
        </linearGradient>
      </defs>
      <path d={JELLY} fill={color} />
      <path d={JELLY} fill={`url(#shade-${id})`} />
      <path d={JELLY} fill={`url(#light-${id})`} />
      {[40, 60].map((x) => (
        <g key={x}>
          <ellipse cx={x} cy={45} rx={4.6} ry={5.4} fill={INK} />
          <circle cx={x - 1.6} cy={43} r={1.4} fill="#ffffff" />
        </g>
      ))}
    </svg>
  );
}

export function BotFace({ seed, size }: { seed: number; size: number }) {
  return <FaceSvg color={colorFor(seed)} size={size} />;
}
