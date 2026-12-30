# Running it

## Backup and restore

A backup is made once a day and before every update. The seven newest are kept in `data/backups`. Each holds the databases **and** the key that unlocks your saved credentials, so treat the folder like a password.

- In the dashboard: **Settings → Backups**. *Restore* restarts the program by itself.
- In a console: `TrustMeBro backup`, `TrustMeBro backups`, and with the program stopped `TrustMeBro restore 20261230-101500`.

Restoring first saves the current state, so a wrong choice can be undone. Media files are not part of a backup. To move everything to another computer, stop the program and copy the whole `data` folder.

## Docker

Needs Docker with Compose.

```bash
cp .env.example .env        # fill in what you have
docker compose up -d --build
docker compose logs         # shows the code for choosing the first password
```

The dashboard is then at <http://localhost:3000> on that machine only. Data lives in the volume `data`. The container runs without root, with a read-only system and without extra rights.

To open it to the internet, put a reverse proxy with HTTPS in front, set `TMB_ALLOWED_HOSTS=your.domain`, and let the proxy send `X-Forwarded-Proto: https` and the visitor's address as `X-Real-IP`. Then set `TMB_BEHIND_PROXY=1`, so that somebody guessing passwords only locks out themselves. Never set it without such a proxy: visitors could then invent their address.

Backup in Docker: `docker compose exec trustmebro TrustMeBro backup`.

## Railway

[Railway](https://railway.com) builds the `Dockerfile` by itself. The bot needs one service with these settings:

| Setting | Value |
|---|---|
| Source | your GitHub repository, branch `main` |
| Volume | mounted at `/data`. Without it everything is forgotten at each update |
| Health check | `/health` |
| Public domain | generated, port 3000 |
| Replicas | 1. Two would fight over the bot token |

Enter these under **Variables**. Keys belong there and never into the repository:

```text
TELEGRAM_BOT_TOKEN, TELEGRAM_OWNER_ID, and the key of your AI provider
PORT=3000
TMB_ALLOWED_HOSTS=${{RAILWAY_PUBLIC_DOMAIN}},healthcheck.railway.app
TMB_BEHIND_PROXY=1
RAILWAY_RUN_UID=0
TMB_MODE=production
TMB_SETUP_CODE=something long that only you know
```

Then open the domain, enter the setup code and choose the password. After that you can delete `TMB_SETUP_CODE`. `RAILWAY_RUN_UID=0` is needed because Railway's volumes belong to root. The container hands the folder over and then runs the bot without root rights.

A new account starts with a 30-day trial. When it ends, the bot stops until you choose the Free plan (or a paid one) under **Plans** and redeploy. Free includes $5 of usage a month, and the bot needs roughly $1 to $2 of it. It never sleeps there, because it asks Telegram for news all the time.

Once Railway's GitHub app may see the repository (service → **Settings → Source**), every push to `main` builds and starts the new version. Without it, choose **Deploy latest commit** by hand. The free plan has a 500 MB volume, so set **Settings → Space for media** to about 300 MB.

## Linux server

```bash
sudo apt install build-essential ffmpeg          # plus Rust, Node.js 22+ and yt-dlp
npm --prefix web ci && npm --prefix web run build
cargo build --release --locked -p trustmebro
sudo useradd --system trustmebro
sudo install -D target/release/TrustMeBro /opt/trustmebro/TrustMeBro
sudo install -m 600 -o trustmebro .env /opt/trustmebro/.env
sudo cp deploy/trustmebro.service /etc/systemd/system/
sudo systemctl enable --now trustmebro
journalctl -u trustmebro                          # shows the code for the first password
```

Open the dashboard through a tunnel: `ssh -L 3000:localhost:3000 you@server`.

One token can only be used by one running program. Stop the bot on your PC before you start it on a server.

## Troubleshooting

`TrustMeBro check --online` tests the folder, the helpers, the databases, Telegram and every provider.

| Problem | Reason and solution |
|---|---|
| It only reacts when it is mentioned | Privacy mode is on. Turn it off in BotFather, then remove the bot from the group and add it again. |
| "another program is using the same bot token" | A second copy runs somewhere. Stop it, or get a new token with `/revoke`. |
| It says nothing in a new group | It watches for 10 to 15 minutes first. Mention it to get an answer right away. |
| It never posts | See **Groups**: the reason is next to the next post, for example quiet hours, paused, silent mode, or no approved content. |
| "This group does not allow the bot to send…" | The group's permissions forbid it. An administrator can change them. |
| Answers are dull or always similar | No provider works. See the state on **AI Providers**. |
| "Free-only mode is on" | The chosen model costs money. Choose a free one. |
| Videos are not converted, links cannot be imported | FFmpeg or yt-dlp is missing. Run `setup.bat`, or `TrustMeBro tools`. |
| A link import fails although yt-dlp is there | The website changed or wants a login. Run `update.bat`, which also updates yt-dlp. |
| Port 3000 is used | Set `TMB_PORT=3001` in `.env`. |
| The page says "This address is not allowed" | Add the name you use to `TMB_ALLOWED_HOSTS`. |
| "This computer has less than … MB of free space left" | The disk or the hosting volume is almost full. Clean up under **Media Library → Storage**. |
| Few items arrive from Wikimedia Commons | It limits programs without a contact address. Put an email or web address into `TMB_CONTACT` in `.env`. It is sent to Wikimedia only. |
| Password forgotten | Stop the program, then `TrustMeBro reset-password`. |

Logs are in `data/logs`, one file per day. They contain no messages and no credentials.
