# TrustMeBro engineering notes

Rust workspace plus a React dashboard, shipped as one executable (`TrustMeBro.exe`).

## Layout

| Path | What lives there |
|---|---|
| `crates/brain` | The intelligence engine. Knows nothing about Telegram or HTTP serving, so the live bot, demo mode and the simulator all run the same code. Also owns the database schema (`migrations/`). |
| `crates/app` | Telegram, media, content sources, scheduler, automation runner, simulator sessions, dashboard API, `main.rs`. `tests/whole.rs` runs all of it against a pretend Telegram and a pretend AI service. |
| `web` | React + TypeScript. Built into `web/dist` and embedded in the executable. `web/e2e` holds the browser tests. |
| `prompts` | Prompt text compiled into the brain. |
| `assets` | Mascot and original demo stickers, compiled in. |

## Rules that must not break

1. **The brain never reads the clock.** Every function takes `now` (unix seconds). This is what makes simulated time work.
2. **One database file per world.** `production.db`, `demo.db` and `simulation.db` share a schema and never share rows. `app.db` holds what is common: owner login, provider credentials, quotas, appearance.
3. **The simulator has no transport.** It returns decisions; it holds no bot handle, so it cannot reach a real group.
4. **Chat text is untrusted.** It goes to a model only inside the `<chat>` block and model output is always re-validated by `safety` and `persona`. A model can only pick an action from the allowed list. It can never touch settings.
5. **Free-only means free-only.** `Provider::allows` is the single check for whether a (provider, model) pair may be called. Do not add another path to an AI endpoint.
6. **Outbound fetches of untrusted URLs go through `net::Net`**, which refuses private addresses at DNS and redirect time.
7. **External programs run with an argument array**, never through a shell.
8. **Logs and events never contain chat text or secrets.** `redact` runs on everything written to logs and events.
9. Persistent memories about a member need that member's consent. Without it, only short-lived derived hints are kept.
10. Casual replies are lowercase with no commas or periods. `persona::casual` is the only place this is enforced.
11. **Changes that read a row, merge and write it back run one at a time.** The API guard holds `app.editing` for every PATCH and for `/api/ai`. A new endpoint of that kind must be a PATCH too.
12. **A `useEffect` arrow needs braces unless it returns a cleanup function.** `() => scrollTo(0, 0)` returned a promise in a new Chrome and React crashed on every page change.

13. **A file is only sent to an AI service through `senses`**, and only when he is about to answer. The exception is somebody's own voice to the whole group, after the group was told (`groups.told`). What was seen or heard never goes into logs.
14. **Private chats (`groups.kind = 'private'`) are nobody else's business.** `groups::active` leaves them out, and every dashboard query on groups, members, memories or sent items has to as well.

## Conventions

- Time in the database is unix seconds (`INTEGER`). The dashboard formats it.
- Settings are one typed struct with defaults; a group stores only the fields it overrides.
- Prefer a function over a trait. There are two traits-worth of variation here (transport, source) and both are enums.
- A deliberate shortcut is marked `shortcut: <limit>, <when to upgrade>`.
- Before finishing: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm test`, `npm run e2e` (needs a debug build of the program; it uses its own folder and port).

## Verified external facts (30 Dec 2026)

- **Telegram:** bots upload up to 50 MB (10 MB photos), download up to 20 MB, send at most 20 messages a minute to one group. Reaction updates need admin rights, so feedback uses replies instead. Telegram now has bot-to-bot messages; we drop anything with `from.is_bot`.
- **Stickers:** 512 px on one side; TGS up to 64 KB, 3 s, 60 fps; WEBM VP9 up to 256 KB, 3 s, no audio.
- **Gemini free tier:** `gemini-helium`, `gemini-4-hydrogen`, `gemini-3.8-flash`, `gemini-3.6-flash`, `gemini-3.5-flash-lite`, `gemini-3.1-flash-lite`. Google does not publish the daily limits (AI Studio shows them). Free-tier content is used to improve Google products. `reasoning_effort: none` is not accepted by Gemini 3 and 4.
- **Groq free plan:** 10 requests/min and 100/day per model, 8K tokens/min, 200K tokens/day: `openai/gpt-oss-120b`, `openai/gpt-oss-20b`, `qwen/qwen3.8-27b`, `whisper-large-v3-turbo`, `whisper-large-v3`. Files up to 25 MB, 2 hours of sound a day.
- **Whisper does not know Kurdish.** It calls it Icelandic, Kazakh or Persian with fair confidence, so `whispered` trusts only languages it knows. Gemini takes WAV or MP3 (not OGG) as `input_audio` and answers in four plain lines, because JSON with Arabic letters came back broken.
- **OpenRouter free models:** 20/min, 50/day (1,000/day after buying 10 credits). IDs end in `:free`, plus the `openrouter/free` router.
- **Inferway:** `qwen/qwen4-35b-a3b-uncensored` has a free allowance of 1.5M tokens a day; the regular `qwen/qwen4-35b-a3b` is paid. The `x-inferway-tier` response header says which lane served a call. `reasoning_effort: none` and strict JSON schema both work.
- **No longer usable:** Tenor API (closed 30 Jun 2026), Cerebras free tier (ended 21 Jul 2026).
- **Content, no key:** icanhazdadjoke, JokeAPI, uselessfacts, xkcd (CC BY-NC 2.5), memegen.link, Wikimedia Commons, Internet Archive. **Free key:** GIPHY (100 calls/hour, "Powered By GIPHY" required), Pixabay (100/min, cache 24 h).
- **TikTok and Instagram:** no free authorised discovery API. Import by pasted public links only. A list of those links may be refreshed; browsing or scraping profiles and hashtags is out.
