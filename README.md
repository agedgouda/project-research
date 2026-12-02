# Research Project

Collects anonymous summaries of online content for market research topics,
sorts them into categories found in the data, and charts the trends. The
first topic, "PM tools too complex", looks for people who find their project
management tool too complicated or have no tool yet. Each summary records its
topic, `source` (e.g. `reddit`, `hackernews`) and `community` (e.g. a
subreddit, or Ask HN).

## Topics

A topic is one research search. The main page lists every topic, and each
topic has its own page with **Trends**, **Summaries**, **Prompts** and
**Settings** tabs. **New topic** opens a fresh page; saving it opens the new
topic's page. A topic's settings are:

- **Keywords:** plain phrases (whole words, any case) or regular expressions
  starting with `re:`. Only items that match one are sent to the AI.
- **Sources:** which of Reddit, Hacker News, Bluesky, GitHub, feeds and food
  inspections it reads, and for Reddit, which subreddits; for feeds, which
  addresses; for inspections, which businesses.
- **Prompts:** the text sent to the AI, on the topic's **Prompts** tab.
  `{topic}` becomes the topic's name.
- **Categories:** see below.
- **On/off:** a topic that is off is not fetched; its summaries stay.

Each source is read once per run, and every item is checked against every
topic that reads that source, so one post can count for several topics. Each
topic keeps its own record of items it has seen.

### Categories come from the data

Every summary gets one main category, up to 3 more that also apply, and a short, general **theme** (e.g. "too many
settings for a small team"). A new topic starts with no categories, so its
summaries are filed under **Other**. After each run, for each topic:

- once at least 20 summaries sit in Other, the AI groups their themes into
  up to 8 categories, which are added automatically;
- after that, when at least 20 new summaries, and 15% or more of those saved
  since the last addition, land in Other, it proposes up to 3 more.

What categories are based on is the topic's **Category rule**, on its Prompts tab.
By default each category names a problem people are having, not a subject or a
feature; another topic can use a different rule.

On its own, the app only ever adds categories. On the topic's Settings tab you can rename one or
edit its description (its history continues under the new name), add your
own, drop one, or merge one into another. Changes apply to summaries saved
from then on; a merge also moves the merged category's existing summaries.
Summaries already in Other are not re-sorted when categories are added.

**Rebuild categories**, also on the Settings tab, starts over: the AI proposes a
fresh set from the saved summaries, which replaces the automatic categories, and
the summaries are re-sorted. Categories you added or edited are kept. It needs at
least 5 summaries. If any step fails, nothing changes.

Each summary has a categories menu. A summary you move yourself stays in those
categories in later rebuilds, as long as they are still in use.

The app only reads, through each source's official API or published feed. It never posts,
votes or replies, and it stores no data that identifies anyone (see Privacy
below).

## Status

The **Status** page shows how every task is going and updates every few seconds
while it is open: the fetch, the AI service, category work, and each feed a topic
should be reading. A task reads **Not run yet** until it runs, so a feed that was
never read shows up. Failures, interrupted runs, a stopped schedule and topics
whose settings read nothing count as problems, shown in red in the header.
Statuses are kept in `task_statuses`; error text is scrubbed like summaries.

## Sources

| Source | Needs | Communities |
|---|---|---|
| Hacker News | nothing (official API, no key) | Ask HN, Show HN, other stories, comments |
| Bluesky | nothing (public API); optionally `BLUESKY_HANDLE` + `BLUESKY_APP_PASSWORD` to sign in | the keyword that found the post |
| GitHub | `GITHUB_TOKEN` (a fine-grained token with no extra permissions) | Issues, Discussions |
| Feeds (RSS, Atom) | nothing; each topic lists https addresses | the feed's host |
| Food inspections | nothing (Montgomery County, MD open data); each topic lists `business name \| street address` | the county |
| Reddit | an approved Reddit app (`REDDIT_CLIENT_ID`, `REDDIT_CLIENT_SECRET`) | the subreddits each topic lists |

Hacker News and Reddit are read as feeds of new items. Bluesky and GitHub
have no feed to follow, so they are searched for each plain keyword of the
topics that read them (`re:` patterns cannot be searched for). GitHub searches
issues and discussions across all public repositories, limited to items
created in the last `settings.github.lookback_days` days. GitHub summaries are
never filed by repository, because a repository's owner is often a person.

Feeds are read whole on each run. Check a site's terms before listing its feed.
Food inspections are summarised only when they found a problem; the owner's
name is never requested. The county's terms ask sites using its data to show
a disclaimer (Section 5); the About page has a paraphrase of it.

Searching broad keywords can return many results, and every result matches a
keyword. `settings.max_classified_per_source` (default 100) caps how many items
one source sends to the AI per run; the rest are left for the next run and
counted as "left for the next run" in the fetch report.

A source runs only when it is set up: Hacker News, Bluesky, feeds and food
inspections when their `enabled` setting is true, GitHub when `GITHUB_TOKEN` is set, Reddit when both
Reddit credentials are set.
The fetch job says in its log which sources it skipped and why, and stops
with an error if none is enabled.

Adding a source: write a client in `src/models/sources/` that returns pages
of items newest first, and add it to `SourceClient` and `Feed` in
`src/models/sources/mod.rs`, and to `SOURCES` in `src/models/topics.rs`. Filtering, summarising, privacy scrubbing and
saving are shared and do not change.

How it works:

1. Every 20 minutes (configurable), a job reads the newest posts and comments
   from every enabled source.
2. Each topic's keywords drop everything unlikely to be relevant to it.
3. Each match is summarised by the chosen AI service (OpenAI, Gemini or Claude) for that topic:
   one of the topic's categories (or `other`, or `not_relevant`), a theme,
   the product it is about, pain points, a market segment, a team size band,
   a 1-10 relevance score and a short summary.
4. Items marked `not_relevant` or scored below `settings.min_relevance`
   (default 4) are dropped. For the rest, only that anonymous summary is saved.
   A summary can be deleted from its page or from the list; its item is not
   summarised again.
5. Every item a topic looks at is recorded by a keyed hash of its id, so no
   item is processed twice for the same topic.
6. Topics whose Other pile has grown get new categories (see above).

## Privacy: no user-identifiable data

This is a market research database. Each row describes a piece of content,
never a person, and there are no contact, follow-up or outreach fields
(no status, notes or reply suggestions). Anything to do with sales leads
belongs in a separate database.

The database has five tables:

| Table | Columns |
|---|---|
| `topics` | `id`, `name`, `enabled`, `sources`, `subreddits`, `keywords`, `created_at`, `updated_at`: research settings only |
| `topic_categories` | `id`, `topic_id`, `key`, `name`, `definition`, `origin` (initial/auto/person), `active`, `created_at`, `updated_at` |
| `summaries` | `id`, `topic_id`, `source`, `community`, `kind` (post/comment), `posted_at` (hour), `category`, `theme`, `current_tool`, `pain_points`, `segment`, `team_size` (band), `relevance`, `summary`, `more_categories` (keys besides the main one), `category_locked` (a person picked the categories), `created_at`, `updated_at` |
| `seen_items` | `id`, `topic_id`, `item_hash`, `outcome`, `created_at`, `updated_at` |
| `prompts` | `id`, `topic_id`, `key`, `body`, `created_at`, `updated_at`: edited prompt text only, no content |

There is no column linking `summaries` and `seen_items`.

The app stores nothing that can identify or lead back to a person on any source:

- **Never stored:** usernames, author profiles or history, post titles or
  text, links, or source ids. Authors are not even held in memory past the
  check for deleted posts and bots.
- **Item ids** are kept only as an HMAC-SHA256 hash keyed with
  `ID_HASH_KEY`, enough to de-duplicate but not to find the post.
- **Post times** are rounded down to the hour.
- **Team size** is stored only as a band (`solo`, `2-10`, `11-50`, `51+`,
  `unknown`), never as an exact number.
- **Saved text** (summary, pain points, tool) comes from
  the classifier, which is told never to include names, handles, companies,
  locations, contact details, links or quotes. It is then scrubbed in code
  for emails, links, `u/` and `@` handles and phone numbers.
- **Logs** contain no usernames or ids.
- **Post text** is sent to the chosen AI service (OpenAI, Gemini or Claude) to be classified, and is then
  discarded.

The trade-off: a summary cannot be opened on its source from the app. It is an
anonymous record of a need, which is what the trends are built on.

Built with [Loco](https://loco.rs) (Rust: axum, tokio, Sea-ORM on SQLite via
sqlx, reqwest) and a Vue 3 + Vite frontend that the Rust server serves as
static files.

---

## Setup

Requirements: Rust (stable), Node.js 20+, and `sea-orm-cli` only if you want
to regenerate entities (`cargo install sea-orm-cli`).

```sh
cd frontend && npm install && cd ..
cp .env.example .env    # fill in the values; .env is git-ignored
```

The app reads its settings from environment variables. It does not load
`.env` by itself, so export the file into your shell first:

```sh
set -a; source .env; set +a
```

### Register a Reddit app (optional)

Skip this to run with Hacker News only.

1. Sign in to Reddit with the account the app should use, and open
   <https://www.reddit.com/prefs/apps>.
2. Click **create another app…** (or **create app**).
3. Name: e.g. `project-research`. Type: **script**.
   Redirect URI: `http://localhost:8080` (required by the form, not used).
4. Click **create app**. The string under the app name is the **client ID**;
   the **secret** is shown next to "secret".
5. Set `REDDIT_CLIENT_ID` and `REDDIT_CLIENT_SECRET`.
6. Set `REDDIT_USER_AGENT` in the format Reddit asks for, e.g.
   `server:project-research:v0.1.0 (by /u/your_username)`. Reddit throttles
   or blocks generic user agents.
7. Optional: set `REDDIT_USERNAME` and `REDDIT_PASSWORD` (the account that owns
   the app) to use the script-app password grant. Without them the app uses
   application-only OAuth, which is enough for reading public subreddits.
8. Review Reddit's [Data API terms](https://redditinc.com/policies/data-api-terms)
   and [API wiki](https://support.reddithelp.com/hc/en-us/articles/16160319875092-Reddit-Data-API-Wiki).
   The app stays within the limit of 100 requests per minute: it spaces requests
   out and waits when the `X-Ratelimit-*` headers say the budget is low.

### Environment variables

| Variable | Required | What it is |
|---|---|---|
| `REDDIT_CLIENT_ID` | no | Reddit script app client ID. Reddit is read only when this and the secret are set |
| `REDDIT_CLIENT_SECRET` | no | Reddit script app secret |
| `REDDIT_USER_AGENT` | no | Descriptive user agent for Reddit, see above |
| `REDDIT_USERNAME`, `REDDIT_PASSWORD` | no | Use the password grant instead of app-only OAuth |
| `GITHUB_TOKEN` | no | GitHub token; GitHub is read only when set. Needs no permissions beyond public read |
| `BLUESKY_HANDLE`, `BLUESKY_APP_PASSWORD` | no | Sign in to Bluesky with an app password instead of the public API |
| `AI_PROVIDER` | no | `openai` (default), `gemini` or `anthropic` |
| `OPENAI_API_KEY` | if chosen | OpenAI API key |
| `OPENAI_MODEL` | no | Defaults to `gpt-5.2` |
| `GEMINI_API_KEY` | if chosen | Gemini API key. Use a paid account: Google may use content sent on its free tier |
| `GEMINI_MODEL` | no | Defaults to `gemini-3.8-flash`. Needs Gemini 3 or later |
| `ANTHROPIC_API_KEY` | if chosen | Claude API key |
| `ANTHROPIC_MODEL` | no | Defaults to `claude-haiku-5-5` |
| `APP_LOGIN_PASSWORD` | yes | Password for the web pages. Empty means nobody can sign in |
| `APP_API_KEY` | yes | Bearer key for `/api/complaints`. Empty means every API request is refused |
| `SESSION_SECRET` | prod | Signs the session cookie. Generate with `openssl rand -base64 64` |
| `ID_HASH_KEY` | prod | Key for hashing source item ids. Generate with `openssl rand -base64 48`. Changing it makes already-seen items get processed once more |
| `CORS_ALLOWED_ORIGINS` | no | Comma-separated origins allowed to call the API from a browser, e.g. `https://app.example.com,https://admin.example.com`. Empty allows none |
| `FETCH_INTERVAL_MINUTES` | no | Minutes between fetch runs, default `20`. Use a divisor of 60 (5, 10, 15, 20, 30) |
| `DATABASE_URL` | prod | e.g. `sqlite:///var/lib/project-research/research.sqlite?mode=rwc` |
| `HOST` | prod | Public base URL, e.g. `https://research-project.kidevelopment.com` |
| `PORT`, `BINDING` | no | Default `5150`, and `localhost` (dev) / `0.0.0.0` (prod) |
| `LOG_LEVEL` | no | `debug` (dev) / `info` (prod) |

In development every variable is optional, so the server boots without them;
the fetch job reports which credentials are missing. In production
(`LOCO_ENV=production`) the server refuses to start if a required one is unset.

Each topic's prompts (the instructions, the message sent with each item, the
category rule, and the description of each output field) are edited on the **Prompts** tab.
The built-in text is the default and works for any topic; a saved edit is
stored in `prompts` for that topic and used from the next fetch on, and
**Reset to default** removes it. The privacy rules
are part of the editable instructions; whatever they say, saved text is still
scrubbed for emails, links, handles and phone numbers.

Keywords and subreddits are set per topic on its **Settings** tab. Which
sources are switched on, pages to read per run and other non-secret settings
live under `settings:` in `config/development.yaml` and
`config/production.yaml`.

---

## Run in development

Two terminals, both with the environment exported.

```sh
# 1. Backend on http://localhost:5150, plus the scheduler that runs the fetch job
cargo loco start --all
```

```sh
# 2. Frontend with hot reload on http://localhost:5173
cd frontend && npm run dev
```

Open <http://localhost:5173> and sign in with `APP_LOGIN_PASSWORD`. Vite
proxies `/auth`, `/internal`, `/api` and `/_health` to the backend.

Run the fetch job immediately, any of these ways:

- the **Fetch now** button in the page header;
- `cargo loco task fetch_summaries` (runs once and prints a report);
- `cargo loco scheduler --name fetch_summaries`.

`cargo loco start` alone runs only the web server. Use `--all` to include the
scheduler, or run `cargo loco scheduler` as a separate process.

Other useful commands:

```sh
cargo loco routes            # every route
cargo loco scheduler --list  # the fetch schedule
cargo loco doctor            # config and database check
```

### Tests

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

The tests need no credentials. Any secret a test needs (API key, login
password) is generated when the test runs. The request tests start a local
HTTP server, so they need permission to bind a local port.

---

## Build for production

```sh
cd frontend && npm ci && npm run build && cd ..   # writes frontend/dist
cargo build --release
```

Deploy `target/release/project_research-cli`, the `config/` folder and
`frontend/dist/` together, keeping the same layout. From that folder:

```sh
LOCO_ENV=production ./project_research-cli start --all
```

`--all` runs the web server, the background worker for the **Fetch now**
button, and the scheduler, all in one process. Run exactly one instance, or the
fetch job runs once per instance. Migrations run on boot
(`DB_AUTO_MIGRATE=false` turns that off).

Put it behind HTTPS (the session cookie is `Secure` in production).

Health checks: `GET /_health` (checks the database) and `GET /_ping`.
Logs are JSON lines in production (`tracing`).

---

## Deploy on Laravel Forge

The app is built on GitHub, not on the server, so the server never compiles
anything. The flow:

1. You push to `main`.
2. GitHub Actions (`.github/workflows/release.yml`) runs the tests, builds the
   server and the frontend, and publishes them as a GitHub Release
   (`project-research.tar.gz`).
3. It then calls Forge's deployment trigger URL.
4. Forge's deploy script downloads that release, unpacks it into the site's
   `current` folder, and restarts the app.

Supervisor keeps the app running, and Nginx forwards the domain to it. Nothing
needs to be installed on the server: no Rust, and Node.js is not used.

The binary is built on Ubuntu 22.04, so it runs on Ubuntu 22.04 or newer.

The examples below use the site `research-project.kidevelopment.com`. Replace
it if yours differs.

### 1. GitHub access token (private repositories only)

A public repository needs no token. For a private one, create a fine-grained
token (your profile picture → Settings → Developer settings → Fine-grained
tokens) limited to this repository, with **Contents: Read-only** only. Then,
on the server as `forge`:

```sh
mkdir -p ~/.config/project-research
printf '%s' 'PASTE_TOKEN_HERE' > ~/.config/project-research/github-token
chmod 600 ~/.config/project-research/github-token
```

### 2. Create the site

1. Create the site in Forge with the repository installed. Leave Composer
   unticked; nothing in the checkout is built or served.
2. Turn **Quick Deploy** off. GitHub starts the deploy once the build is
   ready.
3. Add an SSL certificate (Let's Encrypt). Production needs HTTPS because the
   session cookie is only sent over HTTPS.

### 3. Environment

Open the site's **Environment** tab. Forge saves it as `.env` in the site
folder. Fill in every value (generate each secret with
`openssl rand -base64 48`). Quote any value containing spaces:

```sh
LOCO_ENV=production
HOST=https://research-project.kidevelopment.com
BINDING=127.0.0.1
PORT=5150
DATABASE_URL=sqlite:///home/forge/project-research-data/research.sqlite?mode=rwc

SESSION_SECRET=
ID_HASH_KEY=
APP_LOGIN_PASSWORD=
APP_API_KEY=

REDDIT_CLIENT_ID=
REDDIT_CLIENT_SECRET=
REDDIT_USER_AGENT="server:project-research:v0.1.0 (by /u/your_username)"
GITHUB_TOKEN=
BLUESKY_HANDLE=
BLUESKY_APP_PASSWORD=
AI_PROVIDER=openai
OPENAI_API_KEY=
GEMINI_API_KEY=
ANTHROPIC_API_KEY=

CORS_ALLOWED_ORIGINS=
FETCH_INTERVAL_MINUTES=20
```

Create the database folder once, outside the site so deploys never touch it:

```sh
mkdir -p ~/project-research-data
```

### 4. Deploy script

Replace the site's **Deploy Script** with:

```sh
set -e
REPO="agedgouda/project-research"
TOKEN="$(cat "$HOME/.config/project-research/github-token" 2>/dev/null || true)"
AUTH=()
[ -n "$TOKEN" ] && AUTH=(-H "Authorization: Bearer $TOKEN")

cd "$FORGE_SITE_PATH"
git pull origin "$FORGE_SITE_BRANCH"

# Find the newest build on GitHub
ASSET_URL=$(curl -fsSL "${AUTH[@]}" -H "Accept: application/vnd.github+json" \
  "https://api.github.com/repos/$REPO/releases/latest" \
  | python3 -c 'import sys, json; r = json.load(sys.stdin); print(next(a["url"] for a in r["assets"] if a["name"].endswith(".tar.gz")))')

# Unpack it straight into the site folder
curl -fsSL "${AUTH[@]}" -H "Accept: application/octet-stream" "$ASSET_URL" \
  | tar -xz -C "$FORGE_SITE_PATH" --strip-components=1
echo "Deploying $(cat REVISION)"

# Restart the app (supervisor starts it again; migrations run on start)
pkill -f "project_research-cli start" || true
```

Click **Deploy Now** once, then check the app arrived:

```sh
ls ~/research-project.kidevelopment.com/current/project_research-cli
```

### 5. Keep the app running (supervisor)

On the server as `forge`, create the supervisor program (asks for the sudo
password):

```sh
sudo tee /etc/supervisor/conf.d/project-research.conf > /dev/null <<'CONF'
[program:project-research]
command=bash -c 'set -a; source /home/forge/research-project.kidevelopment.com/.env; set +a; exec ./project_research-cli start --all'
directory=/home/forge/research-project.kidevelopment.com/current
user=forge
autostart=true
autorestart=true
startsecs=5
stopwaitsecs=15
stdout_logfile=/home/forge/project-research.log
redirect_stderr=true
CONF
```

Load and start it:

```sh
sudo supervisorctl reread && sudo supervisorctl update
sudo supervisorctl status project-research
```

It should say `RUNNING`. Then check the app answers:

```sh
curl http://127.0.0.1:5150/_health
```

`start --all` runs the web server, the "Fetch now" worker and the fetch
schedule in one process. Run only one, or the fetch job runs twice. The log
is `/home/forge/project-research.log`.

### 6. Nginx

Forge puts the site's `location /` block in
`/etc/nginx/forge-conf/<site-id>/site.conf`, which Forge rewrites. So instead
of editing that, replace the site's main Nginx file
(`/etc/nginx/sites-available/research-project.kidevelopment.com`, or the Nginx
editor in Forge). Keep the numbers from your own file: the site id (`3525350`
here) and the two certificate paths.

```nginx
# FORGE CONFIG (DO NOT REMOVE!)
include forge-conf/3525350/before/*;
include forge-conf/3525350/research-project.kidevelopment.com/before/*;

server {
    http2 on;
    listen 443 ssl;
    listen [::]:443 ssl;
    server_name research-project.kidevelopment.com;
    server_tokens off;
    root /home/forge/research-project.kidevelopment.com/current/public;

    # FORGE SSL (DO NOT REMOVE!)
    ssl_certificate /etc/nginx/ssl/domains/2401096/4001223/server.crt;
    ssl_certificate_key /etc/nginx/ssl/domains/2401096/4001223/server.key;

    ssl_protocols TLSv1.2 TLSv1.3;
    ssl_ciphers ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-AES256-GCM-SHA384:ECDHE-RSA-AES256-GCM-SHA384:ECDHE-ECDSA-CHACHA20-POLY1305:ECDHE-RSA-CHACHA20-POLY1305:DHE-RSA-AES128-GCM-SHA256:DHE-RSA-AES256-GCM-SHA384;
    ssl_prefer_server_ciphers off;
    ssl_dhparam /etc/nginx/dhparams.pem;

    add_header X-Frame-Options "SAMEORIGIN";
    add_header X-XSS-Protection "1; mode=block";
    add_header X-Content-Type-Options "nosniff";

    charset utf-8;

    # FORGE CONFIG (DO NOT REMOVE!)
    include forge-conf/3525350/server/*;

    location / {
        proxy_pass http://127.0.0.1:5150;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_read_timeout 60s;
    }

    access_log off;
    error_log /var/log/nginx/3525350-error.log error;
}

# FORGE CONFIG (DO NOT REMOVE!)
include forge-conf/3525350/after/*;
include forge-conf/3525350/research-project.kidevelopment.com/after/*;
```

Test and reload:

```sh
sudo nginx -t && sudo systemctl reload nginx
curl https://research-project.kidevelopment.com/_health
```

It should print `{"ok":true}`.

### 7. Connect GitHub to Forge

1. In Forge, copy the site's **Deployment Trigger URL**. Treat it like a
   password: anyone with it can start a deploy.
2. In GitHub, open the repository's **Settings → Secrets and variables →
   Actions** and add a secret named `FORGE_DEPLOY_URL` with that URL.

From then on, every push to `main` builds, publishes and deploys.

### Backups

Forge's database backups cover MySQL and Postgres, not SQLite. Install the
SQLite command line tool (`sudo apt install sqlite3`) and add a daily job
under **Server → Scheduler**, run as `forge`:

```sh
sqlite3 /home/forge/project-research-data/research.sqlite ".backup '/home/forge/project-research-data/research-$(date +\%a).sqlite'"
```

This keeps a rolling week of copies on the server. Copy them off the server
too if the data matters.

---

## Public API

For an external app. Read-only.

**Authentication:** every request needs `Authorization: Bearer <APP_API_KEY>`.
A missing or wrong key returns `401`.

**CORS:** browsers may call it only from origins listed in
`CORS_ALLOWED_ORIGINS`. Server-to-server calls are not affected.

### `GET /api/complaints`

Lists summaries, newest first (by post time).

| Query param | Type | Meaning |
|---|---|---|
| `topic_id` | integer | Only this topic |
| `min_relevance` | integer 1-10 | Relevance at least this |
| `category` | string | Only summaries in this category (main or not): a key of the topic, or `other` |
| `source` | string | Only this source, e.g. `reddit` |
| `tool` | string | Only summaries naming this tool (whole name, any case) |
| `community` | string | Exact community name, e.g. the subreddit `agency` |
| `since` | ISO date or RFC 3339 timestamp | Posted at or after this, e.g. `2026-11-01` or `2026-11-01T09:00:00Z` |
| `limit` | integer | Page size, default 50, max 200 |
| `offset` | integer | Rows to skip, default 0 |

An invalid value returns `400`.

```sh
curl -H "Authorization: Bearer $APP_API_KEY" \
  "https://research-project.kidevelopment.com/api/complaints?min_relevance=7&since=2026-11-01&limit=20"
```

```json
{
  "items": [
    {
      "id": 42,
      "topic_id": 1,
      "source": "reddit",
      "community": "agency",
      "kind": "post",
      "posted_at": "2026-11-26T14:00:00+00:00",
      "created_at": "2026-11-26T14:20:02+00:00",
      "category": "too_complex",
      "categories": ["too_complex", "low_adoption"],
      "theme": "too many views for a small team",
      "current_tool": "ClickUp",
      "pain_points": ["too many views and settings", "team won't adopt it"],
      "segment": "agency",
      "team_size": "2-10",
      "relevance": 9,
      "summary": "…"
    }
  ],
  "total": 1,
  "limit": 20,
  "offset": 0
}
```

`posted_at` is when the post or comment was made, rounded down to the hour;
`created_at` is when this app saved the summary. `current_tool` may be
`null`. `category` is the main category; `categories` lists all of them, the main
one first. No field identifies anyone: there is no username, link, source id,
title or post text.

### `GET /api/complaints/{id}`

One summary, with the same fields as a list item. `404` if there is no such summary.

### Other endpoints

| Endpoint | Auth | Purpose |
|---|---|---|
| `GET /_health`, `GET /_ping` | none | Health checks |
| `POST /auth/login`, `POST /auth/logout`, `GET /auth/me` | session | Web sign-in |
| `/internal/*` | session | The web pages' own API; not a stable interface |

---

## Project layout

```
src/models/fetch_run.rs      one fetch pass: list → keyword filter → classify → save
src/models/sources/mod.rs    the shared item format and the list of sources
src/models/sources/reddit.rs Reddit API client (OAuth, rate limiting)
src/models/sources/hackernews.rs Hacker News API client
src/models/sources/bluesky.rs Bluesky search client
src/models/sources/github.rs GitHub issue and discussion search client
src/models/sources/feeds.rs  RSS and Atom feeds
src/models/sources/inspections.rs county food inspections
src/models/ai.rs             the AI services: OpenAI, Gemini, Claude
src/models/classifier.rs     classification with structured JSON output
src/models/prompts.rs        default prompt text and saved edits, per topic
src/models/topics.rs         topics: keywords, sources, subreddits
src/models/topic_categories.rs categories, and adding them from themes
src/models/rebuild.rs        replacing a topic's categories and re-sorting its summaries
src/models/keywords.rs       keyword pre-filter
src/models/summaries.rs      summaries: filters, finders, trends
src/models/seen_items.rs     dedupe: a keyed hash of every item ever looked at
src/models/privacy.rs        id hashing, time rounding, scrubbing of saved text
src/models/task_statuses.rs  how each background task last went
src/models/app_status.rs     what the Status page shows
src/models/settings.rs       typed `settings:` config
src/controllers/complaints.rs public API
src/controllers/summaries.rs internal API for the web pages, trends, "Fetch now"
src/controllers/prompts.rs   internal API for the Prompts tab
src/controllers/topics.rs    internal API for topic pages and settings
src/controllers/session.rs   sign-in
src/tasks/fetch_summaries.rs `cargo loco task fetch_summaries`
src/workers/fetch_summaries.rs background job for the "Fetch now" button
src/workers/rebuild_categories.rs background job for the "Rebuild categories" button
frontend/                    Vue 3 + Vite app
config/*.yaml                settings per environment
```
