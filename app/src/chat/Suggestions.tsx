// Ideas for a first task, shown in an empty chat so it is clear what a jelly can do.

import { CalendarCheckIcon, HandshakeIcon, SearchIcon, TrophyIcon, type LucideIcon } from "lucide-react";

interface Suggestion {
  icon: LucideIcon;
  title: string;
  hint: string;
  prompt: string;
}

const SUGGESTIONS: Suggestion[] = [
  {
    icon: SearchIcon,
    title: "Research a topic",
    hint: "How Indian startups are using AI agents",
    prompt:
      "Research how Indian startups are using AI agents right now. Read real sources, then give me a one-page brief: who the key players are, what's working, what isn't, and what I should keep an eye on.",
  },
  {
    icon: TrophyIcon,
    title: "Find the best one",
    hint: "Noise-cancelling headphones under ₹25k",
    prompt:
      "Find the best noise-cancelling headphones under ₹25,000 in India. Compare reviews and today's prices across stores, put the top options in a spreadsheet, and tell me which one to buy and where.",
  },
  {
    icon: HandshakeIcon,
    title: "Negotiate for me",
    hint: "Get a better salary offer",
    prompt:
      "I've been offered ₹28 LPA as a backend engineer in Bengaluru with 4 years of experience. Research what the market pays for this role, tell me what to ask for, and write my counter-offer email plus a short script for the call.",
  },
  {
    icon: CalendarCheckIcon,
    title: "Plan it for me",
    hint: "A weekend getaway from Delhi under ₹40k",
    prompt:
      "Plan a long weekend trip from Delhi for two people under ₹40,000 in total, sometime in the next two months. Pick the best place for that season, check real prices, and give me a day-by-day plan.",
  },
];

export function Suggestions({ onPick }: { onPick: (prompt: string) => void }) {
  return (
    <div className="suggestions">
      {SUGGESTIONS.map(({ icon: Icon, title, hint, prompt }) => (
        <button key={title} type="button" className="suggestion" onClick={() => onPick(prompt)}>
          <Icon className="size-4 text-muted-foreground" />
          <span className="suggestion-title">{title}</span>
          <span className="suggestion-hint">{hint}</span>
        </button>
      ))}
    </div>
  );
}
