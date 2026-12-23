/**
 * The gateway's wire protocol: roles, paths, size limits and the text messages it sends and reads.
 * The daemon, the app and the reporter speak the same protocol; see README.md.
 */

/** Who is on the other end of a socket. Each role is also the socket's hibernation tag. */
export type Role = "daemon" | "app" | "reporter" | "enroll";

/** The path each role connects on. The Worker only forwards these, after it has checked the token. */
export const ROLE_PATHS: Readonly<Record<Role, string>> = {
  daemon: "/v1/daemon",
  app: "/v1/app",
  reporter: "/v1/reporter",
  enroll: "/v1/enroll",
};

/** The roles that need no token: an enrolling machine carries a one-time code the daemon checks instead. */
export const OPEN_ROLES: ReadonlySet<Role> = new Set<Role>(["enroll"]);

/** What each accepted socket carries through hibernation. */
export type Attachment =
  | { role: "daemon" }
  | { role: "app"; ch: number }
  | { role: "reporter" }
  | { role: "enroll"; ch: number; asked: boolean; at: number };

/** The most bytes of any message the gateway reads. Bigger ones are dropped. */
export const MAX_MESSAGE_BYTES = 1_048_576;

/** The most bytes of a binary app or daemon message: a Noise frame (65535) plus the 4-byte channel. */
export const MAX_FRAME_BYTES = 70_000;

/** The length of the big-endian channel number in front of a daemon's binary message. */
export const CHANNEL_BYTES = 4;

/** The largest channel number: channels are unsigned 32-bit and never zero. */
export const MAX_CHANNEL = 0xffff_ffff;

/** Close code for a daemon socket that a newer daemon replaced. */
export const CLOSE_REPLACED = 4000;
/** Close reason for a daemon socket that a newer daemon replaced. */
export const REASON_REPLACED = "replaced";
/** Close code for an app the daemon refused (policy violation). */
export const CLOSE_KICKED = 1008;
/** Close reason for an app the daemon refused. */
export const REASON_KICKED = "refused by the daemon";

/** The text sent to apps when the daemon is connected. */
export const ONLINE = JSON.stringify({ t: "online" });
/** The text sent to apps when no daemon is connected. */
export const OFFLINE = JSON.stringify({ t: "offline" });

/** Tells the daemon an app opened channel `ch`. */
export function openMessage(ch: number): string {
  return JSON.stringify({ t: "open", ch });
}

/** Tells the daemon channel `ch` is gone. */
export function closeMessage(ch: number): string {
  return JSON.stringify({ t: "close", ch });
}

/** A reporter's reading, as the daemon receives it. */
export interface Report {
  /** Always `report`. */
  t: "report";
  /** The reporter's id. */
  id: string;
  /** The reporter's key. The gateway never checks it; the daemon does. */
  key: string;
  /** The reading itself. */
  output: string;
  /** How many seconds apart the reporter sends, when it says. */
  every?: number;
}

/** Reads a reporter's message into the report the daemon gets, or `undefined` if it is not valid. */
export function parseReport(raw: string): Report | undefined {
  const value = parseObject(raw);
  if (value === undefined) {
    return undefined;
  }
  const { id, key, output, every } = value;
  if (typeof id !== "string" || typeof key !== "string" || typeof output !== "string") {
    return undefined;
  }
  if (every === undefined) {
    return { t: "report", id, key, output };
  }
  if (typeof every !== "number" || !Number.isFinite(every)) {
    return undefined;
  }
  return { t: "report", id, key, output, every };
}

/** The most machines enrolling at once. The path takes no token, so this bounds what strangers can hold open. */
export const MAX_ENROLL = 20;

/** The longest code, name or system an enrolling machine may send. */
export const ENROLL_FIELD_MAX = 64;

/** Close code once an enrolling machine has its answer. */
export const CLOSE_DONE = 1000;

/** A machine's enrol request, as the daemon receives it. */
export interface EnrollRequest {
  /** Always `enroll`. */
  t: "enroll";
  /** The enroll channel the gateway gave the machine. */
  ch: number;
  /** The one-time code; the daemon checks it. */
  code: string;
  /** The machine's name. */
  name: string;
  /** Its system. */
  os: string;
}

/** Reads an enrolling machine's message into the request the daemon gets, or `undefined` if it is not valid. */
export function parseEnroll(raw: string, ch: number): EnrollRequest | undefined {
  const value = parseObject(raw);
  if (value === undefined) {
    return undefined;
  }
  const { code, name, os } = value;
  const fits = (field: unknown): field is string => typeof field === "string" && field.length <= ENROLL_FIELD_MAX;
  if (!fits(code) || !fits(name) || !fits(os)) {
    return undefined;
  }
  return { t: "enroll", ch, code, name, os };
}

/** Reads the daemon's answer to an enrolling machine (`enrolled` or `refuse`) into its channel, or `undefined`. */
export function parseEnrollAnswer(raw: string): number | undefined {
  const value = parseObject(raw);
  if (value === undefined) {
    return undefined;
  }
  const { t, ch } = value;
  return (t === "enrolled" || t === "refuse") && isChannel(ch) ? ch : undefined;
}

/** Reads a daemon's `kick` message into the channel to close, or `undefined` for anything else. */
export function parseKick(raw: string): number | undefined {
  const value = parseObject(raw);
  if (value === undefined) {
    return undefined;
  }
  const { t, ch } = value;
  return t === "kick" && isChannel(ch) ? ch : undefined;
}

/** Answers whether a value is a valid channel: a nonzero unsigned 32-bit integer. */
export function isChannel(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value > 0 && value <= MAX_CHANNEL;
}

/** Parses a JSON object without throwing; anything else answers `undefined`. */
function parseObject(raw: string): Record<string, unknown> | undefined {
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    return undefined;
  }
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    return undefined;
  }
  return value as Record<string, unknown>;
}
