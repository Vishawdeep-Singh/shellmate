// The prompt box: Enter sends, Shift+Enter adds a line.

import { useState } from "react";
import { ArrowUpIcon } from "lucide-react";
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupTextarea } from "@/components/ui/input-group";

interface ComposerProps {
  onSend: (text: string) => void;
  isWorking: boolean;
  placeholder: string;
}

export function Composer({ onSend, isWorking, placeholder }: ComposerProps) {
  const [draft, setDraft] = useState("");

  function send() {
    const text = draft.trim();
    if (!text || isWorking) return;
    setDraft("");
    onSend(text);
  }

  return (
    <form
      className="composer"
      onSubmit={(event) => {
        event.preventDefault();
        send();
      }}
    >
      <InputGroup>
        <InputGroupTextarea
          value={draft}
          autoFocus
          placeholder={placeholder}
          className="max-h-40 min-h-14 select-text"
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.shiftKey) {
              event.preventDefault();
              send();
            }
          }}
        />
        <InputGroupAddon align="block-end" className="justify-between">
          <span className="text-xs text-muted-foreground">{isWorking ? "Your jelly is working…" : "Enter to send"}</span>
          <InputGroupButton type="submit" variant="default" size="icon-sm" disabled={!draft.trim() || isWorking}>
            <ArrowUpIcon />
            <span className="sr-only">Send</span>
          </InputGroupButton>
        </InputGroupAddon>
      </InputGroup>
    </form>
  );
}
