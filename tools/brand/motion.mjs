/**
 * The mark in motion, as self-contained SVG files for the README, the docs and the web. The window plays the same three
 * moves in `crates/client-gpui/src/views/mark.rs`; keep the two in step.
 *
 * - Loading: the halves part and close, as two ends of a link finding each other. Startup, connecting.
 * - Refreshing: the halves slide past each other, one up, one down. A manual refresh.
 * - Updating: the right half lifts out through the top and a new one seats from below. An update, a running action.
 *
 * Every file holds still on its resting frame when the reader asks for reduced motion.
 */
import { GRID, gradient, HALVES } from './geometry.mjs'

/** The moves, each with its length and its keyframes for the left and right half. */
export const MOTIONS = {
  loading: {
    title: 'Hestia, loading',
    seconds: 1.6,
    clip: false,
    left: '0%,100%{transform:translateX(-2.6px)}45%,60%{transform:translateX(0)}',
    right: '0%,100%{transform:translateX(2.6px)}45%,60%{transform:translateX(0)}',
  },
  refreshing: {
    title: 'Hestia, refreshing',
    seconds: 1.2,
    clip: false,
    left: '0%,100%{transform:translateY(0)}25%{transform:translateY(-2.4px)}75%{transform:translateY(2.4px)}',
    right: '0%,100%{transform:translateY(0)}25%{transform:translateY(2.4px)}75%{transform:translateY(-2.4px)}',
  },
  updating: {
    title: 'Hestia, updating',
    seconds: 2.4,
    clip: true,
    left: '0%,20%,70%,100%{transform:translateY(0)}35%{transform:translateY(0.8px)}80%{transform:translateY(-0.6px)}',
    right:
      '0%,15%{transform:translateY(0);opacity:1}42%{transform:translateY(-23px);opacity:0}43%{transform:translateY(23px);opacity:0}75%,100%{transform:translateY(0);opacity:1}',
  },
}

/** The easing every move uses, as buun-mail's `--ease-in-out`. */
const EASE = 'cubic-bezier(0.65,0,0.35,1)'

/** One move as an SVG file, `size` pixels square. */
export function motionSvg(name, size = 96) {
  const motion = MOTIONS[name]
  const style =
    `@keyframes l{${motion.left}}@keyframes r{${motion.right}}` +
    `.left{animation:l ${motion.seconds}s ${EASE} infinite}.right{animation:r ${motion.seconds}s ${EASE} infinite}` +
    '@media (prefers-reduced-motion:reduce){.left,.right{animation:none}}'
  const clip = motion.clip ? '<clipPath id="block"><rect x="0" y="5" width="32" height="22"/></clipPath>' : ''
  const body = `<path class="left" d="${HALVES.left}" fill="url(#hm)"/><path class="right" d="${HALVES.right}" fill="url(#hm)"/>`
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${GRID} ${GRID}" width="${size}" height="${size}" role="img" aria-label="${motion.title}">` +
    `<title>${motion.title}</title><style>${style}</style><defs>${gradient('hm')}${clip}</defs>` +
    (motion.clip ? `<g clip-path="url(#block)">${body}</g>` : body) +
    '</svg>'
  )
}
