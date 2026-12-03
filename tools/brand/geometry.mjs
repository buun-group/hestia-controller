/**
 * The Split mark: one module cut in two, a slot in its top and its bottom so it also reads as an H. Drawn once here on
 * a 32 unit grid, as buun-mail's Arrival mark is; every SVG and PNG in `assets/brand` and the two halves the window
 * animates are built from these numbers.
 */
import { readFileSync } from 'node:fs'

/** The grid the mark is drawn on. */
export const GRID = 32

/** The brand colours, as buun-mail's `tokens.ts`. */
export const colors = {
  /** Buun orange, the gradient's middle stop. */
  brand: '#f18707',
  /** The gradient's light and deep stops. */
  light: '#ffc35c',
  deep: '#b45309',
  /** Text and grounds on light; the app tile. */
  ink: '#16141c',
  /** Text on dark. */
  paper: '#f5f5f4',
  /** Quiet text on dark. */
  paperMuted: '#a3a09a',
}

/**
 * The two halves. The block runs 5 to 27 with corners of 5.5; the slots are 5 wide and 7.5 deep; the seam between the
 * halves is 1.4 wide, so each half meets the slot's arc at x = 15.3 or 16.7, 2.4 below or above its centre.
 */
export const HALVES = {
  left: 'M10.5 5H13.5V10A2.5 2.5 0 0 0 15.3 12.4V19.6A2.5 2.5 0 0 0 13.5 22V27H10.5A5.5 5.5 0 0 1 5 21.5V10.5A5.5 5.5 0 0 1 10.5 5Z',
  right: 'M21.5 5H18.5V10A2.5 2.5 0 0 1 16.7 12.4V19.6A2.5 2.5 0 0 1 18.5 22V27H21.5A5.5 5.5 0 0 0 27 21.5V10.5A5.5 5.5 0 0 0 21.5 5Z',
}

/** The part of the grid the mark fills, for files that crop to it (the favicon, small icons). */
export const BOUNDS = { x: 5, y: 5, size: 22 }

/** How a mark is coloured: the amber gradient, one colour that follows the text, or plain white or black. */
export const TONES = ['gradient', 'mono', 'white', 'black']

/** Rounds to two places, so generated files stay short and stable. */
export const round = (value) => Math.round(value * 100) / 100

/** The gradient, across the whole block so the left half runs light and the right half deep. */
export function gradient(id) {
  return `<linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="5" y1="5" x2="27" y2="27"><stop offset="0" stop-color="${colors.light}"/><stop offset="0.55" stop-color="${colors.brand}"/><stop offset="1" stop-color="${colors.deep}"/></linearGradient>`
}

const fillFor = (tone, id) => ({ gradient: `url(#${id})`, mono: 'currentColor', white: '#fff', black: '#000' })[tone]

/** The mark's drawing on the 32 grid, without the `<svg>`. `id` keeps the gradient unique within one document. */
export function markBody(tone = 'gradient', id = 'hm') {
  const fill = fillFor(tone, id)
  const defs = tone === 'gradient' ? `<defs>${gradient(id)}</defs>` : ''
  return `${defs}<path class="left" d="${HALVES.left}" fill="${fill}"/><path class="right" d="${HALVES.right}" fill="${fill}"/>`
}

/** A standalone mark. `crop` trims the grid's margin, for icons where every pixel counts. */
export function markSvg(tone = 'gradient', { size = GRID, crop = false } = {}) {
  const box = crop ? `${BOUNDS.x} ${BOUNDS.y} ${BOUNDS.size} ${BOUNDS.size}` : `0 0 ${GRID} ${GRID}`
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}" width="${size}" height="${size}" role="img" aria-label="Hestia"><title>Hestia</title>${markBody(tone)}</svg>`
}

/**
 * One half alone on the full grid, for the window: both halves stack in one box and move apart when animated. Drawn
 * large because GPUI rasterises an SVG at its own size and scales the bitmap.
 */
export function halfSvg(side) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${GRID} ${GRID}" width="256" height="256"><defs>${gradient('hm')}</defs><path d="${HALVES[side]}" fill="url(#hm)"/></svg>`
}

/** How much of an app tile the mark's grid fills, and the tile's corner radius, as fractions of the tile. */
export const TILE = { markScale: 0.78, radius: 0.225, maskableMarkScale: 0.58 }

/**
 * An app icon: the mark on a rounded ink tile with a faint light along its top edge. `maskable` fills the square and
 * keeps the mark in the safe zone, for launchers that cut their own shape.
 */
export function tileSvg(size, { maskable = false } = {}) {
  const scale = maskable ? TILE.maskableMarkScale : TILE.markScale
  const markSize = size * scale
  const offset = round((size - markSize) / 2)
  const radius = maskable ? 0 : round(size * TILE.radius)
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${size} ${size}" width="${size}" height="${size}">` +
    `<defs><linearGradient id="tile" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#211e29"/><stop offset="1" stop-color="${colors.ink}"/></linearGradient></defs>` +
    `<rect width="${size}" height="${size}" rx="${radius}" fill="url(#tile)"/>` +
    `<rect x="0.5" y="0.5" width="${size - 1}" height="${size - 1}" rx="${radius}" fill="none" stroke="#fff" stroke-opacity="0.08"/>` +
    `<g transform="translate(${offset} ${offset}) scale(${round(markSize / GRID)})">${markBody('gradient', `t${size}`)}</g></svg>`
  )
}

/** The outlined words, from `outlines.json` (Geist, drawn at `em` with the baseline at y = 0). */
export const outlines = readOutlines()

function readOutlines() {
  const file = new URL('./outlines.json', import.meta.url)
  let parsed
  try {
    parsed = JSON.parse(readFileSync(file, 'utf8'))
  } catch (error) {
    throw new Error(`Could not read ${file.pathname}: ${error.message}. Make it again with python3 tools/brand/outline.py > tools/brand/outlines.json`)
  }
  for (const key of ['wordmark', 'tagline']) {
    const line = parsed?.[key]
    if (typeof line?.d !== 'string' || typeof line.width !== 'number' || typeof line.capHeight !== 'number' || typeof line.top !== 'number') {
      throw new Error(`outlines.json has no usable "${key}". Make it again with python3 tools/brand/outline.py > tools/brand/outlines.json`)
    }
  }
  return parsed
}

/** The gap between the mark and "estia", as a fraction of the capital height, so the mark reads as the word's H. */
export const LOCKUP_GAP = 0.1

/**
 * The lockup: the mark standing in for the H, its block exactly the capital height, then "estia" in Sora SemiBold.
 * Drawn in the outlines' units, baseline at y = 0. `ground` picks the word's ink.
 */
export function lockupSvg({ ground = 'light', height = 48 } = {}) {
  const { wordmark } = outlines
  const cap = wordmark.capHeight
  const unit = cap / BOUNDS.size
  const textX = round(cap * (1 + LOCKUP_GAP))
  const top = Math.min(-cap, wordmark.top)
  const width = round(textX + wordmark.width)
  const ink = ground === 'light' ? colors.ink : colors.paper
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 ${round(top)} ${width} ${round(-top)}" height="${height}" width="${round((width / -top) * height)}" role="img" aria-label="Hestia"><title>Hestia</title>` +
    `<g transform="translate(${round(-BOUNDS.x * unit)} ${round(-(BOUNDS.y + BOUNDS.size) * unit)}) scale(${round(unit)})">${markBody('gradient', 'lk')}</g>` +
    `<path transform="translate(${textX} 0)" d="${wordmark.d}" fill="${ink}"/></svg>`
  )
}

/**
 * "estia" alone for the window, framed like the mark's grid: as tall as the mark's box, its baseline on the block's
 * bottom edge, so the two sit side by side at one height. GPUI tints it with the text colour.
 */
export function wordmarkSvg() {
  const { wordmark } = outlines
  const unit = wordmark.capHeight / BOUNDS.size
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 ${round(-(BOUNDS.y + BOUNDS.size) * unit)} ${round(wordmark.width)} ${round(GRID * unit)}"><path d="${wordmark.d}" fill="#000"/></svg>`
}
