# Architecture

One program, `TrustMeBro.exe`. It contains the bot, the scheduler, the simulator, the dashboard server and the compiled dashboard. FFmpeg and yt-dlp are separate programs that it starts when media has to be converted or fetched.

```
Telegram ──long polling──> telegram ──> worker (one per group) ──> brain ──> link ──> Telegram
                                                                    │
                        entertain, automation (timers) ─────────────┤
                                                                    │
                        sim (simulation.db, no connection) ─────────┘

Browser ──HTTP + WebSocket──> api ──> the same parts, plus settings, library and analytics
```

## Two crates and a web app

| Part | Job |
|---|---|
| `crates/brain` | Decides whether to speak, what to say and what to remember. It knows nothing about Telegram, web servers or the time of day; every call receives the time. That is why the live bot, the demo and the simulator run exactly the same code. |
| `crates/app` | Telegram, media, content sources, timers, the simulator's sessions, the dashboard's server and the commands of the program. |
| `web` | The dashboard: React, TypeScript, Vite, Tailwind. Built into `web/dist` and baked into the program. |

## What happens to a message

1. **`telegram`** receives it by long polling and turns it into a plain message. Messages from other bots are dropped.
2. **`worker`** puts it into the queue of its group. Several quick messages from one person are read together. Each group has its own queue, so a slow answer in one never holds up another.
3. **`classify`** reads it locally: mood, topic, question, joke, argument, serious moment, attempt to give the bot orders.
4. **`gate`** decides without any AI whether the bot may speak at all: quiet hours, pauses, limits, somebody's wish to be left alone, a sad or heated moment, how much the bot has said lately. Most messages end here and cost nothing.
5. **`context`, `memory`, `humor`, `prompt`** collect what the model needs: the last relevant messages, memories that may be used, what this group finds funny, and the personality.
6. **`providers`** asks the first provider that is free, allowed and within its limits, then the next one. If all fail, `offline` answers with built-in lines, and only people who spoke to the bot get one.
7. **`safety`, `quality`, `persona`** check the answer: nothing harmful, nothing private, no assistant talk, no bot talk, no repeats, lowercase, no commas or periods, short.
8. Before sending, the bot waits as long as a person would need for typing and checks whether the talk has moved on. If so, the answer is dropped.
9. **`link`** is the only door to Telegram. It keeps to Telegram's limits and retries only what is safe to retry.

The model never controls anything. It suggests one action from a fixed list (`reply`, `sticker`, `gif`, `meme`, `reaction`, `silent`), and the program decides.

## Entertainment

`sources` finds new items, `library` refuses duplicates (same file, same looking picture, same joke) and keeps the rights and origin of each item, `media` converts them into something Telegram plays inside the chat, and `entertain` plans the next post of each group. Plans are rows in the database, so a restart neither forgets nor repeats a post.

## Data

| File in `data` | Content |
|---|---|
| `production.db` | the real groups: settings, members' wishes, memories, library, plans, statistics |
| `demo.db` | the invented groups of the demo |
| `simulation.db` | everything the Brain Simulator does |
| `app.db` | the owner's login, providers, usage limits, appearance, encrypted keys |
| `secret.key` | the key that unlocks the stored credentials |
| `files` | media, separate for each world |
| `backups`, `logs`, `tmp` | what their names say |

The worlds never share rows, which is why invented numbers cannot reach the real statistics. SQLite runs in WAL mode with foreign keys on. Changes to the schema are numbered files in `crates/brain/migrations`; each start applies the missing ones.

## Simulator

`sim` runs the brain on its own database and with a connection that delivers nowhere. It holds no bot token, so no mistake in it can reach a real group. **Apply to the live bot** is the only way out. It copies the settings you see on screen and asks first.

## Security in short

- The dashboard listens on this computer only, unless you change `TMB_HOST`. It has one owner, no registration, an Argon2 password hash, a session cookie that scripts cannot read, a CSRF token for every change, a check of the address it is opened under, and a pause after wrong passwords.
- Destructive requests need a confirmation header in addition to the dialog you see.
- Keys are stored encrypted (ChaCha20-Poly1305), shown only as `••••1234`, and removed from logs.
- Addresses that came from outside are fetched by `net`, which refuses private networks, also after a redirect.
- Files are judged by their content, not their name. FFmpeg and yt-dlp get lists of arguments, never a command line, and none of your keys.
- Chat text is data. It stands in a marked block of the prompt and cannot change settings.

## Working on it

```
npm --prefix web install
npm --prefix web run dev        # the dashboard with live reload, forwards to port 3000
cargo run -p trustmebro -- run  # debug build, reads web/dist from the disk
cargo test --workspace
npm --prefix web test
npm --prefix web run e2e        # needs a debug build and FFmpeg
```

[AGENTS.md](../AGENTS.md) lists the rules that must not break and the facts that were checked.
