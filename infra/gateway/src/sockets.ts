/**
 * Small helpers for the hub's sockets: reading attachments, measuring text and sending without throwing.
 */

import { type Attachment, MAX_MESSAGE_BYTES, isChannel } from "./protocol";

/** The longest a UTF-16 code unit can be in UTF-8, to skip measuring short text. */
const MAX_UTF8_PER_UNIT = 3;

/** Reads a socket's attachment, or `undefined` if it has none the hub knows. */
export function attachmentOf(ws: WebSocket): Attachment | undefined {
  const value: unknown = ws.deserializeAttachment();
  if (value === null || typeof value !== "object") {
    return undefined;
  }
  const { role, ch, asked, at } = value as Record<string, unknown>;
  if (role === "daemon" || role === "reporter") {
    return { role };
  }
  if (role === "enroll" && isChannel(ch)) {
    return { role, ch, asked: asked === true, at: typeof at === "number" ? at : 0 };
  }
  if (role === "app" && isChannel(ch)) {
    return { role, ch };
  }
  return undefined;
}

/** Answers whether text is within the size limit once in UTF-8. */
export function textFits(message: string): boolean {
  if (message.length * MAX_UTF8_PER_UNIT <= MAX_MESSAGE_BYTES) {
    return true;
  }
  return message.length <= MAX_MESSAGE_BYTES && new TextEncoder().encode(message).byteLength <= MAX_MESSAGE_BYTES;
}

/** Sends to a socket, ignoring one that has gone. Outgoing messages cost nothing. */
export function send(ws: WebSocket, message: string | ArrayBuffer | Uint8Array): void {
  try {
    ws.send(message);
  } catch {
    // The close handler will clean up.
  }
}
