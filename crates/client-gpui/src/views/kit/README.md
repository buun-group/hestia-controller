# Kit

Parts of `kit.rs`, the small pieces every view is built from. The rules in [the views README](../README.md) apply: colours only from the theme, words only from `copy.rs`, glyphs only through `assets::Icon`.

## Contents

| Path | Purpose |
|---|---|
| `icons.rs` | The icon-led pieces: card headings with an icon, buttons with an icon, a row's icon square, the dashed empty state, the refresh button |
| `skeleton.rs` | Skeleton blocks, lines and rows that pulse slowly while a page waits; still under reduce motion |
| `motion.rs` | `appear`: something new fades in and rises into place once; it simply shows under reduce motion |
