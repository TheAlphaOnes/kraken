import { PrismaPg } from '@prisma/adapter-pg'
import { PrismaClient } from '../generated/prisma/client'

// The pooled connection is for the app at runtime; migrations use DATABASE_URL.
const databaseUrl = process.env.DATABASE_URL_POOLED || process.env.DATABASE_URL
if (!databaseUrl) {
  throw new Error('DATABASE_URL is not set. Copy www/.env.example to www/.env and fill it in.')
}

const adapter = new PrismaPg({ connectionString: databaseUrl })

/** One client for the whole server, also across hot reloads in development. */
const held = globalThis as unknown as { krakenPrisma?: PrismaClient }
export const prisma = held.krakenPrisma ?? new PrismaClient({ adapter })
if (process.env.NODE_ENV !== 'production') held.krakenPrisma = prisma
