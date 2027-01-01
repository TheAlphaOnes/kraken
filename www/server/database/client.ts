import { drizzle } from 'drizzle-orm/node-postgres'
import { Pool } from 'pg'
import * as authSchema from './auth-schema'
import * as appSchema from './schema'

// The pooled connection is for the app at runtime; migrations use DATABASE_URL.
const connectionString = process.env.DATABASE_URL_POOLED || process.env.DATABASE_URL
if (!connectionString) {
  throw new Error('DATABASE_URL is not set. Copy www/.env.example to www/.env and fill it in.')
}

const held = globalThis as unknown as { krakenPool?: Pool }
export const pool = held.krakenPool ?? new Pool({ connectionString })
if (process.env.NODE_ENV !== 'production') held.krakenPool = pool

export const db = drizzle(pool, { schema: { ...authSchema, ...appSchema } })
