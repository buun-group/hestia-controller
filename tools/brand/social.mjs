/**
 * The share cards: the Open Graph image (1200 by 630) and GitHub's social preview (1280 by 640). The lockup, with the
 * mark as the H, and the tagline set low on the left of the ink ground, a soft amber light from the top left, and the
 * paper grain over all.
 */
import { BOUNDS, colors, LOCKUP_GAP, markBody, outlines, round } from './geometry.mjs'

/** The cards, by file name. */
export const CARDS = { 'og-image': { width: 1200, height: 630 }, 'social-preview': { width: 1280, height: 640 } }

/** The layout, as fractions of the card's height: the margin, the capital height, the tagline's capitals and gap. */
const LAYOUT = { margin: 0.13, cap: 0.13, taglineCap: 0.042, taglineGap: 0.075 }

/** One card as SVG. */
export function cardSvg({ width, height }) {
  const { wordmark, tagline } = outlines
  const margin = height * LAYOUT.margin
  const cap = height * LAYOUT.cap
  const wordScale = cap / wordmark.capHeight
  const unit = cap / BOUNDS.size
  const tagScale = (height * LAYOUT.taglineCap) / tagline.capHeight
  const tagBaseline = height - margin
  const baseline = tagBaseline - height * LAYOUT.taglineCap - height * LAYOUT.taglineGap
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}">` +
    '<defs>' +
    `<radialGradient id="glow" cx="0" cy="0" r="${round(width * 0.75)}" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="${colors.brand}" stop-opacity="0.2"/><stop offset="1" stop-color="${colors.brand}" stop-opacity="0"/></radialGradient>` +
    '<filter id="grain" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency="0.85" numOctaves="3" stitchTiles="stitch"/><feColorMatrix values="0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 0.12 -0.0427"/></filter>' +
    '</defs>' +
    `<rect width="${width}" height="${height}" fill="${colors.ink}"/>` +
    `<rect width="${width}" height="${height}" fill="url(#glow)"/>` +
    `<g transform="translate(${round(margin - BOUNDS.x * unit)} ${round(baseline - (BOUNDS.y + BOUNDS.size) * unit)}) scale(${round(unit)})">${markBody('gradient', 'og')}</g>` +
    `<path transform="translate(${round(margin + cap * (1 + LOCKUP_GAP))} ${round(baseline)}) scale(${round(wordScale)})" d="${wordmark.d}" fill="${colors.paper}"/>` +
    `<path transform="translate(${round(margin)} ${round(tagBaseline)}) scale(${round(tagScale)})" d="${tagline.d}" fill="${colors.paperMuted}"/>` +
    `<rect width="${width}" height="${height}" filter="url(#grain)"/>` +
    '</svg>'
  )
}
