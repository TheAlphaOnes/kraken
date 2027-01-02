# Website and team server

Nuxt 4 app: the public website with the landing page, the account page and the page that approves the app. It serves the accounts of the website and of the KrakenCode app with Better Auth (Google sign-in only), and keeps the reports that the app sends for improvements.

## Run

```sh
pnpm install
cp .env.example .env            # fill it in
pnpm exec drizzle-kit migrate   # applies ./drizzle to DATABASE_URL
pnpm dev                        # http://localhost:3000
pnpm build
pnpm start                      # node --env-file-if-exists=.env .output/server/index.mjs
```

`www/.env` is not committed. `DATABASE_URL` is the direct connection, used by migrations; `DATABASE_URL_POOLED` is used at runtime when set, else `DATABASE_URL`.

## Pages and figures

- `app/app.vue` has the colors of the Kraken theme and the tiles that all pages use.
- `app/pages/index.vue` is the landing page. Its downloads come from `GET /api/release`, which asks GitHub for the newest release and keeps the answer for ten minutes.
- `app/figures/` has the line figures, and `app/components/HairlineFigure.vue` shows one. `kernel.js` is the engine of [Hairline](https://github.com/lucasmarkes/hairline) (MIT, `public/licenses/hairline.txt`), unchanged: never edit or format it.
- `GET /api/account` gives the signed-in user what we hold about them (the newest 50 reports of each kind), and `GET /api/account/export` gives all of it as a file. Both read through `server/utils/holdings.ts`. A new table or column with data of a user must go in there. Tokens are only named, never sent.

## Accounts (Better Auth)

- `lib/auth.ts` is the Better Auth config: Drizzle ORM on Postgres and Google, the only way to sign in (no email and password). `BETTER_AUTH_SECRET` and `BETTER_AUTH_URL` come from the environment; `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET` are required.
- `server/api/auth/[...all].ts` mounts every Better Auth route under `/api/auth`.
- `lib/auth-client.ts` is the Vue client for pages (`signIn`, `signOut`, `useSession`, and `device` for the device authorization plugin).
- `app/pages/account.vue` is `/account`: Continue with Google, then everything that we hold about the user, with a download and Sign out. A failed or cancelled sign-in comes back there with `?error=...` and says so.
- `app/pages/device.vue` is `/device`, where the KrakenCode app is approved: the user signs in with Google, checks the code shown in the app, and chooses Approve or Deny.
- `server/database/client.ts` holds the one `pg` pool and the Drizzle client. Auth tables live in `server/database/auth-schema.ts`, app tables in `server/database/schema.ts`, and the SQL migrations in `drizzle/`.

After changing the features or plugins of Better Auth, make the auth tables again:

```sh
pnpm dlx auth@latest generate --config lib/auth.ts --adapter drizzle --dialect postgresql --output server/database/auth-schema.ts
pnpm exec drizzle-kit generate
pnpm exec drizzle-kit migrate
```

## Signing in from the KrakenCode app

The app uses the OAuth 2.0 Device Authorization Grant of Better Auth, so it never talks to Google itself:

1. `POST /api/auth/device/code` with `client_id: "krakencode-desktop"` and scope `openid profile email` gives a device code, a user code, and the page `/device?user_code=...`.
2. The app opens that page in the browser. The user signs in with Google, checks that the code matches the one shown in the app, and approves it.
3. The app polls `POST /api/auth/device/token` until it gets `access_token`, a Better Auth session, and uses it as `Authorization: Bearer <token>` (the Bearer plugin). `GET /api/auth/get-session` says who it is; `POST /api/auth/sign-out` ends the session.

Only `krakencode-desktop` may ask for a device code (`APP_CLIENT_ID` and `validateClient` in `lib/auth.ts`). The app is built with `KRAKEN_SITE_URL` set to this server's address, such as `http://localhost:3000` for local development.

Google sign-in needs `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET` of a "Web application" OAuth client whose authorized redirect URIs include `http://localhost:3000/api/auth/callback/google` for local development and `https://kraken.taohq.org/api/auth/callback/google` for production.

## Reports for improvements

The app sends only what the user leaves on (Settings -> Improve KrakenCode), never code, chats or projects. A report may carry `Authorization: Bearer <session token>` so it can name the account; without a good token it is kept without a user.

- `POST /api/app/usage` with `{ deviceId, appVersion, platform, events: [{ name, props? }] }` (1 to 50 events) keeps `usage_event` rows.
- `POST /api/app/crash` with `{ deviceId, appVersion, platform, source: "frontend" | "rust", message, stack? }` keeps a `crash_report` row.
- `POST /api/app/performance` with `{ deviceId, appVersion, platform, memoryMb?, peakMemoryMb?, cpuPercent?, freezes?, longestFreezeMs?, agents?, startMs? }` keeps a `performance_report` row.

Their shapes and lengths are checked in `server/utils/report-fields.ts`; a bad body gets 400. The user of the session comes from `userIdOf` in `server/utils/session-user.ts`.

## Deploy (Vercel)

- Live at `https://kraken.taohq.org` (Vercel project `kraken`, team `thealphaones-projects-a82be7d6`). `www/.vercel/project.json` links the folder to it and is not committed.
- `taohq.org` uses the Vercel nameservers, so `kraken.taohq.org` is a domain of the project and its DNS record is made by Vercel.
- Environment variables of the project (Production, secrets): `BETTER_AUTH_URL=https://kraken.taohq.org`, `BETTER_AUTH_SECRET`, `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `DATABASE_URL` and `DATABASE_URL_POOLED`.
- Deploy from `www/`: `vercel deploy --prod --yes`. The Nuxt preset builds the Nitro output for Vercel.
- Vercel Web Analytics and Speed Insights are off for the project, and the app carries no analytics script.
- The desktop app for production is built with `KRAKEN_SITE_URL=https://kraken.taohq.org`.
