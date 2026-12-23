/**
 * The Hestia Gateway Worker. It checks the token on each socket upgrade, then hands the socket to the one
 * `Hub` Durable Object. Junk and wrong tokens are answered here, so they cost no Durable Object request.
 */

import { bearer, tokenMatches } from "./auth";
import type { Env } from "./env";
import { installScript } from "./install";
import { OPEN_ROLES, ROLE_PATHS, type Role } from "./protocol";

export { Hub } from "./hub";
export type { Env } from "./env";

/** The name of the single `Hub` instance every socket meets in. */
const HUB_NAME = "hub";

/** The health check path. It never touches the Durable Object. */
const HEALTH_PATH = "/healthz";

/** The one body every refused token gets, so a wrong token and a missing one look the same. */
const UNAUTHORIZED_BODY = "A valid token is needed. Send it as Authorization: Bearer <token>.\n";

/** The header Cloudflare puts the caller's address in. A caller cannot set it. */
const ADDRESS_HEADER = "CF-Connecting-IP";

/** Answers a plain text response. */
function text(status: number, body: string): Response {
  return new Response(body, { status, headers: { "Content-Type": "text/plain; charset=utf-8" } });
}

/** Names the secret the owner still has to set, or `undefined` when both are set. */
function missingSecret(env: Env): string | undefined {
  if (env.DAEMON_TOKEN === undefined || env.DAEMON_TOKEN.length === 0) {
    return "DAEMON_TOKEN";
  }
  if (env.CLIENT_TOKEN === undefined || env.CLIENT_TOKEN.length === 0) {
    return "CLIENT_TOKEN";
  }
  return undefined;
}

/** Finds which role a path is for, or `undefined` for any other path. */
function roleFor(path: string): Role | undefined {
  const roles = Object.keys(ROLE_PATHS) as Role[];
  return roles.find((role) => ROLE_PATHS[role] === path);
}

/** The Worker's entry point. */
export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    if (url.pathname === HEALTH_PATH) {
      return text(200, "ok");
    }
    if (request.method === "GET") {
      const script = installScript(url);
      if (script !== undefined) {
        return script;
      }
    }

    const missing = missingSecret(env);
    if (missing !== undefined) {
      // The name goes to the owner's logs only; strangers learn nothing about the setup.
      console.error(`hestia-gateway: the ${missing} secret is not set`);
      return text(503, "The gateway is not set up yet. Set its secrets as its README says, then try again.\n");
    }

    const role = roleFor(url.pathname);
    if (role === undefined || request.method !== "GET") {
      return text(404, "Not found.\n");
    }
    if (request.headers.get("Upgrade")?.toLowerCase() !== "websocket") {
      return text(426, "This path takes a WebSocket upgrade.\n");
    }

    if (!OPEN_ROLES.has(role)) {
      const expected = role === "daemon" ? env.DAEMON_TOKEN : env.CLIENT_TOKEN;
      const given = bearer(request);
      if (given === undefined || expected === undefined || !(await tokenMatches(given, expected))) {
        return text(401, UNAUTHORIZED_BODY);
      }
    } else {
      // Anyone can reach this path, so one address gets only a few tries before the hub hears of them.
      const { success } = await env.ENROLL_LIMIT.limit({ key: request.headers.get(ADDRESS_HEADER) ?? "" });
      if (!success) {
        return text(429, "Too many tries from this address. Wait a minute, then try again.\n");
      }
    }

    const stub = env.HUB.get(env.HUB.idFromName(HUB_NAME));
    return stub.fetch(request);
  },
} satisfies ExportedHandler<Env>;
