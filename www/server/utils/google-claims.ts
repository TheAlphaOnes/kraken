/** What Google says about the person who signed in, once it is known to be for this app. */

export interface GoogleClaims {
  aud?: unknown
  iss?: unknown
  email?: unknown
  email_verified?: unknown
  name?: unknown
  exp?: unknown
}

export interface Person {
  name: string
  email: string
}

export type ClaimsResult = { person: Person } | { problem: string }

const ISSUERS = new Set(['accounts.google.com', 'https://accounts.google.com'])

function isVerified(value: unknown): boolean {
  return value === true || value === 'true'
}

/** Checks the claims that Google's token info gives, and says who the person is. */
export function personFromClaims(claims: GoogleClaims, clientId: string): ClaimsResult {
  if (claims.aud !== clientId) return { problem: 'This sign-in was for another app.' }
  if (typeof claims.iss !== 'string' || !ISSUERS.has(claims.iss)) return { problem: 'This sign-in did not come from Google.' }
  if (typeof claims.exp === 'number' && claims.exp * 1000 <= Date.now()) return { problem: 'This sign-in has ended.' }
  if (!isVerified(claims.email_verified)) return { problem: 'Google has not checked this email.' }
  const email = typeof claims.email === 'string' ? claims.email.trim() : ''
  if (!email || email.length > 320) return { problem: 'Google did not say which email.' }
  const name = (typeof claims.name === 'string' ? claims.name.trim() : '').slice(0, 200) || email
  return { person: { name, email } }
}
