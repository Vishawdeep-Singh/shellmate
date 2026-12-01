# Shellmate

![Shellmate's home screen: a 3D jelly bot asks "Hi! What should I do for you?" above a prompt box and four task ideas](docs/home.jpg)

**An AI assistant that does tasks on its own computer, not just answers questions.**

Give Shellmate a goal like *"find the best noise-cancelling headphones under ₹25k"* or *"negotiate my salary offer"*. A small jelly-shaped bot picks it up and works on its **own sandboxed Linux computer**: it browses real websites, writes and runs code, and hands back finished files. You watch its browser live while it works.

## What it does

- **Works on its own computer.** Every chat gets a fresh Docker container with a shell, its own files and a real Chromium browser. Nothing runs on your machine, and each chat is kept apart from the others.
- **Uses the web like a person.** The browser stays open between steps. The bot reads each page as a numbered list of buttons and fields, clicks and types by number, and takes a screenshot when it needs to *see* something (a robot check, a popup, a layout).
- **Shows its work in plain language.** Steps read "Opened github.com" or "Clicked 'Users'" instead of shell commands, and a live window shows what its browser sees.
- **Delivers files, not walls of text.** Spreadsheets and reports it saves show up as cards with a preview, one click from opening, and are copied to `~/Documents/Shellmate`.
- **Says what it actually knows.** Its instructions are rewritten every turn with today's date. It has to try several approaches before giving up, and has to say plainly when it couldn't get live data instead of passing off old knowledge as current.

## How it works

```
 Desktop app (Tauri + React)                      Docker sandbox, one per chat
┌──────────────────────────┐   events   ┌───────────────────────────────────────┐
│ chat · live browser view │◀───────────│  /workspace          (bot's files)    │
│ step list · result files │            │  /workspace/out      (results → you)  │
└────────────┬─────────────┘            │  browser.py ─ Chromium, kept open     │
             │ send_message             └───────────────▲───────────────────────┘
             ▼                                          │ docker exec
 Rust core (shellmate crate)                            │
┌───────────────────────────────────────────────────────┴───────────────────────┐
│ agent loop: model ──▶ tool calls (Browser, Bash, Read, Write) ──▶ results ──┐ │
│      ▲                                                                       │ │
│      └──────────────────────────── until the model answers ◀────────────────┘ │
└───────────────────────────────────────────────────────────────────────────────┘
```

1. The model (Claude Sonnet via OpenRouter) streams its reply and asks for tools.
2. Every tool runs **inside that chat's container** through `docker exec`. The API key never enters the sandbox.
3. The Browser tool talks to a small Playwright service that keeps one Chromium open. Each action returns what happened plus the page's elements. `look` sends a screenshot back to the model as an image.
4. The app gets events as they happen (text, steps, screenshots). When the turn ends, it copies `/workspace/out` to your Documents folder.

## Run it

You need [Rust](https://rustup.rs), [Node](https://nodejs.org) with [pnpm](https://pnpm.io), [Docker Desktop](https://www.docker.com/products/docker-desktop/) running, and an [OpenRouter](https://openrouter.ai) API key.

```sh
# 1. Build the bot's computer (once, and again after changing anything in sandbox/)
docker build -t shellmate-jelly sandbox/

# 2. Start the desktop app
export OPENROUTER_API_KEY=sk-or-...
cd app
pnpm install
pnpm tauri dev
```

There's also a terminal version of the same agent, which works in the current folder:

```sh
cargo run --release -- -p "What files are in this directory?"
```

## Test it

```sh
cargo test                     # unit tests, no Docker needed
cargo test -- --ignored        # sandbox and browser tests: need Docker, the image and internet
cd app && npx tsc --noEmit     # type-check the app
```

Tool definitions are covered by an [insta](https://insta.rs) snapshot. After changing a tool's arguments or doc comments, review it with `cargo insta review`.

## Where to start reading

| File | What it holds |
|---|---|
| `src/chat.rs` | **Start here.** One chat turn: the bot's instructions, the sandbox, and the transcript the app shows. |
| `src/agent.rs` | The agent loop: call the model, run its tools, repeat. |
| `src/tools.rs` | Tool definitions, built from Rust structs, and how each one runs. |
| `src/browser.rs` + `sandbox/browser.py` | The Browser tool and the Chromium service inside the sandbox. |
| `src/sandbox.rs`, `src/machine.rs` | Starting containers and running commands or files in them. |
| `src/results.rs` | Copying the bot's files out and previewing spreadsheets and documents. |
| `app/src-tauri/src/lib.rs` | The desktop app's commands. |
| `app/src/chat/ChatView.tsx` | The chat screen: thread, live browser window and result cards. |

## Stack

Rust (tokio, serde, schemars, async-openai) · Tauri 2 · React 19 + TypeScript · Tailwind v4 + shadcn/ui · Three.js (the jellies) · Docker + Playwright · SQLite
