# Website and team server

Nuxt 4 app. The public website will be built here. It serves accounts with Better Auth (Google sign-in only, no email and password) and the endpoint that the hello page of the app talks to.

## Run

```sh
pnpm install
cp .env.example .env            # fill it in
pnpm prisma migrate deploy      # use `pnpm prisma migrate dev` in development
pnpm dev                        # http://localhost:3000
pnpm test                       # checks of the hello token claims
pnpm build
pnpm start                      # node --env-file-if-exists=.env .output/server/index.mjs
```

`www/.env` is not committed. A temporary Prisma Postgres database comes from `npx create-db@latest --env .env`; claim it for free before its deletion time if it should stay.

## Accounts (Better Auth)

- `lib/auth.ts` is the Better Auth config: Prisma adapter on Postgres and Google, the only way to sign in (no email and password). `BETTER_AUTH_SECRET` and `BETTER_AUTH_URL` come from the environment; `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET` are required.
- `server/api/auth/[...all].ts` mounts every Better Auth route under `/api/auth`.
- `lib/auth-client.ts` is the Vue client for pages (`signIn`, `signUp`, `signOut`, `useSession`).
- The home page (`app/app.vue`) has one button, Continue with Google, and shows who is signed in, with Sign out. A failed or cancelled sign-in comes back to `/?error=...` and says so there.
- `lib/prisma.ts` holds the one Prisma client. At runtime it uses `DATABASE_URL_POOLED` when set, else `DATABASE_URL`. Migrations use `DATABASE_URL` (`prisma7.config.ts`).
- `prisma/schema.prisma` and `prisma/migrations/` hold the tables (`user`, `session`, `account`, `verification`). This is Prisma 7 because Better Auth's Prisma adapter does not support Prisma 8 yet.

After changing the features or plugins of Better Auth, make the schema again and migrate:

```sh
pnpm dlx auth@latest generate --config lib/auth.ts --output prisma/schema.prisma
pnpm prisma migrate dev --name <change>
```

Google sign-in needs `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET` of a "Web application" OAuth client whose authorized redirect URIs include `http://localhost:3000/api/auth/callback/google` (and the production address when deployed).

## Hello endpoint

`POST /api/hello` takes `{ "idToken": "…" }`, the ID token that Google gave the app's hello page. It checks the token with Google and that it was issued for this app, then keeps the name and email in `data/signups.jsonl`, one line per person. Nothing else is kept, and the file is ignored by git.

Set `NUXT_GOOGLE_CLIENT_ID` (the Google "Desktop app" client id) before it answers. The app has to be built with `KRAKEN_HELLO_URL` set to this server's `/api/hello`.
