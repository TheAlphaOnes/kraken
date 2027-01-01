# Website and team server

Nuxt app. The public website will be built here. It also has the server endpoint that the hello page of the app talks to.

## Run

```sh
pnpm install
pnpm dev          # http://localhost:3000
pnpm test         # checks of the token claims
pnpm build
pnpm start        # node .output/server/index.mjs
```

## Hello endpoint

`POST /api/hello` takes `{ "idToken": "…" }`, the ID token that Google gave the app's hello page. It checks the token with Google and that it was issued for this app, then keeps the name and email in `data/signups.jsonl`, one line per person. Nothing else is kept, and the file is ignored by git.

Set the client id of the Google "Desktop app" OAuth client before it answers (see `.env.example`). The app has to be built with `KRAKEN_HELLO_URL` set to this server's `/api/hello`.
