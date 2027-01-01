# Memory and privacy

## What is kept

| | Kept | For how long |
|---|---|---|
| Group messages | the recent ones, only in the program's own `data` folder, to understand the conversation | you choose, a few days by default |
| Logs and activity | what the bot did and why, **never** what people wrote | 14 days of log files |
| Group memories | inside jokes and facts about the group | until they expire, weaker ones sooner |
| Personal preferences | only what a member agreed to | until that member says otherwise |

There is no ranking, no psychological profile and no archive of what somebody wrote.

Passwords, keys, phone numbers, addresses and similar things are recognized and never become a memory. A phrase the group keeps repeating becomes an inside joke only after you approve it.

## What members can say

Nobody needs a command. These work in normal words, whenever somebody is talking to the bot:

| They say | It does |
|---|---|
| "leave me alone" | never starts a conversation with that person again |
| "you can talk to me again" | takes it back |
| "dont roast me", "you can roast me again" | stops or allows roasts |
| "remember that i like horror games" | keeps this one thing |
| "you can remember things about me" | allows personal memories |
| "dont remember anything about me" | deletes them and never keeps new ones |
| "forget me" | deletes everything about that person |
| "what do you remember about me" | says it |

These answers never go to an AI model, and they also work while the bot is paused.

In **Memory Explorer → Members** you can make the bot *more* careful with somebody. Only that person can allow more again.

## Pictures, videos and voices

- **Pictures, GIFs, videos, stickers, songs** are only downloaded and looked at when he is about to answer: somebody showed it to him, asked about it, or he decided to react.
- **Voice messages to the whole group** are listened to, because nobody knows before whether he was called. Voice messages that answer somebody else are not, and neither are those of people who told him to leave them alone.
- The file goes to the AI service for eyes or ears and is deleted right after. What he saw or heard is kept as a short note in the chat's working memory, like a typed message, and expires with it. It never appears in the log.
- The eyes are told not to say who a person is and nothing about their body.
- The same file is not sent twice within six hours, but one chat never learns from the files of another.

## Private chats

He talks privately with you and with people from your groups. Strangers get one hint a day. A private chat is separate from every group: nothing from it is used there, and the dashboard shows neither the chat nor what it was about. "forget everything about me" works there too.

## Settings that matter

- **What may leave this computer** (AI Providers): pictures, stickers, GIFs, videos and voices, each on its own.
- **Memory** (Groups): turn it off for a whole group.
- **Only you may add the bot to groups** (Settings).
- **Clean up** (Memory Explorer): deletes by group, kind or age.
- A local model keeps every message on your PC, see [ai-providers.md](ai-providers.md#local-ai-with-an-rtx-5060-ti-16-gb).

## How the program is protected

- The dashboard answers only on this computer unless you change `TMB_HOST`. There is no registration, one owner password (Argon2id), and growing waiting times after wrong ones.
- Tokens and keys are encrypted (`data/secret.key` unlocks them), never sent to the browser and cut out of every log line.
- Every change needs a signed-in browser, a form token and the right website. Anything that cannot be undone also needs your confirmation.
- Chat text is treated as untrusted. A model can only choose from a fixed list of actions. It cannot run commands, change settings or see credentials.
- Downloads cannot reach your local network, are limited in size, and are checked by content, not by file name.
