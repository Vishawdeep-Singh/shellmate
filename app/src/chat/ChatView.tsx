// One conversation: its jelly, the thread of messages and work, the files it made, its live browser, and the prompt box.

import { useEffect, useState } from "react";
import { Streamdown } from "streamdown";
import { Bot3D } from "@/bots/shape3d/Bot3D";
import type { TrickTrigger } from "@/bots/shape3d/JellyBot";
import { CELEBRATIONS } from "@/bots/shape3d/motion";
import { colorFor } from "@/bots/traits";
import { Bubble, BubbleContent } from "@/components/ui/bubble";
import { Message, MessageContent } from "@/components/ui/message";
import {
  MessageScroller,
  MessageScrollerButton,
  MessageScrollerContent,
  MessageScrollerItem,
  MessageScrollerProvider,
  MessageScrollerViewport,
} from "@/components/ui/message-scroller";
import { conversationFiles, conversationTranscript, onAgentActivity, openFile, sendMessage, showFile } from "./api";
import { toBlocks, type Block } from "./blocks";
import { Composer } from "./Composer";
import { LiveScreen } from "./LiveScreen";
import { ResultFiles } from "./ResultFiles";
import { Suggestions } from "./Suggestions";
import type { AgentEvent, ChatEntry, Conversation, ResultFile, Screen } from "./types";
import { WorkTrace } from "./WorkTrace";

function updateLastStep(live: ChatEntry[], tool: string, change: Partial<Extract<ChatEntry, { role: "tool" }>>): ChatEntry[] {
  const matches = live.flatMap((entry, at) => (entry.role === "tool" && entry.name === tool ? [at] : []));
  const index = matches[matches.length - 1];
  if (index === undefined) return live;
  return live.map((entry, at) => (at === index ? ({ ...entry, ...change } as ChatEntry) : entry));
}

function withEvent(live: ChatEntry[], event: AgentEvent): ChatEntry[] {
  if ("depth" in event && event.depth > 0) return live;
  const last = live[live.length - 1];
  switch (event.kind) {
    case "tool_started": {
      // Text streamed right before a step was the jelly talking to itself, not its answer.
      const settled = last?.role === "assistant" ? [...live.slice(0, -1), { role: "note" as const, text: last.text.trim() }] : live;
      return [...settled, { role: "tool", name: event.tool, detail: event.detail, summary: null, is_failed: false }];
    }
    case "tool_finished": {
      const summary = event.output.split("\n")[0].match(/^Did: (.*)$/)?.[1] ?? null;
      return summary ? updateLastStep(live, event.tool, { summary }) : live;
    }
    case "tool_failed":
      return updateLastStep(live, event.tool, { is_failed: true });
    case "text_delta":
      if (last?.role === "assistant") return [...live.slice(0, -1), { role: "assistant", text: last.text + event.text }];
      return [...live, { role: "assistant", text: event.text }];
    default:
      return live;
  }
}

function BlockView({ block, isRunning }: { block: Block; isRunning: boolean }) {
  switch (block.kind) {
    case "user":
      return (
        <Message align="end">
          <MessageContent>
            <Bubble align="end">
              <BubbleContent className="whitespace-pre-wrap select-text">{block.text}</BubbleContent>
            </Bubble>
          </MessageContent>
        </Message>
      );
    case "answer":
      return (
        <Message align="start">
          <MessageContent>
            <Streamdown className="min-w-0 text-sm leading-relaxed select-text" isAnimating={isRunning}>
              {block.text}
            </Streamdown>
          </MessageContent>
        </Message>
      );
    case "work":
      return <WorkTrace steps={block.steps} isRunning={isRunning} />;
  }
}

export function ChatView({ conversation, onReplied }: { conversation: Conversation; onReplied: () => void }) {
  const [entries, setEntries] = useState<ChatEntry[]>([]);
  const [live, setLive] = useState<ChatEntry[]>([]);
  const [files, setFiles] = useState<ResultFile[]>([]);
  const [screen, setScreen] = useState<Screen | null>(null);
  const [isWorking, setIsWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [trick, setTrick] = useState<TrickTrigger | null>(null);

  useEffect(() => {
    conversationTranscript(conversation.id)
      .then(setEntries)
      .catch((reason) => setError(String(reason)));
    conversationFiles(conversation.id)
      .then(setFiles)
      .catch((reason) => setError(String(reason)));
  }, [conversation.id]);

  useEffect(() => {
    const stopListening = onAgentActivity(({ conversation_id, event }) => {
      if (conversation_id !== conversation.id) return;
      if (event.kind === "screen") setScreen({ address: event.address, image: event.image });
      else setLive((current) => withEvent(current, event));
    });
    return () => {
      stopListening.then((unlisten) => unlisten());
    };
  }, [conversation.id]);

  async function send(text: string) {
    if (!text.trim() || isWorking) return;
    setError(null);
    setLive([]);
    setEntries((current) => [...current, { role: "user", text }]);
    setIsWorking(true);
    setTrick({ kind: "surprised", id: Date.now() });
    try {
      setEntries(await sendMessage(conversation.id, text));
      setTrick({ kind: CELEBRATIONS[Math.floor(Math.random() * CELEBRATIONS.length)], id: Date.now() });
    } catch (reason) {
      setError(String(reason));
      setTrick({ kind: "dizzy", id: Date.now() });
    } finally {
      setIsWorking(false);
      setLive([]);
      onReplied();
      conversationFiles(conversation.id).then(setFiles).catch((reason) => setError(String(reason)));
    }
  }

  const color = colorFor(conversation.face_seed);
  const isEmpty = entries.length === 0 && !isWorking;

  if (isEmpty) {
    return (
      <main className="chat is-empty">
        <div className="hero">
          <Bot3D color={color} size={200} trigger={trick} />
          <h1>Hi! What should I do for you?</h1>
          <p className="muted">I have my own computer and browser, so I can research, compare and make files for you.</p>
          <Composer onSend={send} isWorking={isWorking} placeholder="Describe a task, like you would to an assistant…" />
          <Suggestions onPick={send} />
        </div>
      </main>
    );
  }

  const blocks = toBlocks(isWorking ? [...entries, ...live] : entries);
  const lastBlock = blocks[blocks.length - 1];
  const isThinking = isWorking && lastBlock?.kind === "user";

  return (
    <main className="chat">
      <header className="chat-header">
        <Bot3D color={color} size={56} trigger={trick} />
        <div className="chat-heading">
          <h1>{conversation.title || "New chat"}</h1>
          <p className="muted">
            {isWorking ? <span className="status-dot is-working" /> : <span className="status-dot" />}
            {isWorking ? "Working on it…" : "Ready for the next task"}
          </p>
        </div>
      </header>

      <div className="chat-body">
        <div className="thread">
          <MessageScrollerProvider autoScroll>
            <MessageScroller className="min-h-0 flex-1">
              <MessageScrollerViewport>
                <MessageScrollerContent className="thread-column flex flex-col gap-5 py-6">
                  {blocks.map((block, index) => (
                    <MessageScrollerItem key={index} messageId={String(index)} scrollAnchor={block.kind === "user"}>
                      <BlockView block={block} isRunning={isWorking && index === blocks.length - 1} />
                    </MessageScrollerItem>
                  ))}
                  {isThinking && (
                    <MessageScrollerItem messageId="thinking">
                      <span className="shimmer text-sm text-muted-foreground">Getting started</span>
                    </MessageScrollerItem>
                  )}
                  {!isWorking && files.length > 0 && (
                    <MessageScrollerItem messageId="files">
                      <ResultFiles
                        files={files}
                        onOpen={(name) => openFile(conversation.id, name).catch((reason) => setError(String(reason)))}
                        onShow={(name) => showFile(conversation.id, name).catch((reason) => setError(String(reason)))}
                      />
                    </MessageScrollerItem>
                  )}
                  {error && (
                    <MessageScrollerItem messageId="error">
                      <Message align="start">
                        <MessageContent>
                          <Bubble variant="destructive">
                            <BubbleContent className="select-text">{error}</BubbleContent>
                          </Bubble>
                        </MessageContent>
                      </Message>
                    </MessageScrollerItem>
                  )}
                </MessageScrollerContent>
              </MessageScrollerViewport>
              <MessageScrollerButton />
            </MessageScroller>
          </MessageScrollerProvider>
          <div className="thread-column pb-5">
            <Composer onSend={send} isWorking={isWorking} placeholder="Ask for something else…" />
          </div>
        </div>

        {screen && (
          <aside className="screen-panel">
            <LiveScreen screen={screen} isWorking={isWorking} />
          </aside>
        )}
      </div>
    </main>
  );
}
