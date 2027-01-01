import assert from 'node:assert/strict'
import { test } from 'node:test'
import { personFromClaims } from './google-claims.ts'

const client = 'app-id'

function claims(extra: Record<string, unknown> = {}) {
  return {
    aud: client,
    iss: 'https://accounts.google.com',
    email: 'ana@example.com',
    email_verified: 'true',
    name: 'Ana',
    exp: Math.floor(Date.now() / 1000) + 600,
    ...extra,
  }
}

test('takes the name and email of a good token', () => {
  assert.deepEqual(personFromClaims(claims(), client), { person: { name: 'Ana', email: 'ana@example.com' } })
})

test('uses the email as the name when Google has none', () => {
  assert.deepEqual(personFromClaims(claims({ name: undefined }), client), {
    person: { name: 'ana@example.com', email: 'ana@example.com' },
  })
})

test('refuses a token for another app', () => {
  assert.ok('problem' in personFromClaims(claims({ aud: 'other' }), client))
})

test('refuses a token that did not come from Google', () => {
  assert.ok('problem' in personFromClaims(claims({ iss: 'https://evil.example' }), client))
})

test('refuses an expired token', () => {
  assert.ok('problem' in personFromClaims(claims({ exp: Math.floor(Date.now() / 1000) - 10 }), client))
})

test('refuses an email Google did not check', () => {
  assert.ok('problem' in personFromClaims(claims({ email_verified: false }), client))
})

test('refuses a token without an email', () => {
  assert.ok('problem' in personFromClaims(claims({ email: '' }), client))
})
