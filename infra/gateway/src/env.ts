/**
 * The Worker's bindings and secrets, shared by the Worker and the Durable Object.
 */

import type { Hub } from "./hub";

/** What wrangler gives the Worker: the `HUB` Durable Object, the enroll limit and the two secrets the owner sets. */
export interface Env {
  /** The one Durable Object that holds every socket. */
  HUB: DurableObjectNamespace<Hub>;
  /** Counts tries on the enroll path by address. */
  ENROLL_LIMIT: RateLimit;
  /** Lets a daemon register. The owner sets it as a Worker secret. */
  DAEMON_TOKEN?: string;
  /** Lets apps and reporters connect. The owner sets it as a Worker secret. */
  CLIENT_TOKEN?: string;
}
