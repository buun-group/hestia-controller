/**
 * The install scripts, served from the gateway so one line on a machine sets it up: `install/reporter.sh` and
 * `install/reporter.ps1` from the repository, bundled at deploy, with the gateway's own address and the release to
 * fetch written in front. They hold no secret: the one-time code in the line does the rest.
 */

import reporterPs1 from "../../../install/reporter.ps1";
import reporterSh from "../../../install/reporter.sh";

/** The path of each script. */
export const INSTALL_PATHS = { sh: "/install.sh", ps1: "/install.ps1" } as const;

/** A release version the app names, such as `0.3.0` or `0.3.0-beta.21`. Anything else is ignored. */
const VERSION = /^\d{1,4}\.\d{1,4}\.\d{1,4}(-beta\.\d{1,4})?$/;

/** The gateway's socket address for a request: `https` becomes `wss`, plain `http` (local runs) becomes `ws`. */
function socketAddress(url: URL): string {
  return `${url.protocol === "http:" ? "ws:" : "wss:"}//${url.host}`;
}

/** The release tag to fetch, from `?v=`, or `undefined` to let the script pick the newest. */
function tagOf(url: URL): string | undefined {
  const version = url.searchParams.get("v");
  return version !== null && VERSION.test(version) ? `v${version}` : undefined;
}

/** The Linux and macOS script, with the gateway and the release set in front of the repository's own. */
function shell(url: URL): string {
  const tag = tagOf(url);
  const body = reporterSh.replace(/^#!.*\n/, "");
  const lines = ["#!/bin/sh", `HESTIA_GATEWAY='${socketAddress(url)}'`];
  if (tag !== undefined) {
    lines.push(`HESTIA_VERSION="\${HESTIA_VERSION:-${tag}}"`);
  }
  return `${lines.join("\n")}\n${body}`;
}

/** The Windows script, with the gateway and the release set in front of the repository's own. */
function powershell(url: URL): string {
  const tag = tagOf(url);
  const lines = [`$HestiaGateway = '${socketAddress(url)}'`];
  if (tag !== undefined) {
    lines.push(`if (-not $env:HESTIA_VERSION) { $env:HESTIA_VERSION = '${tag}' }`);
  }
  return `${lines.join("\n")}\n${reporterPs1}`;
}

/** Answers an install script for `url`'s path, or `undefined` when the path is not one. */
export function installScript(url: URL): Response | undefined {
  const headers = { "Content-Type": "text/plain; charset=utf-8", "Cache-Control": "no-store" };
  if (url.pathname === INSTALL_PATHS.sh) {
    return new Response(shell(url), { headers });
  }
  if (url.pathname === INSTALL_PATHS.ps1) {
    return new Response(powershell(url), { headers });
  }
  return undefined;
}
