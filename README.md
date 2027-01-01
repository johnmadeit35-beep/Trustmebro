# TrustMeBro

An autonomous Telegram entertainment bot for private groups, and **TrustMeBro HQ**, the private dashboard that runs it.

It reads the room, posts memes, short videos and jokes at random moments, answers when somebody talks to it, picks the fitting sticker, remembers inside jokes that people allowed it to remember, and stays silent most of the time. It needs no admin role and no commands.

![The overview page](docs/screenshots/overview.png)

One Rust program contains everything: the bot, the brain, the scheduler, the simulator, the database and the dashboard. There is no Python and no separate web server.

## Start in five minutes (Windows 11)

1. Double-click **`setup.bat`**. It checks Rust and Node.js, builds the program and fetches FFmpeg and yt-dlp.
2. Double-click **`start.bat`**. The dashboard opens at <http://localhost:3000>.
3. Choose a password. You are now in **demo mode**: four invented groups, a working dashboard, nothing connected to Telegram.
4. When you like what you see, follow [Going live](docs/setup.md#going-live).

`stop.bat` stops it. `update.bat` makes a backup, builds the new version and keeps the old one if anything fails.

## Documentation

| Topic | Where |
|---|---|
| Installation and Windows setup | [docs/setup.md](docs/setup.md) |
| BotFather and privacy mode | [docs/setup.md](docs/setup.md#1-create-the-bot-with-botfather) |
| AI providers and local AI | [docs/ai-providers.md](docs/ai-providers.md) |
| Dashboard, stickers, content, automation rules, Brain Simulator | [docs/dashboard.md](docs/dashboard.md) |
| Memory management and privacy settings | [docs/privacy.md](docs/privacy.md) |
| Backup, restore, Docker, Railway, Linux, troubleshooting | [docs/operations.md](docs/operations.md) |
| Architecture | [docs/architecture.md](docs/architecture.md) |
| Known limitations and test results | [docs/testing.md](docs/testing.md) |

## What it does

- **Talks like a person in the chat.** Lower case, no full stops or commas, short, English only. Assistant talk and bot talk are rejected by code, not only by the prompt.
- **Knows when to shut up.** Every message goes through a decision: reply, sticker, reaction, meme, or silence. Serious conversations switch the jokes off.
- **Sees and hears.** Pictures, GIFs, videos, memes, stickers and voice messages, in groups and in private chats. He reacts to what is in them instead of describing it. English, Turkish and Arabic work very well, Kurdish as well as free services allow.
- **Entertains by itself.** Videos, pictures and jokes come at random intervals that you set, with quiet hours, and never twice the same.
- **Learns the group, not the people.** It learns which kind of humor lands. It keeps no profile and no ranking of members, and remembers something personal only after that person agreed.
- **Costs nothing by default.** Free-only mode blocks every model that is not on a provider's free list. Several providers can take over from each other, and scripted lines take over when none is available.
- **Lets you test everything first.** The Brain Simulator runs the real engine with invented people, and Model Battle compares models blindly.

## Commands

```text
TrustMeBro                    start the bot and open the dashboard in a browser
TrustMeBro run                start without opening a browser
TrustMeBro stop               stop the running program
TrustMeBro check [--online]   look for problems in the setup
TrustMeBro backup | backups | restore <name>
TrustMeBro reset-password     choose a new dashboard password
TrustMeBro tools              download FFmpeg and yt-dlp (Windows)
```
