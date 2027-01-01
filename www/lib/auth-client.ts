import { createAuthClient } from 'better-auth/vue'
import { deviceAuthorizationClient } from 'better-auth/client/plugins'

export const authClient = createAuthClient({
  plugins: [deviceAuthorizationClient()],
})
export const { signIn, signOut, useSession } = authClient
