// The chat shapes the Rust side sends; they mirror shellmate::store::Conversation, chat::ChatEntry,
// events::AgentEvent and results::ResultFile.

export interface Conversation {
  id: number;
  title: string;
  face_seed: number;
}

export type ChatEntry =
  | { role: "user"; text: string }
  | { role: "assistant"; text: string }
  | { role: "note"; text: string }
  | { role: "tool"; name: string; detail: string; summary: string | null; is_failed: boolean }
  | { role: "screenshot"; src: string };

export type AgentEvent =
  | { kind: "slash_expanded"; count: number }
  | { kind: "text_delta"; depth: number; text: string }
  | { kind: "model_note"; depth: number; text: string }
  | { kind: "tool_started"; depth: number; tool: string; detail: string }
  | { kind: "tool_finished"; depth: number; tool: string; output: string }
  | { kind: "tool_failed"; depth: number; tool: string; error: string }
  | { kind: "forked"; depth: number }
  | { kind: "screen"; depth: number; address: string; image: string };

export interface AgentActivity {
  conversation_id: number;
  event: AgentEvent;
}

export type Preview =
  | { kind: "table"; header: string[]; rows: string[][]; total_rows: number }
  | { kind: "text"; text: string };

export interface ResultFile {
  name: string;
  bytes: number;
  preview: Preview | null;
}

/** What the jelly's browser showed last. */
export interface Screen {
  address: string;
  image: string;
}
