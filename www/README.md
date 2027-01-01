# Website and team server

Nuxt 4 app. The public website will be built here. It serves the accounts of the website and of the KrakenCode app with Better Auth (Google sign-in only).

## Run

```sh
pnpm install
cp .env.example .env            # fill it in
pnpm prisma migrate deploy      # use `pnpm prisma migrate dev` in development
pnpm dev                        # http://localhost:3000
pnpm build
pnpm start                      # node --env-file-if-exists=.env .output/server/index.mjs
```

`www/.env` is not committed. A temporary Prisma Postgres database comes from `npx create-db@latest --env .env`; claim it for free before its deletion time if it should stay.

## Accounts (Better Auth)

- `lib/auth.ts` is the Better Auth config: Prisma adapter on Postgres and Google, the only way to sign in (no email and password). `BETTER_AUTH_SECRET` and `BETTER_AUTH_URL` come from the environment; `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET` are required.
- `server/api/auth/[...all].ts` mounts every Better Auth route under `/api/auth`.
- `lib/auth-client.ts` is the Vue client for pages (`signIn`, `signOut`, `useSession`, and `device` for the device authorization plugin).
- `app/pages/index.vue` is the home page: one button, Continue with Google, then who is signed in with Sign out. A failed or cancelled sign-in comes back to `/?error=...` and says so there.
- `app/pages/device.vue` is `/device`, where the KrakenCode app is approved: the user signs in with Google, checks the code shown in the app, and chooses Approve or Deny.
- `lib/prisma.ts` holds the one Prisma client. At runtime it uses `DATABASE_URL_POOLED` when set, else `DATABASE_URL`. Migrations use `DATABASE_URL` (`prisma7.config.ts`). This is Prisma 7 because Better Auth's Prisma adapter does not support Prisma 8 yet.

After changing the features or plugins of Better Auth, make the schema again and migrate:

```sh
pnpm dlx auth@latest generate --config lib/auth.ts --output prisma/schema.prisma
pnpm prisma migrate dev --name <change>
```

## Signing in from the KrakenCode app

The app uses the OAuth 2.0 Device Authorization Grant of Better Auth, so it never talks to Google itself:

1. `POST /api/auth/device/code` with `client_id: "krakencode-desktop"` and scope `openid profile email` gives a device code, a user code, and the page `/device?user_code=...`.
2. The app opens that page in the browser. The user signs in with Google, checks that the code matches the one shown in the app, and approves it.
3. The app polls `POST /api/auth/device/token` until it gets `access_token`, a Better Auth session, and uses it as `Authorization: Bearer <token>` (the Bearer plugin). `GET /api/auth/get-session` says who it is; `POST /api/auth/sign-out` ends the session.

Only `krakencode-desktop` may ask for a device code (`APP_CLIENT_ID` and `validateClient` in `lib/auth.ts`). The app is built with `KRAKEN_SITE_URL` set to this server's address, such as `http://localhost:3000` for local development.

Google sign-in needs `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET` of a "Web application" OAuth client whose authorized redirect URIs include `http://localhost:3000/api/auth/callback/google` (and the production address when deployed).
