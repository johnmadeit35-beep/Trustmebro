# AI providers

Any service with an OpenAI-compatible API works. The bot tries the providers from top to bottom and moves on when one is busy, has reached its limit or fails. When none is left it uses its built-in lines, so people who talk to it still get an answer.

## Free options

The facts below were checked on 30 December 2026. Free plans change often. The dashboard shows what a provider really answers.

| Provider | Free | Good to know |
|---|---|---|
| Google Gemini | several Flash models | Google shows the limits only in your AI Studio account. On the free tier it uses prompts and answers to improve its products, and people may read them. |
| Groq | 10 requests a minute, 100 a day per model, 200K tokens a day | The fastest. Also turns voice messages into text. |
| OpenRouter | models whose name ends in `:free`, 20 a minute, 50 a day | 1,000 a day after buying 10 credits once. |
| Mistral | a free plan for experiments | Limits are shown in your account. |
| Inferway | 1.5M tokens a day on `qwen/qwen4-35b-a3b-uncensored` | The regular `qwen/qwen4-35b-a3b` is paid. |
| Ollama, LM Studio | everything | Runs on your own PC. Nothing leaves it. |

Not usable any more: the Tenor API (closed 30 June 2026) and the free tier of Cerebras (ended 21 July 2026).

## Add one

1. **AI Providers → Add provider**, choose it, follow the link to get a key, paste the key.
2. **Look for models** asks the provider what it offers. Then **Test** sends one small question.
3. **Models and limits** decides which model does what: main, fast, vision, audio, embedding, backup, local. *Automatic* picks a fitting free one.

## Free only means free only

**Free models only** is on from the start. A model that is not on the provider's free list is never called, not even as a backup, and the bot never switches to a paid model by itself. For a provider of your own you write the free list yourself in its settings.

On top of that there are limits per minute and per day for each provider, and a budget of requests per day for each group. When a provider says "too many requests", the bot waits as long as it was told to.

## Local AI with an RTX 5060 Ti (16 GB)

1. Install [Ollama](https://ollama.com/download).
2. Fetch a model that fits into 16 GB of video memory, for example one with 12 to 14 billion parameters in 4-bit form: `ollama pull <model>`.
3. In the dashboard: **Add provider → Ollama (this PC) → Look for models**.
4. Choose it as **Main model** for complete privacy, or as **Local model** to use it only when nothing else works.

LM Studio works the same way after you start its local server.

## What is sent

Only the last few messages that matter for one answer, names as they appear in the group, and memories that may be used. Never your token, keys, settings or other groups. Pictures, stickers, GIFs, videos and voice messages are only sent if you allow each kind under **What may leave this computer**. The bot tells every group in its first message that it uses external AI.
