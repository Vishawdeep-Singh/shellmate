// The jelly's browser as a small window: its address bar and the latest screenshot, updated after every step.

import { GlobeIcon } from "lucide-react";
import type { Screen } from "./types";

export function LiveScreen({ screen, isWorking }: { screen: Screen; isWorking: boolean }) {
  return (
    <section className="live-screen" aria-label="The jelly's browser">
      <header className="live-screen-bar">
        <span className="live-screen-dots" aria-hidden="true">
          <i />
          <i />
          <i />
        </span>
        <span className="live-screen-address">
          <GlobeIcon className="size-3 shrink-0" />
          <span className="truncate">{screen.address.replace(/^https?:\/\/(www\.)?/, "")}</span>
        </span>
        <span className={isWorking ? "live-badge is-live" : "live-badge"}>{isWorking ? "Live" : "Last seen"}</span>
      </header>
      <img key={screen.image.length} src={screen.image} alt="What the jelly sees in its browser" />
    </section>
  );
}
