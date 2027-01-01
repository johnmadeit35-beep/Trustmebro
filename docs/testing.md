# Tests and known limits

State of 31 December 2026, version 1.0.0, Windows 11.

## Automatic tests

| Tests | What they cover | Result |
|---|---|---|
| Rust, single parts | classification, gate, style, safety, memory, duplicates, schedules, rules, encryption, downloads, private addresses, small disks, media, sticker files, judging transcripts, order of the listeners | 99 passed |
| Rust, engine | whole decisions with a pretend model: consent, forgetting, fallbacks, manipulation, limits, words from recordings, invented facts | 21 passed |
| Conversations | 130 scripted talks in [simulations.txt](../crates/app/src/simulations.txt): jokes, arguments, sad moments, trick messages, spam, other languages, several people at once | 130 as expected |
| Rust, whole program | joining a group, answering, wishes of members, restart, missing rights, dead model, wrong token, plans, rules, sign-in, live feed, backup and restore, pictures, GIFs, videos, voices, private chats, broken files, dead services, against a pretend Telegram and a pretend AI | 12 passed |
| Dashboard logic | the unit tests of the web app | 9 passed |
| Browser | 70 tests in Chrome, against the finished `TrustMeBro.exe`: every page on a computer and on a phone, 50 jumps through the menu, buttons, sliders, dialogs, forms, uploads, themes, simulator, model battle, backup and restore, password, and the whole way to going live against a pretend Telegram. Any error in the console or failed request fails the test. | 70 passed |
| `cargo fmt`, `cargo clippy -D warnings`, `tsc` | | clean |

Run them yourself:

```
cargo test --workspace
npm --prefix web test
npm --prefix web run e2e
```

`e2e` starts the debug program with an empty folder of its own. It never touches your data. Set `TMB_E2E_EXE` to test another program file, for example the finished `TrustMeBro.exe`.

The simulator has the same 130 conversations under **Run a scenario** and **Run all tests**, so you can also run them with your own model and personality.

## Live check of eyes and ears

`cargo test --workspace` uses pretend services. This one uses the real ones, with a pretend Telegram, and prints what he saw, heard and answered:

```bash
GROQ_API_KEY=... QWEN_API_KEY=... QWEN_BASE_URL=... GEMINI_API_KEY=... GEMINI_ONLY_FOR_HEARING=true \
TMB_LIVE=/folder/with/files cargo test -p trustmebro --test whole -- live --exact --ignored --nocapture
```

The folder holds the files and a `live.json`: `[{"who": "Mira", "kind": "photo", "file": "lake.jpg", "text": "look at this"}, {"who": "Waffle", "group": true, "kind": "voice", "file": "hey.ogg"}]`. Kinds are `text`, `photo`, `animation`, `video`, `video_note`, `voice`, `audio`, `sticker` and `document`. It uses a few of today's free requests.

## Checked with the real services

| Service | Result |
|---|---|
| Telegram | Works in a small real group (one person and the bot): it introduced itself, answered when called by name or username in 6 to 17 seconds, did a calculation, refused to show its instructions, stopped joking when somebody mourned, and obeyed "dont roast me", "leave me alone", "forget me" and their opposites within about a second. A meme sent from the dashboard arrived. The test found three mistakes, all fixed: "@botname remember that…" only worked if the username began with "trustmebro", it went quiet after eight answers to one person in ten minutes (now 20), and "send a meme" was answered with a sticker. |
| Railway, trial plan | Builds the `Dockerfile` in about 4 minutes and runs it in Amsterdam: Telegram, the AI, the content sources, video conversion and the small 500 MB disk work. It uses about 64 MB of memory and almost no processor time. From outside, a stranger could neither choose the password nor read anything. |
| Inferway, `qwen/qwen4-35b-a3b-uncensored` | Works. A 12 message talk in the simulator: in character, refused to reveal its instructions, quiet when somebody mourned, answered Turkish in English. Answers took 5 to 30 seconds, because free requests wait in line. |
| Inferway, `qwen/qwen4-35b-a3b` | Refused with "payment required". The bot does not use it. |
| Eyes, `qwen/qwen4-35b-a3b-uncensored` | Works on real files: a painting, a cat GIF, a meme, a 30 second interview. He saw what happens in the clips, read the text and reacted to it. |
| Ears, Groq Whisper | Works: English, Turkish and Arabic voices, and the sound of a video. 0.3 seconds each. Noise is not taken for words. |
| Ears, Google Gemini | Works for Kurdish, but the free plan is often busy: answers took 1 to 30 seconds and some failed. Then the smaller model helps, or he asks again. Numbers in [ai-providers.md](ai-providers.md#eyes-and-ears). |
| All of it together | Answers to voices, pictures and GIFs took 4 to 11 seconds, a Kurdish voice up to 35. |
| Memegen, JokeAPI, icanhazdadjoke, Useless Facts, xkcd | Work |
| Wikimedia Commons | Works for pictures and videos, a few at a time. It limits programs that do not give a contact address, see below. |
| Internet Archive | Works. A clip takes about 40 seconds to arrive, in the background. |
| A TikTok link, an Instagram link | Work. One other TikTok post was blocked for this network by TikTok. |
| FFmpeg and yt-dlp download | Works, with a checksum check |

## Not tested

- **A real group with several people, for days.** The real test was short and had one person in it. Posts at random times, videos and joining a conversation unasked were only seen against a pretend Telegram.
- **Docker Compose and the systemd service.** The `Dockerfile` itself runs on Railway, but `docker-compose.yml` and `deploy/trustmebro.service` have not been tried.
- **OpenRouter, Mistral, GIPHY and Pixabay.** No keys were available. Their addresses, limits and model names come from their documentation. Of Groq and Gemini only the listening was tried.
- **Kurdish Badini.** No recordings with a known text were found.

## Measured

The finished program on this computer, in demo mode with four active invented groups: 36 MB of memory when idle, 43 MB after clicking through the dashboard, less than 1 % of one processor core. The program file is 32 MB with the dashboard inside.

## Security check

A script attacked a test copy: 12 tricks to leave the folder, 19 links and a feed pointing into the own network, 7 disguised files, forged and unsigned requests, a live feed from a foreign website, nonsense in the settings, and a search for full keys in every answer and log. Nothing got through.

## Known limits

**Telegram**
- A bot sees normal messages only with privacy mode off, or as an admin. It sees reactions only as an admin. This bot does not need to be one, so it learns from replies instead.
- Uploads up to 50 MB, downloads up to 20 MB, about 20 messages a minute in one group.
- Only one running program can use a token. A second one makes Telegram answer "conflict", and the dashboard says so.

**Content**
- TikTok and Instagram have no free, permitted way to search or browse for bots. Links to public posts work until those sites change something. Then `update.bat` usually helps, because it fetches the newest yt-dlp. Auto reels send those imported joke clips, not Wikimedia animal films.
- Wikimedia holds back programs without a contact address. Put an email or web address into `TMB_CONTACT` in `.env` if few items arrive. It is sent to Wikimedia only.
- xkcd comics may be shared for non-commercial purposes only. The pictures behind classic meme templates belong to their owners, which is why Memegen is off at the start.
- Recognizing duplicates works on the look of a picture and a few frames of a video. A strongly changed copy can slip through.

**AI**
- Free models are slower and change without notice. If the talk has moved on before an answer arrives, the bot drops it.
- The word filters and checks are made for English. The bot reads other languages but always writes English.

**Running it**
- One program per data folder. The bot is made for a handful of groups on one computer, not for thousands.
- Behind a reverse proxy without `TMB_BEHIND_PROXY=1` all visitors share one address, so wrong passwords from a stranger also slow down your own sign-in for up to 15 minutes.
