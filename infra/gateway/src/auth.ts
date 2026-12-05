/**
 * Bearer token checks for the Worker, in constant time.
 */

/** The scheme the `Authorization` header must carry. */
const BEARER_PREFIX = "Bearer ";

/** The digest both sides are hashed with, so the compare always runs over the same length. */
const DIGEST = "SHA-256";

/** Reads the token from an `Authorization: Bearer <token>` header, or answers `undefined`. */
export function bearer(request: Request): string | undefined {
  const header = request.headers.get("Authorization");
  if (header === null || !header.startsWith(BEARER_PREFIX)) {
    return undefined;
  }
  const token = header.slice(BEARER_PREFIX.length).trim();
  return token.length > 0 ? token : undefined;
}

/**
 * Answers whether `given` equals `expected`, in time that does not depend on where they differ.
 * Both are hashed first, so their lengths leak nothing either.
 */
export async function tokenMatches(given: string, expected: string): Promise<boolean> {
  const encoder = new TextEncoder();
  const [a, b] = await Promise.all([
    crypto.subtle.digest(DIGEST, encoder.encode(given)),
    crypto.subtle.digest(DIGEST, encoder.encode(expected)),
  ]);
  const left = new Uint8Array(a);
  const right = new Uint8Array(b);
  let diff = left.length ^ right.length;
  for (let i = 0; i < left.length; i += 1) {
    diff |= (left[i] ?? 0) ^ (right[i] ?? 0);
  }
  return diff === 0;
}
