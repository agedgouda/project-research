# ProjectHQ Lead Finder

Finds Reddit posts and comments where people say their project management
tool is too complicated, or that they have no tool yet and need one. It is
aimed at independent PMs and PMs at small companies and agencies.

The app only reads Reddit. It never posts, votes or replies, and it stores no
data that identifies anyone (see Privacy below).

How it works:

1. Every 20 minutes (configurable), a job reads the newest posts and comments
   in the configured subreddits through the official Reddit API.
2. A keyword pre-filter drops everything unlikely to be a lead.
3. Each item that matches is classified by Claude (`claude-haiku-5-5`) into
   `too_complex`, `no_tool` or `not_relevant`, with pain points, current tool,
   work type, team size, a 1-10 fit score, a summary and a suggested reply
   angle.
4. For leads that are not `not_relevant`, only that anonymous summary is saved.
5. Every item the job looks at is recorded by a keyed hash of its id, so no
   item is processed twice.

## Privacy: no user-identifiable data

The app stores nothing that can identify or lead back to a Reddit user:

- **Never stored:** usernames, author profiles or history, post titles or
  text, links, or Reddit ids.
- **Item ids** are kept only as an HMAC-SHA256 hash keyed with
  `ID_HASH_KEY`, enough to de-duplicate but not to find the post.
- **Post times** are rounded down to the hour.
- **Saved text** (summary, pain points, angle, tool, team size) comes from
  the classifier, which is told never to include names, handles, companies,
  locations, contact details, links or quotes. It is then scrubbed in code
  for emails, links, `u/` and `@` handles and phone numbers.
- **Logs** contain no usernames or ids.
- **Post text** is sent to the Claude API to be classified, and is then
  discarded.

The trade-off: a lead cannot be opened on Reddit from the app. It is an
anonymous record of a need, which is what the reports are built on.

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

### Register a Reddit app

1. Sign in to Reddit with the account the app should use, and open
   <https://www.reddit.com/prefs/apps>.
2. Click **create another app…** (or **create app**).
3. Name: e.g. `projecthq-lead-finder`. Type: **script**.
   Redirect URI: `http://localhost:8080` (required by the form, not used).
4. Click **create app**. The string under the app name is the **client ID**;
   the **secret** is shown next to "secret".
5. Set `REDDIT_CLIENT_ID` and `REDDIT_CLIENT_SECRET`.
6. Set `REDDIT_USER_AGENT` in the format Reddit asks for, e.g.
   `server:projecthq-lead-finder:v0.1.0 (by /u/your_username)`. Reddit throttles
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
| `REDDIT_CLIENT_ID` | yes | Reddit script app client ID |
| `REDDIT_CLIENT_SECRET` | yes | Reddit script app secret |
| `REDDIT_USER_AGENT` | yes (prod) | Descriptive user agent, see above |
| `REDDIT_USERNAME`, `REDDIT_PASSWORD` | no | Use the password grant instead of app-only OAuth |
| `ANTHROPIC_API_KEY` | yes | Claude API key |
| `ANTHROPIC_MODEL` | no | Defaults to `claude-haiku-5-5` |
| `APP_LOGIN_PASSWORD` | yes | Password for the web pages. Empty means nobody can sign in |
| `APP_API_KEY` | yes | Bearer key for `/api/complaints`. Empty means every API request is refused |
| `SESSION_SECRET` | prod | Signs the session cookie. Generate with `openssl rand -base64 64` |
| `ID_HASH_KEY` | prod | Key for hashing Reddit item ids. Generate with `openssl rand -base64 48`. Changing it makes already-seen items get processed once more |
| `CORS_ALLOWED_ORIGINS` | no | Comma-separated origins allowed to call the API from a browser, e.g. `https://app.example.com,https://admin.example.com`. Empty allows none |
| `FETCH_INTERVAL_MINUTES` | no | Minutes between fetch runs, default `20`. Use a divisor of 60 (5, 10, 15, 20, 30) |
| `DATABASE_URL` | prod | e.g. `sqlite:///var/lib/projecthq/leads.sqlite?mode=rwc` |
| `HOST` | prod | Public base URL, e.g. `https://leads.example.com` |
| `PORT`, `BINDING` | no | Default `5150`, and `localhost` (dev) / `0.0.0.0` (prod) |
| `LOG_LEVEL` | no | `debug` (dev) / `info` (prod) |

In development every variable is optional, so the server boots without them;
the fetch job reports which credentials are missing. In production
(`LOCO_ENV=production`) the server refuses to start if a required one is unset.

Subreddits, keywords, the ProjectHQ description used for reply angles, and
other non-secret settings live under `settings:` in `config/development.yaml`
and `config/production.yaml`. Keywords are plain phrases (case-insensitive,
whole words) or regular expressions prefixed with `re:`.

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
- `cargo loco task fetch_leads` (runs once and prints a summary);
- `cargo loco scheduler --name fetch_leads`.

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

Deploy `target/release/project_hell-cli`, the `config/` folder and
`frontend/dist/` together, keeping the same layout. From that folder:

```sh
LOCO_ENV=production ./project_hell-cli start --all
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

The app is built on GitHub, not on the server, so deploys never load your
other sites. The flow:

1. You push to `main`.
2. GitHub Actions (`.github/workflows/release.yml`) runs the tests, builds the
   server and the frontend, and publishes them as a GitHub Release
   (`projecthq-leads.tar.gz`).
3. It then calls Forge's deployment trigger URL.
4. Forge's deploy script downloads that release, unpacks it next to the
   previous ones, points `current` at it, and restarts the app.

Forge's Nginx handles the domain and SSL and forwards requests to the app,
and a Forge **Daemon** keeps the app running. Nothing needs to be installed
on the server: no Rust, and Node.js is not used.

The binary is built on Ubuntu 22.04, so it runs on Ubuntu 22.04 or newer.
Check the server with `lsb_release -a`.

### 1. GitHub access token for the server

The server needs to download releases from your repository.

- **Private repository:** create a fine-grained personal access token
  (GitHub → Settings → Developer settings → Personal access tokens →
  Fine-grained tokens) limited to this one repository, with **Contents:
  Read-only** and nothing else.
- **Public repository:** no token is needed. Leave the token file empty.

SSH in as `forge` and store it where only `forge` can read it:

```sh
mkdir -p ~/.config/projecthq ~/projecthq-data ~/projecthq-app/releases
chmod 700 ~/.config/projecthq
nano ~/.config/projecthq/github-token     # paste the token, save
chmod 600 ~/.config/projecthq/github-token
```

`~/projecthq-data` holds the database, outside anything a deploy touches.

### 2. Create the site

1. **Sites → New Site**. Domain: e.g. `leads.example.com`. Project type:
   **Static HTML** (Nginx only forwards requests; no PHP is used).
2. Install the repository on the site. Leave **Install Composer
   dependencies** unticked. Forge needs the repository installed to run
   deployments; nothing in the checkout is built or served.
3. Turn **Quick Deploy** off. GitHub triggers the deploy once the build is
   ready; a deploy started straight from the push would install the
   previous build.
4. **SSL → Let's Encrypt**, so the domain serves HTTPS. Production requires
   it because the session cookie is only sent over HTTPS.

### 3. Environment

Open the site's **Environment** tab. Forge saves it as `.env` in the site
folder, which Git ignores. Fill in every value (generate the secrets with
`openssl rand -base64 48`, a different one for each). Quote any value
containing spaces:

```sh
LOCO_ENV=production
HOST=https://leads.example.com
BINDING=127.0.0.1
PORT=5150
DATABASE_URL=sqlite:///home/forge/projecthq-data/leads.sqlite?mode=rwc

SESSION_SECRET=
ID_HASH_KEY=
APP_LOGIN_PASSWORD=
APP_API_KEY=

REDDIT_CLIENT_ID=
REDDIT_CLIENT_SECRET=
REDDIT_USER_AGENT="server:projecthq-lead-finder:v0.1.0 (by /u/your_username)"
ANTHROPIC_API_KEY=

CORS_ALLOWED_ORIGINS=
FETCH_INTERVAL_MINUTES=20
```

`BINDING=127.0.0.1` keeps the app reachable only through Nginx. If port
`5150` is taken on this server, pick another and use it in step 5 too.

### 4. Deploy script

Replace the site's **Deploy Script** with the following. Set `REPO`, and put
your daemon's ID (from step 6) in the last line:

```sh
set -e
REPO="your-github-user/your-repo"
APP_DIR="$HOME/projecthq-app"
TOKEN="$(cat "$HOME/.config/projecthq/github-token" 2>/dev/null || true)"
AUTH=()
[ -n "$TOKEN" ] && AUTH=(-H "Authorization: Bearer $TOKEN")

cd "$FORGE_SITE_PATH"
git pull origin "$FORGE_SITE_BRANCH"

# Find the newest build on GitHub
ASSET_URL=$(curl -fsSL "${AUTH[@]}" -H "Accept: application/vnd.github+json" \
  "https://api.github.com/repos/$REPO/releases/latest" \
  | python3 -c 'import sys, json; r = json.load(sys.stdin); print(next(a["url"] for a in r["assets"] if a["name"] == "projecthq-leads.tar.gz"))')

# Download and unpack it into a new release folder
RELEASE="$APP_DIR/releases/$(date +%Y%m%d%H%M%S)"
mkdir -p "$RELEASE"
curl -fsSL "${AUTH[@]}" -H "Accept: application/octet-stream" "$ASSET_URL" \
  | tar -xz -C "$RELEASE" --strip-components=1
echo "Deploying $(cat "$RELEASE/REVISION")"

# Switch to it, keep the 5 newest releases
ln -sfn "$RELEASE" "$APP_DIR/current"
ls -1dt "$APP_DIR"/releases/* | tail -n +6 | xargs -r rm -rf

# Restart the app (migrations run on start)
sudo -S supervisorctl restart daemon-XXXXXX:*
```

If the restart line asks for a password or fails, delete it and restart the
daemon from the **Daemons** list after each deploy instead.

**Rolling back:** point `current` at an older folder and restart the daemon:

```sh
ln -sfn ~/projecthq-app/releases/<older-folder> ~/projecthq-app/current
```

### 5. Nginx

Open the site's **Edit Files → Edit Nginx Configuration**. Inside the
`server { listen 443 ... }` block, replace the existing `location / { ... }`
block with the one below. Leave the `# FORGE CONFIG` and SSL lines as they
are:

```nginx
location / {
    proxy_pass http://127.0.0.1:5150;
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_read_timeout 60s;
}
```

### 6. Daemon

**Server → Daemons → New Daemon** (replace `leads.example.com` with your
site folder):

| Field | Value |
|---|---|
| Command | `bash -c 'set -a; source /home/forge/leads.example.com/.env; set +a; exec ./project_hell-cli start --all'` |
| User | `forge` |
| Directory | `/home/forge/projecthq-app/current` |
| Processes | `1` (one instance only, or the fetch job runs twice) |
| Start Seconds | `5` |
| Stop Seconds | `15` |
| Stop Signal | `SIGTERM` |

`start --all` runs the web server, the "Fetch now" worker and the 20-minute
fetch schedule in this one process. Note the daemon's ID (e.g.
`daemon-123456`) and put it in the deploy script's restart line.

### 7. Connect GitHub to Forge

1. In Forge, open the site's **Deployments** and copy the **Deployment
   Trigger URL**. It works like a password: anyone with it can start a
   deploy.
2. In GitHub, open the repository's **Settings → Secrets and variables →
   Actions** and add a secret named `FORGE_DEPLOY_URL` with that URL.

### 8. First deploy and check

1. Push to `main`, or run **Build release** by hand from the repository's
   **Actions** tab. When it finishes, it publishes a release and starts the
   Forge deploy.
2. Check it:

   ```sh
   curl https://leads.example.com/_health
   ```

3. Open `https://leads.example.com` and sign in with `APP_LOGIN_PASSWORD`.
   The daemon's **View Log** shows the app's JSON logs, including each fetch
   run's summary.

### Backups

Forge's database backups cover MySQL and Postgres, not SQLite. Install the
SQLite command line tool (`sudo apt install sqlite3`) and add a daily job
under **Server → Scheduler**, run as `forge`:

```sh
sqlite3 /home/forge/projecthq-data/leads.sqlite ".backup '/home/forge/projecthq-data/leads-$(date +\%a).sqlite'"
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

Lists leads, newest first (by Reddit post time).

| Query param | Type | Meaning |
|---|---|---|
| `status` | `new` \| `replied` \| `ignored` | Only this status |
| `min_score` | integer 1-10 | Fit score at least this |
| `category` | `too_complex` \| `no_tool` | Only this category |
| `subreddit` | string | Exact subreddit name, e.g. `agency` |
| `since` | ISO date or RFC 3339 timestamp | Posted at or after this, e.g. `2026-11-01` or `2026-11-01T09:00:00Z` |
| `limit` | integer | Page size, default 50, max 200 |
| `offset` | integer | Rows to skip, default 0 |

An invalid value returns `400`.

```sh
curl -H "Authorization: Bearer $APP_API_KEY" \
  "https://leads.example.com/api/complaints?status=new&min_score=7&since=2026-11-01&limit=20"
```

```json
{
  "items": [
    {
      "id": 42,
      "kind": "post",
      "subreddit": "agency",
      "created_at": "2026-11-26T14:00:00+00:00",
      "fetched_at": "2026-11-26T14:20:02+00:00",
      "updated_at": "2026-11-26T14:20:02+00:00",
      "category": "too_complex",
      "current_tool": "ClickUp",
      "pain_points": ["too many views and settings", "team won't adopt it"],
      "work_type": "agency",
      "team_size": "5",
      "fit_score": 9,
      "summary": "…",
      "suggested_angle": "…",
      "status": "new",
      "notes": null
    }
  ],
  "total": 1,
  "limit": 20,
  "offset": 0
}
```

`created_at` is when the post or comment was made, rounded down to the hour;
`fetched_at` is when this app saved it. `team_size`, `current_tool` and `notes`
may be `null`. No field identifies the poster: there is no username, link,
Reddit id, title or post text.

### `GET /api/complaints/{id}`

One lead, with the same fields as a list item. `404` if there is no such lead.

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
src/models/reddit.rs         Reddit API client (OAuth, rate limiting)
src/models/classifier.rs     Claude classification with structured JSON output
src/models/keywords.rs       keyword pre-filter
src/models/leads.rs          leads: filters, finders, status/notes changes
src/models/seen_items.rs     dedupe: a keyed hash of every item ever looked at
src/models/privacy.rs        id hashing, time rounding, scrubbing of saved text
src/models/settings.rs       typed `settings:` config
src/controllers/complaints.rs public API
src/controllers/leads.rs     internal API for the web pages, "Fetch now"
src/controllers/session.rs   sign-in
src/tasks/fetch_leads.rs     `cargo loco task fetch_leads`
src/workers/fetch_leads.rs   background job for the "Fetch now" button
frontend/                    Vue 3 + Vite app
config/*.yaml                settings per environment
```
