/**
 * Writes the brand kit: every SVG in `assets/brand`, the two halves the window animates, and (with Inkscape on PATH)
 * the PNGs and the favicon. `pnpm brand` runs it; the files it writes are committed, so nobody else needs it.
 */
import { execFileSync } from 'node:child_process'
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { colors, halfSvg, lockupSvg, markSvg, TONES, tileSvg, wordmarkSvg } from './geometry.mjs'
import { MOTIONS, motionSvg } from './motion.mjs'
import { CARDS, cardSvg } from './social.mjs'

const ROOT = fileURLToPath(new URL('../..', import.meta.url))
const OUT = join(ROOT, 'assets', 'brand')
const CLIENT = join(ROOT, 'crates', 'client-gpui', 'assets', 'brand')
/** The app icon's sizes, as every desktop asks for some of them. */
const ICON_SIZES = [16, 32, 64, 128, 256, 512, 1024]
/** The favicon's sizes, packed into one `.ico`. */
const FAVICON_SIZES = [16, 32, 48]

/** Writes one file, making its folder. */
function write(path, contents) {
  mkdirSync(join(path, '..'), { recursive: true })
  writeFileSync(path, contents)
}

/** Whether a command is on PATH. */
function has(command) {
  try {
    execFileSync(command, ['--version'], { stdio: 'ignore' })
    return true
  } catch {
    return false
  }
}

/** Rasterises an SVG to a PNG of the given size. */
function png(svgPath, pngPath, width, height = width) {
  execFileSync('inkscape', [svgPath, '--export-type=png', `--export-filename=${pngPath}`, `--export-width=${width}`, `--export-height=${height}`], {
    stdio: 'ignore',
  })
}

function vectors() {
  for (const tone of TONES) write(join(OUT, tone === 'gradient' ? 'mark.svg' : `mark-${tone}.svg`), markSvg(tone, { size: 128 }))
  write(join(OUT, 'favicon.svg'), markSvg('gradient', { crop: true }))
  write(join(OUT, 'lockup.svg'), lockupSvg({ ground: 'light' }))
  write(join(OUT, 'lockup-dark.svg'), lockupSvg({ ground: 'dark' }))
  write(join(OUT, 'app-icon.svg'), tileSvg(1024))
  write(join(OUT, 'app-icon-maskable.svg'), tileSvg(1024, { maskable: true }))
  for (const name of Object.keys(MOTIONS)) write(join(OUT, 'motion', `${name}.svg`), motionSvg(name))
  for (const [name, size] of Object.entries(CARDS)) write(join(OUT, `${name}.svg`), cardSvg(size))
  write(join(CLIENT, 'hestia-left.svg'), halfSvg('left'))
  write(join(CLIENT, 'hestia-right.svg'), halfSvg('right'))
  write(join(CLIENT, 'wordmark.svg'), wordmarkSvg())
  write(
    join(OUT, 'site.webmanifest'),
    `${JSON.stringify(
      {
        name: 'Hestia',
        short_name: 'Hestia',
        description: 'Control plane for on-premises infrastructure',
        theme_color: colors.ink,
        background_color: colors.ink,
        display: 'standalone',
        icons: [
          { src: 'icons/icon-192.png', sizes: '192x192', type: 'image/png' },
          { src: 'icons/icon-512.png', sizes: '512x512', type: 'image/png' },
          { src: 'icons/icon-maskable-512.png', sizes: '512x512', type: 'image/png', purpose: 'maskable' },
        ],
      },
      null,
      2,
    )}\n`,
  )
}

function bitmaps() {
  if (!has('inkscape')) {
    console.warn('Inkscape is not on PATH, so the PNGs and favicon.ico were left as they were. Install Inkscape 1.x and run pnpm brand again.')
    return
  }
  const icons = join(OUT, 'icons')
  rmSync(icons, { recursive: true, force: true })
  mkdirSync(icons, { recursive: true })
  for (const size of ICON_SIZES) png(join(OUT, 'app-icon.svg'), join(icons, `app-icon-${size}.png`), size)
  png(join(OUT, 'app-icon.svg'), join(icons, 'icon-192.png'), 192)
  png(join(OUT, 'app-icon.svg'), join(icons, 'icon-512.png'), 512)
  png(join(OUT, 'app-icon-maskable.svg'), join(icons, 'icon-maskable-512.png'), 512)
  png(join(OUT, 'app-icon-maskable.svg'), join(icons, 'apple-touch-icon.png'), 180)
  for (const size of FAVICON_SIZES) png(join(OUT, 'favicon.svg'), join(icons, `favicon-${size}.png`), size)
  for (const [name, { width, height }] of Object.entries(CARDS)) png(join(OUT, `${name}.svg`), join(OUT, `${name}.png`), width, height)
  const magick = has('magick') ? 'magick' : has('convert') ? 'convert' : null
  if (magick === null) {
    console.warn('ImageMagick is not on PATH, so favicon.ico was left as it was.')
    return
  }
  execFileSync(magick, [...FAVICON_SIZES.map((size) => join(icons, `favicon-${size}.png`)), join(OUT, 'favicon.ico')])
}

vectors()
bitmaps()
process.stdout.write(`Brand kit written to ${OUT}\n`)
