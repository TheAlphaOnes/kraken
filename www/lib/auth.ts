import { betterAuth } from 'better-auth'
import { drizzleAdapter } from '@better-auth/drizzle-adapter'
import { bearer } from 'better-auth/plugins/bearer'
import { deviceAuthorization } from 'better-auth/plugins/device-authorization'
import { db } from '../server/database/client'
import * as authSchema from '../server/database/auth-schema'

/** The id that KrakenCode app sends as its client id when it asks to sign in. */
export const APP_CLIENT_ID = 'krakencode-desktop'

// BETTER_AUTH_SECRET and BETTER_AUTH_URL come from the environment.
const googleClientId = process.env.GOOGLE_CLIENT_ID
const googleClientSecret = process.env.GOOGLE_CLIENT_SECRET
if (!googleClientId || !googleClientSecret) {
  throw new Error('GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET are required: Google is the only way to sign in.')
}

/** Google is the only way in. There is no email and password. */
export const auth = betterAuth({
  appName: 'KrakenCode',
  database: drizzleAdapter(db, { provider: 'pg', schema: authSchema }),
  socialProviders: {
    google: {
      clientId: googleClientId,
      clientSecret: googleClientSecret,
    },
  },
  plugins: [
    bearer(),
    deviceAuthorization({
      verificationUri: '/device',
      validateClient: (clientId) => clientId === APP_CLIENT_ID,
    }),
  ],
})
