// The window: a draggable title bar, the conversations on the left, and the open conversation.

import { useEffect, useState } from "react";
import { PlusIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { FaceSvg } from "./bots/BotFace";
import { Bot3D } from "./bots/shape3d/Bot3D";
import { SHELLMATE_COLOR, newFaceSeed } from "./bots/traits";
import { deleteConversation, listConversations, newConversation } from "./chat/api";
import { ChatView } from "./chat/ChatView";
import { ConversationList } from "./chat/ConversationList";
import type { Conversation } from "./chat/types";

export default function App() {
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [openId, setOpenId] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    listConversations()
      .then((loaded) => {
        setConversations(loaded);
        setOpenId(loaded[0]?.id ?? null);
      })
      .catch((reason) => setError(String(reason)));
  }, []);

  const open = conversations.find((conversation) => conversation.id === openId) ?? null;

  async function startConversation() {
    if (open && open.title === "") return;
    try {
      const conversation = await newConversation(newFaceSeed(conversations.map((conversation) => conversation.face_seed)));
      setConversations((current) => [conversation, ...current]);
      setOpenId(conversation.id);
    } catch (reason) {
      setError(String(reason));
    }
  }

  async function removeConversation(id: number) {
    try {
      await deleteConversation(id);
      const remaining = await listConversations();
      setConversations(remaining);
      if (id === openId) setOpenId(remaining[0]?.id ?? null);
    } catch (reason) {
      setError(String(reason));
    }
  }

  async function refreshList() {
    try {
      setConversations(await listConversations());
    } catch (reason) {
      setError(String(reason));
    }
  }

  return (
    <div className="app">
      <header className="titlebar" data-tauri-drag-region>
        <span className="brand" data-tauri-drag-region>
          <FaceSvg color={SHELLMATE_COLOR} size={22} />
          shellmate
        </span>
      </header>

      <div className="body">
        <ConversationList
          conversations={conversations}
          openId={openId}
          onOpen={setOpenId}
          onNew={startConversation}
          onDelete={removeConversation}
        />

        {error ? (
          <main className="empty">
            <div className="error-banner">{error}</div>
          </main>
        ) : open ? (
          <ChatView key={open.id} conversation={open} onReplied={refreshList} />
        ) : (
          <main className="empty">
            <Bot3D color={SHELLMATE_COLOR} size={220} />
            <h1>Meet your jellies</h1>
            <p className="muted">Each chat gets its own jelly with its own computer and browser. Give it a task and watch it work.</p>
            <Button size="lg" onClick={startConversation}>
              <PlusIcon data-icon="inline-start" />
              Start a task
            </Button>
          </main>
        )}
      </div>
    </div>
  );
}
