// Groups a transcript into what the thread shows: your messages, the bot's answers, and each run of work between them.

import type { ChatEntry } from "./types";

export type Step =
  | { kind: "tool"; name: string; detail: string; summary: string | null; isFailed: boolean }
  | { kind: "note"; text: string }
  | { kind: "screenshot"; src: string };

export type Block = { kind: "user"; text: string } | { kind: "answer"; text: string } | { kind: "work"; steps: Step[] };

function stepFor(entry: ChatEntry): Step | null {
  switch (entry.role) {
    case "tool":
      return { kind: "tool", name: entry.name, detail: entry.detail, summary: entry.summary, isFailed: entry.is_failed };
    case "note":
      return { kind: "note", text: entry.text };
    case "screenshot":
      return { kind: "screenshot", src: entry.src };
    default:
      return null;
  }
}

export function toBlocks(entries: ChatEntry[]): Block[] {
  const blocks: Block[] = [];
  for (const entry of entries) {
    const step = stepFor(entry);
    const last = blocks[blocks.length - 1];
    if (step) {
      if (last?.kind === "work") last.steps.push(step);
      else blocks.push({ kind: "work", steps: [step] });
    } else if (entry.role === "user" || entry.role === "assistant") {
      blocks.push({ kind: entry.role === "user" ? "user" : "answer", text: entry.text });
    }
  }
  return blocks;
}
