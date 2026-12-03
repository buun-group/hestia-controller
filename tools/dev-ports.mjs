/**
 * The ports `pnpm dev` uses, in one place. controllerd's port is `api.bind` in config.dev.toml and config.demo.toml: change all three together.
 * It is 7421, one above an installed daemon's 7420, so `pnpm dev` never stops or talks to the daemon Hestia installed.
 */
export const DEV_PORTS = [7421]

/** The address the dev window reaches the dev daemon on. Setting it also keeps the window from starting a daemon. */
export const DEV_URL = `http://127.0.0.1:${DEV_PORTS[0]}`
