// https://nuxt.com/docs/api/configuration/nuxt-config
export default defineNuxtConfig({
  compatibilityDate: '2026-12-31',
  devtools: { enabled: false },
  runtimeConfig: {
    // The Google "Desktop app" client id. The tokens of the hello page are made for it.
    googleClientId: '',
    // Where an ID token is checked with Google.
    googleTokenInfoUrl: 'https://oauth2.googleapis.com/tokeninfo',
    // One line per person who said hello, from where the server runs.
    peopleFile: 'data/signups.jsonl',
  },
})
