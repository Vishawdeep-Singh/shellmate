// The list of conversations on the left, each with its jelly, and the button that starts a new one.

import { PlusIcon, XIcon } from "lucide-react";
import { BotFace } from "../bots/BotFace";
import { Button } from "@/components/ui/button";
import type { Conversation } from "./types";

interface ConversationListProps {
  conversations: Conversation[];
  openId: number | null;
  onOpen: (id: number) => void;
  onNew: () => void;
  onDelete: (id: number) => void;
}

export function ConversationList({ conversations, openId, onOpen, onNew, onDelete }: ConversationListProps) {
  return (
    <aside className="sidebar">
      <Button className="w-full" onClick={onNew}>
        <PlusIcon data-icon="inline-start" />
        New task
      </Button>

      {conversations.length > 0 && <span className="sidebar-label">Recent</span>}
      <nav className="chat-list">
        {conversations.map((conversation) => (
          <div
            key={conversation.id}
            role="button"
            tabIndex={0}
            className={conversation.id === openId ? "chat-item selected" : "chat-item"}
            onClick={() => onOpen(conversation.id)}
            onKeyDown={(event) => event.key === "Enter" && onOpen(conversation.id)}
          >
            <BotFace seed={conversation.face_seed} size={30} />
            <span className="chat-title">{conversation.title || "New chat"}</span>
            <button
              className="delete-chat"
              title="Delete this chat"
              onClick={(event) => {
                event.stopPropagation();
                onDelete(conversation.id);
              }}
            >
              <XIcon className="size-3.5" />
            </button>
          </div>
        ))}
      </nav>
    </aside>
  );
}
