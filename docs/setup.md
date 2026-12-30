# Installation

## What you need

| | Needed for | Where |
|---|---|---|
| Windows 10 or 11, 64 bit | – | Linux works too, see [operations.md](operations.md#linux-server) |
| Rust | building the program once | <https://rustup.rs>, keep the suggested settings |
| Visual C++ Build Tools | building the program once | the Rust installer offers them |
| Node.js 22 or newer | building the dashboard once | <https://nodejs.org> |
| FFmpeg | videos, GIFs, moving stickers | `setup.bat` fetches it |
| yt-dlp | importing video links | `setup.bat` fetches it |

The finished `TrustMeBro.exe` needs none of the build tools. You can copy it to another Windows PC together with the `tools` folder.

## Windows scripts

| Script | What it does |
|---|---|
| `setup.bat` | Checks Rust and Node.js, builds the dashboard and the program, fetches FFmpeg and yt-dlp and compares their checksums, creates `.env`, brings the databases up to date, and says what is still missing. Safe to run again. |
| `start.bat` | Checks the setup, starts the bot and the dashboard and opens <http://localhost:3000>. Closing the window stops the bot. |
| `stop.bat` | Stops the bot cleanly. |
| `update.bat` | Backs up the databases, gets the new version, updates yt-dlp, builds, and puts the old program back if the new one cannot open the databases. `update.bat deps` also refreshes the libraries, and only keeps them if all tests pass. |

The scripts use `npm.cmd`, so the PowerShell execution policy does not matter.

## First start

The first start asks for a dashboard password (at least 10 characters). It can only be chosen from this computer, or from another device with the code that is printed in the console window. If you forget it, stop the program and run `TrustMeBro reset-password`.

Without a bot token the program runs in **demo mode**. Everything works, all groups and numbers are invented and marked as demo, and nothing is connected to Telegram.

# Going live

## 1. Create the bot with BotFather

1. Open [@BotFather](https://t.me/BotFather) in Telegram and send `/newbot`.
2. Choose a name, for example `TrustMeBro`, and a username that ends in `bot`.
3. BotFather answers with a token like `123456789:AA...`. Whoever has it controls the bot, so never post it anywhere. If it ever leaks, send `/revoke` to BotFather.

## 2. Turn privacy mode off

With privacy mode on, Telegram only shows the bot messages that mention it or reply to it. It could not follow a conversation.

1. Send `/setprivacy` to BotFather and choose your bot.
2. Choose **Disable**.
3. If the bot is already in a group, remove it and add it again. Telegram applies the change only then.

The bot does **not** need to be an administrator. As a normal member it can read and write, and that is all it uses.

## 3. Find your own Telegram ID

Write to [@userinfobot](https://t.me/userinfobot). It answers with a number. TrustMeBro uses it to recognize you as the owner, and nothing else.

## 4. Enter both

In the dashboard open **Settings → Telegram**, enter the token and press **Check and save**. It is checked with Telegram, encrypted and never shown again. Then enter your ID below and press **Save the ID**. You can also write both into the file `.env` before the start.

Then choose **Production** at the top of the same page.

## 5. Add an AI provider

Open **AI Providers → Add provider**. One free provider is enough to begin with. See [ai-providers.md](ai-providers.md).

## 6. Add the bot to a group

Start with a small test group. The bot says hello, tells everybody that it reads messages and uses external AI, then watches quietly for 10 to 15 minutes before it posts anything by itself. It answers right away when somebody talks to it.

To keep strangers from adding your bot to their groups, turn on **Only you may add the bot to groups**.
