/**
 * The `Hub` Durable Object: the one place every socket meets. It relays opaque frames between apps and the
 * daemon, passes reporter readings to the daemon, and keeps only each reporter's latest reading while the
 * daemon is away. It uses the hibernation API only, so idle sockets cost no duration, and it sets no alarm.
 */

import { DurableObject } from "cloudflare:workers";

import type { Env } from "./env";
import {
  type Attachment,
  CHANNEL_BYTES,
  CLOSE_DONE,
  CLOSE_KICKED,
  CLOSE_REPLACED,
  MAX_CHANNEL,
  MAX_ENROLL,
  MAX_FRAME_BYTES,
  OFFLINE,
  ONLINE,
  REASON_KICKED,
  REASON_REPLACED,
  ROLE_PATHS,
  type Role,
  closeMessage,
  openMessage,
  parseEnroll,
  parseEnrollAnswer,
  parseKick,
  parseReport,
} from "./protocol";
import { attachmentOf, send, textFits } from "./sockets";

/** `WebSocket.readyState` once a close has started. */
const READY_CLOSING = 2;
/** `WebSocket.readyState` once a socket is closed. */
const READY_CLOSED = 3;

/** Holds each reporter's latest reading while no daemon is connected. */
const CREATE_LATEST = "CREATE TABLE IF NOT EXISTS latest (id TEXT PRIMARY KEY, body TEXT NOT NULL)";
/** Keeps a reading, replacing that reporter's last one. */
const UPSERT_LATEST = "INSERT INTO latest (id, body) VALUES (?, ?) ON CONFLICT(id) DO UPDATE SET body = excluded.body";
/** Reads every kept reading. */
const SELECT_LATEST = "SELECT body FROM latest";
/** Forgets every kept reading, once the daemon has them. */
const DELETE_LATEST = "DELETE FROM latest";

/** Relays between the daemon, apps and reporters. See README.md for the protocol. */
export class Hub extends DurableObject<Env> {
  /** Accepts a socket the Worker has already checked the token for. The path names its role. */
  override async fetch(request: Request): Promise<Response> {
    const path = new URL(request.url).pathname;
    const role = (Object.keys(ROLE_PATHS) as Role[]).find((name) => ROLE_PATHS[name] === path);
    if (role === undefined) {
      return new Response("Not found.\n", { status: 404 });
    }
    const [client, server] = Object.values(new WebSocketPair()) as [WebSocket, WebSocket];
    switch (role) {
      case "daemon":
        this.acceptDaemon(server);
        break;
      case "app":
        this.acceptApp(server);
        break;
      case "reporter":
        this.accept(server, { role: "reporter" });
        break;
      case "enroll":
        this.makeEnrollRoom();
        this.accept(server, { role: "enroll", ch: this.freeChannel(), asked: false, at: Date.now() });
        break;
    }
    return new Response(null, { status: 101, webSocket: client });
  }

  /** Handles a message from any socket. Never throws. */
  override async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer): Promise<void> {
    try {
      const attachment = attachmentOf(ws);
      if (attachment === undefined) {
        return;
      }
      if (typeof message === "string") {
        if (!textFits(message)) {
          return;
        }
        if (attachment.role === "daemon") {
          this.daemonText(message);
        } else if (attachment.role === "reporter") {
          this.reporterText(message);
        } else if (attachment.role === "enroll") {
          this.enrollText(ws, attachment, message);
        }
        return;
      }
      if (message.byteLength > MAX_FRAME_BYTES) {
        return;
      }
      if (attachment.role === "app") {
        this.appFrame(ws, attachment.ch, message);
      } else if (attachment.role === "daemon") {
        this.daemonFrame(message);
      }
    } catch {
      // A relay drops what it cannot handle; the sockets stay up.
    }
  }

  /** Handles a socket that closed. */
  override async webSocketClose(ws: WebSocket): Promise<void> {
    this.gone(ws);
  }

  /** Handles a socket that failed, the same as a close. */
  override async webSocketError(ws: WebSocket): Promise<void> {
    this.gone(ws);
  }

  /** Accepts a socket for hibernation, tagged with its role. */
  private accept(ws: WebSocket, attachment: Attachment): void {
    this.ctx.acceptWebSocket(ws, [attachment.role]);
    ws.serializeAttachment(attachment);
  }

  /**
   * Keeps at most `MAX_ENROLL` enrolling sockets by closing the oldest. A real machine sends its code as it connects
   * and is answered at once, so one that asked nothing goes first.
   */
  private makeEnrollRoom(): void {
    const waiting = this.live("enroll").map((ws) => {
      const attachment = attachmentOf(ws);
      return attachment?.role === "enroll" ? { ws, asked: attachment.asked, at: attachment.at } : { ws, asked: false, at: 0 };
    });
    waiting.sort((a, b) => Number(a.asked) - Number(b.asked) || a.at - b.at);
    for (const { ws } of waiting.slice(0, Math.max(0, waiting.length - MAX_ENROLL + 1))) {
      this.closeQuietly(ws);
    }
  }

  /** Takes a new daemon: replaces any old one, opens every app's channel, hands over kept readings. */
  private acceptDaemon(ws: WebSocket): void {
    for (const old of this.live("daemon")) {
      try {
        old.close(CLOSE_REPLACED, REASON_REPLACED);
      } catch {
        // Already gone.
      }
    }
    this.accept(ws, { role: "daemon" });
    const apps = this.live("app");
    for (const app of apps) {
      const attachment = attachmentOf(app);
      if (attachment?.role === "app") {
        send(ws, openMessage(attachment.ch));
      }
    }
    this.flushReports(ws);
    for (const app of apps) {
      send(app, ONLINE);
    }
  }

  /** Takes a new app: gives it a free channel, tells it whether the daemon is there, and tells the daemon. */
  private acceptApp(ws: WebSocket): void {
    const ch = this.freeChannel();
    this.accept(ws, { role: "app", ch });
    const daemon = this.daemon();
    send(ws, daemon === undefined ? OFFLINE : ONLINE);
    if (daemon !== undefined) {
      send(daemon, openMessage(ch));
    }
  }

  /** Passes an app's frame to the daemon, behind its channel number. */
  private appFrame(app: WebSocket, ch: number, payload: ArrayBuffer): void {
    const daemon = this.daemon();
    if (daemon === undefined) {
      send(app, OFFLINE);
      return;
    }
    const frame = new Uint8Array(CHANNEL_BYTES + payload.byteLength);
    new DataView(frame.buffer).setUint32(0, ch, false);
    frame.set(new Uint8Array(payload), CHANNEL_BYTES);
    send(daemon, frame);
  }

  /** Passes the daemon's frame to the app on its channel, or tells the daemon that channel is gone. */
  private daemonFrame(message: ArrayBuffer): void {
    if (message.byteLength < CHANNEL_BYTES) {
      return;
    }
    const ch = new DataView(message).getUint32(0, false);
    const app = this.app(ch);
    if (app === undefined) {
      const daemon = this.daemon();
      if (daemon !== undefined) {
        send(daemon, closeMessage(ch));
      }
      return;
    }
    send(app, message.slice(CHANNEL_BYTES));
  }

  /** Passes an enrolling machine's one message to the daemon. Anything after it is ignored. */
  private enrollText(ws: WebSocket, attachment: Extract<Attachment, { role: "enroll" }>, message: string): void {
    if (attachment.asked) {
      return;
    }
    const request = parseEnroll(message, attachment.ch);
    const daemon = this.daemon();
    if (request === undefined || daemon === undefined) {
      send(ws, OFFLINE);
      this.closeQuietly(ws);
      return;
    }
    ws.serializeAttachment({ ...attachment, asked: true });
    send(daemon, JSON.stringify(request));
  }

  /** Closes a socket that may already be gone. */
  private closeQuietly(ws: WebSocket): void {
    try {
      ws.close(CLOSE_DONE);
    } catch {
      // Already gone.
    }
  }

  /** Acts on the daemon's text: `kick` closes an app; `enrolled` or `refuse` answers an enrolling machine. */
  private daemonText(message: string): void {
    const answered = parseEnrollAnswer(message);
    if (answered !== undefined) {
      const machine = this.live("enroll").find((ws) => {
        const attachment = attachmentOf(ws);
        return attachment?.role === "enroll" && attachment.ch === answered;
      });
      if (machine !== undefined) {
        send(machine, message);
        this.closeQuietly(machine);
      }
      return;
    }
    const ch = parseKick(message);
    if (ch === undefined) {
      return;
    }
    try {
      this.app(ch)?.close(CLOSE_KICKED, REASON_KICKED);
    } catch {
      // Already gone.
    }
  }

  /** Passes a reporter's reading to the daemon, or keeps it as that reporter's latest while the daemon is away. */
  private reporterText(message: string): void {
    const report = parseReport(message);
    if (report === undefined) {
      return;
    }
    const body = JSON.stringify(report);
    const daemon = this.daemon();
    if (daemon !== undefined) {
      send(daemon, body);
      return;
    }
    const sql = this.ctx.storage.sql;
    sql.exec(CREATE_LATEST);
    sql.exec(UPSERT_LATEST, report.id, body);
  }

  /** Sends the daemon every kept reading, then forgets them. */
  private flushReports(daemon: WebSocket): void {
    try {
      const sql = this.ctx.storage.sql;
      sql.exec(CREATE_LATEST);
      for (const row of sql.exec<{ body: string }>(SELECT_LATEST)) {
        send(daemon, row.body);
      }
      sql.exec(DELETE_LATEST);
    } catch {
      // Readings are only the latest; the next ones will come.
    }
  }

  /** Cleans up after a socket that closed or failed. */
  private gone(ws: WebSocket): void {
    try {
      const attachment = attachmentOf(ws);
      try {
        ws.close();
      } catch {
        // Already closed.
      }
      if (attachment?.role === "app") {
        const daemon = this.daemon();
        if (daemon !== undefined) {
          send(daemon, closeMessage(attachment.ch));
        }
      } else if (attachment?.role === "daemon" && this.daemon(ws) === undefined) {
        for (const app of this.live("app")) {
          send(app, OFFLINE);
        }
      }
    } catch {
      // Nothing more to clean up.
    }
  }

  /** The open sockets with a tag, leaving out any that are closing. */
  private live(tag: Role, except?: WebSocket): WebSocket[] {
    return this.ctx
      .getWebSockets(tag)
      .filter((ws) => ws !== except && ws.readyState !== READY_CLOSING && ws.readyState !== READY_CLOSED);
  }

  /** The connected daemon, if any, other than `except`. */
  private daemon(except?: WebSocket): WebSocket | undefined {
    return this.live("daemon", except)[0];
  }

  /** The app on channel `ch`, if it is still connected. */
  private app(ch: number): WebSocket | undefined {
    return this.live("app").find((ws) => {
      const attachment = attachmentOf(ws);
      return attachment?.role === "app" && attachment.ch === ch;
    });
  }

  /** A random nonzero channel number that no connected app holds. */
  private freeChannel(): number {
    const taken = new Set<number>();
    for (const ws of [...this.ctx.getWebSockets("app"), ...this.ctx.getWebSockets("enroll")]) {
      const attachment = attachmentOf(ws);
      if (attachment?.role === "app" || attachment?.role === "enroll") {
        taken.add(attachment.ch);
      }
    }
    const draw = new Uint32Array(1);
    for (;;) {
      crypto.getRandomValues(draw);
      const ch = draw[0] ?? 0;
      if (ch !== 0 && ch <= MAX_CHANNEL && !taken.has(ch)) {
        return ch;
      }
    }
  }
}
