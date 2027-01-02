// https://nuxt.com/docs/api/configuration/nuxt-config
export default defineNuxtConfig({
  compatibilityDate: '2026-12-31',
  devtools: { enabled: false },
  routeRules: {
    '/login': { redirect: '/account' },
    '/legal': { redirect: '/terms' },
  },
})
