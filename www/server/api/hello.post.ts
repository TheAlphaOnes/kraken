import { resolve } from 'node:path'
import { personOfToken } from '../utils/google'
import { keepSignup } from '../utils/people'

/** The hello page of the app posts only the ID token of Google. We check it, then keep the name and email. */
export default defineEventHandler(async (event) => {
  const config = useRuntimeConfig(event)
  const clientId = String(config.googleClientId || '')
  if (!clientId) {
    throw createError({ statusCode: 503, statusMessage: 'This server has no Google client id.' })
  }

  const length = Number(getHeader(event, 'content-length') || 0)
  if (length > 8192) throw createError({ statusCode: 413, statusMessage: 'That is too much to say.' })

  let body: { idToken?: unknown }
  try {
    body = (await readBody(event)) ?? {}
  } catch {
    throw createError({ statusCode: 400, statusMessage: 'Send JSON with an idToken.' })
  }
  const idToken = typeof body.idToken === 'string' ? body.idToken : ''
  if (idToken.length < 20 || idToken.length > 4096) {
    throw createError({ statusCode: 400, statusMessage: 'Send the idToken that Google gave.' })
  }

  const checked = await personOfToken(idToken, String(config.googleTokenInfoUrl), clientId)
  if ('problem' in checked) {
    throw createError({ statusCode: checked.status, statusMessage: checked.problem })
  }

  const file = resolve(process.cwd(), String(config.peopleFile || 'data/signups.jsonl'))
  try {
    await keepSignup(file, { ...checked.person, at: new Date().toISOString() })
  } catch (error) {
    console.error('Could not keep a signup:', error)
    throw createError({ statusCode: 500, statusMessage: 'Could not keep who you are.' })
  }
  return { ok: true }
})
