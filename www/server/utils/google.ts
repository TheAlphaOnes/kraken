import { personFromClaims, type GoogleClaims, type Person } from './google-claims'

export type CheckedToken = { person: Person } | { status: 401 | 502; problem: string }

/** Asks Google what it knows about an ID token, and checks that it is for this app. */
export async function personOfToken(token: string, tokenInfoUrl: string, clientId: string): Promise<CheckedToken> {
  let answer: Response
  try {
    const url = `${tokenInfoUrl}?id_token=${encodeURIComponent(token)}`
    answer = await fetch(url, { signal: AbortSignal.timeout(10_000) })
  } catch {
    return { status: 502, problem: 'Could not ask Google about this sign-in.' }
  }
  if (answer.status >= 500) return { status: 502, problem: 'Google could not answer about this sign-in.' }
  if (!answer.ok) return { status: 401, problem: 'Google did not accept this sign-in.' }
  let claims: GoogleClaims
  try {
    claims = (await answer.json()) as GoogleClaims
  } catch {
    return { status: 502, problem: 'Google gave an answer that could not be read.' }
  }
  const checked = personFromClaims(claims, clientId)
  return 'person' in checked ? checked : { status: 401, problem: checked.problem }
}
