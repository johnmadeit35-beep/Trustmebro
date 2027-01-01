# TrustMeBro HQ

`Ctrl K` opens a search that jumps to every page and action.

| Page | What it is for |
|---|---|
| Overview | State, next post, today's numbers, quick controls |
| Live Activity | Every decision and delivery the moment it happens |
| Groups | One set of rules per group: replies, content, timing, limits, permissions |
| AI Brain | The defaults for all groups, with a live preview of the effect |
| Personality | Ready-made characters, moods, rare events, import and export |
| Brain Simulator | Talk to the bot without Telegram |
| Group Intelligence | What it learned about a group as a whole |
| Memory Explorer | Everything it remembers, to correct, approve or delete |
| Sticker Studio | Stickers, packs, and which feeling each one fits |
| Media Library | Videos, pictures and jokes, with approval |
| Content Sources | Where new things come from |
| Automation Builder | Your own rules |
| Scheduling | Calendar, queue and timing |
| Analytics, System Logs | What really happened |
| AI Providers | Keys, models, limits, comparison |
| Settings, Appearance, Security | Telegram, backups, themes, password, signed-in browsers |

A group starts with the defaults from **AI Brain** and stores only what you change for it. **Copy settings** moves them to other groups.

## Importing stickers

Open **Sticker Studio → Add stickers**.

- **Files:** PNG, WEBP or JPG become normal stickers. TGS and WEBM stay animated. Video files are converted if FFmpeg is there.
- **A pack link** such as `https://t.me/addstickers/NAME`: needs a bot token, because Telegram delivers the files.

Then give each sticker an emoji and a few feelings, or open **Moments** and drag stickers to situations like *laughing* or *suspicious*. The bot picks by feeling, avoids the ones it used recently, and learns which ones get reactions.

## Importing content

- **Upload** in the Media Library takes videos, pictures and GIFs. Videos are converted so that Telegram plays them directly in the chat.
- **Import a link** takes public TikTok or Instagram joke reels, one per line. You confirm that you may use them. Posts that need a login are not supported on purpose. The auto reel sender posts those real clips, waits until the chat is quiet, and skips animal films and vintage cuts.
- **Write a joke** adds your own.
- **Content Sources** find new things by themselves. Each source shows its true state: working, blocked, or in need of a key.

New things wait for your approval unless you let a source approve by itself. Duplicates are recognized even when they were cropped or compressed again.

## Automation rules

A rule reads like a sentence: **when** something happens, **if** it fits, **then** do this, **otherwise** do that.

- *When:* a phrase or word, a mention, a reply to the bot, a quiet group, a time of day, media, a mood change, a reaction.
- *If:* topic, mood, text, calm or busy chat, posts today.
- *Then:* send a sticker, a meme or a joke, write a reply, change the mood, wait, skip the next post, remain silent.

Rules run from top to bottom, and *remain silent* stops everything below it. Each has a probability, a pause, days, hours and groups. **Test** shows what would happen without sending anything. Rules can never get around quiet hours, permissions, serious conversations or a member's wishes.

## Brain Simulator

It runs the same engine as the live bot, with invented people, its own clock and its own database. It holds no connection to Telegram, so nothing you do there can reach a real group.

- Write as any member, add pictures and stickers, change the time, or press **Bot's turn**.
- **Decision** shows why it spoke or stayed silent, how sure it was, what it remembered, and what each step took.
- **Personality** changes sliders for this conversation only. **Apply to live** shows the differences first and asks.
- Rate a reply and the simulator suggests settings. Nothing changes until you accept.
- **Run a scenario** plays up to 1,000 messages and reports style, safety, repetition and cooldowns.
- **Model battle** lets models answer the same cases. You judge without seeing the names.

The *Scripted* model needs no provider and costs nothing.

## Appearance

Six themes, accent color, background, text size, density, motion, sidebar and chart colors. **Mascot** replaces the frog with your own picture. Everything is stored with the bot, so every browser looks the same.
