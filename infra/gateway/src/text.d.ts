/**
 * The install scripts import as text: the `Text` rule in `wrangler.toml` bundles them.
 */

declare module "*.sh" {
  const text: string;
  export default text;
}

declare module "*.ps1" {
  const text: string;
  export default text;
}
