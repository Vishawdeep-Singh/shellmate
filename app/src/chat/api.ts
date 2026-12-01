// Calls into the Rust commands in src-tauri/src/lib.rs. Each one rejects with a readable error message.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AgentActivity, ChatEntry, Conversation, ResultFile } from "./types";

export const listConversations = () => invoke<Conversation[]>("list_conversations");

export const newConversation = (faceSeed: number) => invoke<Conversation>("new_conversation", { faceSeed });

export const conversationTranscript = (id: number) => invoke<ChatEntry[]>("conversation_transcript", { id });

export const deleteConversation = (id: number) => invoke<void>("delete_conversation", { id });

export const sendMessage = (id: number, text: string) => invoke<ChatEntry[]>("send_message", { id, text });

export const conversationFiles = (id: number) => invoke<ResultFile[]>("conversation_files", { id });

export const openFile = (id: number, name: string) => invoke<void>("open_file", { id, name });

export const showFile = (id: number, name: string) => invoke<void>("show_file", { id, name });

export function onAgentActivity(handle: (activity: AgentActivity) => void): Promise<UnlistenFn> {
  return listen<AgentActivity>("agent-activity", (event) => handle(event.payload));
}
