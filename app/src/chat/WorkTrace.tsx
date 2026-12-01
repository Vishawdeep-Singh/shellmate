// One run of the jelly's work as a Trace in plain words: what it did, what it said along the way, and what it saw.
// While it works every step shows; afterwards they fold into "Worked through N steps".

import {
  ArrowLeftIcon,
  CornerDownLeftIcon,
  EyeIcon,
  FilePenIcon,
  FileTextIcon,
  GlobeIcon,
  KeyboardIcon,
  MessageCircleIcon,
  MousePointerClickIcon,
  ScrollTextIcon,
  SparklesIcon,
  SquareTerminalIcon,
  TriangleAlertIcon,
  type LucideIcon,
} from "lucide-react";
import {
  Trace,
  TraceCollapsible,
  TraceCollapsibleContent,
  TraceCollapsibleTrigger,
  TraceDescription,
  TraceIcon,
  TraceLine,
  TraceTitle,
} from "@/components/ui/trace";
import type { Step } from "./blocks";

const LIVE_STEPS_SHOWN = 8;

interface Described {
  icon: LucideIcon;
  title: string;
}

const BROWSER_ICONS: Record<string, LucideIcon> = {
  open: GlobeIcon,
  click: MousePointerClickIcon,
  type: KeyboardIcon,
  press: CornerDownLeftIcon,
  scroll: ScrollTextIcon,
  back: ArrowLeftIcon,
  read: FileTextIcon,
  look: EyeIcon,
};

const BROWSER_LIVE_TITLES: Record<string, string> = {
  open: "Opening a website",
  click: "Clicking",
  type: "Typing",
  press: "Pressing a key",
  scroll: "Scrolling",
  back: "Going back",
  read: "Reading the page",
  look: "Looking at the page",
};

function fileName(detail: string): string {
  const path = detail.replace(/ \(\d+ bytes\)$/, "");
  return path.split("/").pop() || "a file";
}

function describe(step: Extract<Step, { kind: "tool" }>, isLive: boolean): Described {
  switch (step.name) {
    case "Browser": {
      const action = step.detail.split(" ")[0];
      const icon = BROWSER_ICONS[action] ?? GlobeIcon;
      const title = step.summary ?? (isLive ? BROWSER_LIVE_TITLES[action] : undefined) ?? "Used the browser";
      return { icon, title };
    }
    case "Write":
      return { icon: FilePenIcon, title: `${isLive ? "Saving" : "Saved"} ${fileName(step.detail)}` };
    case "Read":
      return { icon: FileTextIcon, title: `${isLive ? "Reading" : "Read"} ${fileName(step.detail)}` };
    case "Bash":
      return { icon: SquareTerminalIcon, title: isLive ? "Working on its computer" : "Worked on its computer" };
    default:
      return { icon: SparklesIcon, title: isLive ? "Working" : "Did a step" };
  }
}

function StepLine({ step, isLive }: { step: Step; isLive: boolean }) {
  if (step.kind === "note") {
    return (
      <TraceLine>
        <TraceIcon>
          <MessageCircleIcon />
        </TraceIcon>
        <span className="min-w-0 text-foreground/80 italic">{step.text}</span>
      </TraceLine>
    );
  }
  if (step.kind === "screenshot") {
    return <img src={step.src} alt="What the jelly saw" className="screenshot-thumb" />;
  }
  const { icon: Icon, title } = describe(step, isLive);
  return (
    <TraceLine status={step.isFailed ? "error" : isLive ? "running" : undefined}>
      <TraceIcon>{step.isFailed ? <TriangleAlertIcon /> : <Icon />}</TraceIcon>
      <TraceTitle>{title}</TraceTitle>
      {step.isFailed && <TraceDescription>didn't work, trying another way</TraceDescription>}
    </TraceLine>
  );
}

export function WorkTrace({ steps, isRunning }: { steps: Step[]; isRunning: boolean }) {
  const toolSteps = steps.filter((step) => step.kind === "tool").length;

  if (isRunning) {
    const hidden = Math.max(0, steps.length - LIVE_STEPS_SHOWN);
    return (
      <Trace>
        {hidden > 0 && <TraceLine status="pending">{hidden} earlier steps</TraceLine>}
        {steps.slice(hidden).map((step, index) => (
          <StepLine key={hidden + index} step={step} isLive={hidden + index === steps.length - 1} />
        ))}
      </Trace>
    );
  }

  return (
    <Trace>
      <TraceCollapsible>
        <TraceCollapsibleTrigger>
          <TraceLine>
            <TraceIcon>
              <SparklesIcon />
            </TraceIcon>
            <TraceTitle>
              Worked through {toolSteps} {toolSteps === 1 ? "step" : "steps"}
            </TraceTitle>
          </TraceLine>
        </TraceCollapsibleTrigger>
        <TraceCollapsibleContent>
          <Trace>
            {steps.map((step, index) => (
              <StepLine key={index} step={step} isLive={false} />
            ))}
          </Trace>
        </TraceCollapsibleContent>
      </TraceCollapsible>
    </Trace>
  );
}
