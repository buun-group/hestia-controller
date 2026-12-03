# Brand

Hestia's mark, lockups, icons, share cards and motion. Every file here is written by `pnpm brand` from [`tools/brand`](../../tools/brand); change the numbers there, never a file here by hand.

<p>
  <img src="mark.svg" width="96" alt="The Hestia mark">
  <img src="icons/app-icon-256.png" width="96" alt="The Hestia app icon">
  <img src="motion/loading.svg" width="96" alt="The Hestia mark, loading">
  <img src="motion/refreshing.svg" width="96" alt="The Hestia mark, refreshing">
  <img src="motion/updating.svg" width="96" alt="The Hestia mark, updating">
</p>

## The mark

One module cut in two, with a slot in its top and bottom so it also reads as an H. The two halves are the daemon and the window: two parts of one controller. It is drawn on a 32 unit grid, as Buun Mail's Arrival mark is, in the same amber gradient (`#ffc35c`, `#f18707`, `#b45309`) and ink (`#16141c`).

| Rule | Why |
|---|---|
| Use the gradient mark on light and dark alike; one colour (`mark-mono.svg`, `currentColor`) only where colour cannot show | The gradient carries on both grounds |
| Keep clear space of a quarter of the mark's width around it | So the seam and slots stay legible |
| Never redraw, recolour, rotate or stretch it, and never close the seam | The seam is the idea |
| In the logo the mark is the H: its block is exactly the capital height, then "estia" in Sora SemiBold, outlined. Never write "Hestia" in full beside the mark | The mark reads as the letter |
| The tagline is "Control plane for on-premises infrastructure", in Geist | One line, said the same way everywhere |

## Files

| File | Use |
|---|---|
| `mark.svg`, `mark-mono.svg`, `mark-white.svg`, `mark-black.svg` | The mark alone |
| `lockup.svg`, `lockup-dark.svg` | The logo, the mark as the H, for light and dark grounds |
| `app-icon.svg`, `icons/app-icon-{16 to 1024}.png` | The desktop app icon: the mark on the ink tile |
| `app-icon-maskable.svg`, `icons/icon-maskable-512.png` | For launchers that cut their own shape |
| `favicon.svg`, `favicon.ico`, `icons/favicon-{16,32,48}.png` | The favicon, cropped to the mark |
| `icons/apple-touch-icon.png`, `icons/icon-{192,512}.png`, `site.webmanifest` | Web app icons and manifest |
| `og-image.svg`, `og-image.png` | The Open Graph image, 1200 by 630 |
| `social-preview.svg`, `social-preview.png` | GitHub's social preview, 1280 by 640. Upload it under the repository's Settings, General, Social preview |
| `motion/loading.svg` | Startup, until controllerd answers |
| `motion/refreshing.svg` | A refresh the person asked for |
| `motion/updating.svg` | An action running, and app updates |

The motion files hold still for readers who ask for reduced motion. The window plays the same moves from `crates/client-gpui/src/views/mark.rs`, with the two halves `pnpm brand` writes to `crates/client-gpui/assets/brand`.

## On a web page

```html
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="icon" href="/favicon.ico" sizes="48x48">
<link rel="apple-touch-icon" href="/icons/apple-touch-icon.png">
<link rel="manifest" href="/site.webmanifest">
<meta name="theme-color" content="#16141c">
<meta property="og:title" content="Hestia">
<meta property="og:description" content="Control plane for on-premises infrastructure">
<meta property="og:image" content="https://example.org/og-image.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">
```

Replace the `og:image` address with the site's own; the image must be served from an absolute address.
