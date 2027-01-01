/** Tables of the app reports, and no other tables. The accounts of Better Auth are in auth-schema.ts. */
import { pgTable, text, timestamp, integer, doublePrecision, jsonb, index } from "drizzle-orm/pg-core";

/// What the app reports so that the next version is better. Never code, chats or projects.
export const usageEvent = pgTable(
  "usage_event",
  {
    id: text("id").primaryKey(),
    userId: text("user_id"),
    deviceId: text("device_id").notNull(),
    appVersion: text("app_version").notNull(),
    platform: text("platform").notNull(),
    name: text("name").notNull(),
    props: jsonb("props").$type<Record<string, unknown>>(),
    createdAt: timestamp("created_at").defaultNow().notNull(),
  },
  (table) => [index("usage_event_created_at_idx").on(table.createdAt)],
);

export const crashReport = pgTable(
  "crash_report",
  {
    id: text("id").primaryKey(),
    userId: text("user_id"),
    deviceId: text("device_id").notNull(),
    appVersion: text("app_version").notNull(),
    platform: text("platform").notNull(),
    source: text("source").notNull(),
    message: text("message").notNull(),
    stack: text("stack"),
    createdAt: timestamp("created_at").defaultNow().notNull(),
  },
  (table) => [index("crash_report_created_at_idx").on(table.createdAt)],
);

/// How many reports came from one place lately. Its key is a hash, never an address, and it goes after its time.
export const reportLimit = pgTable("report_limit", {
  key: text("key").primaryKey(),
  startedAt: timestamp("started_at").defaultNow().notNull(),
  count: integer("count").default(1).notNull(),
});

export const performanceReport = pgTable(
  "performance_report",
  {
    id: text("id").primaryKey(),
    userId: text("user_id"),
    deviceId: text("device_id").notNull(),
    appVersion: text("app_version").notNull(),
    platform: text("platform").notNull(),
    memoryMb: doublePrecision("memory_mb"),
    peakMemoryMb: doublePrecision("peak_memory_mb"),
    cpuPercent: doublePrecision("cpu_percent"),
    freezes: integer("freezes").default(0).notNull(),
    longestFreezeMs: integer("longest_freeze_ms").default(0).notNull(),
    agents: integer("agents").default(0).notNull(),
    startMs: integer("start_ms"),
    /// How many minutes the report is about, and in how many the app itself kept a core busy.
    minutes: integer("minutes"),
    busyMinutes: integer("busy_minutes"),
    createdAt: timestamp("created_at").defaultNow().notNull(),
  },
  (table) => [index("performance_report_created_at_idx").on(table.createdAt)],
);
