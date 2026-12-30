// Things the mascot holds or stands next to. Same path commands as the frog, so they work in every format.
import { INK, type Shape, oval } from '../src/frog.ts'

const move = (d: string, x: number, y: number, s = 1) => {
  let first = true
  return d.replace(/[MLCQZ]|-?[\d.]+/g, (t) => {
    if (/[A-Z]/.test(t)) return ((first = true), t)
    const v = Math.round((Number(t) * s + (first ? x : y)) * 10) / 10
    first = !first
    return `${v} `
  })
}
export const put = (shapes: Shape[], x: number, y: number, s = 1): Shape[] => shapes.map((p) => ({ ...p, d: move(p.d, x, y, s), w: p.w && p.w * s }))

export const drop: Shape[] = [
  { d: 'M0 -34C20 -4 28 8 28 22C28 38 14 48 0 48C-14 48 -28 38 -28 22C-28 8 -20 -4 0 -34Z', fill: '#6CC8FF', stroke: INK, w: 9 },
  { d: 'M-12 18Q-12 32 0 36', stroke: '#E3F6FF', w: 6 },
]
export const flame: Shape[] = [
  { d: 'M0 -120C10 -70 60 -50 60 10C60 50 30 72 0 72C-30 72 -60 50 -60 10C-60 -20 -40 -30 -34 -62C-20 -52 -14 -44 -12 -34C-2 -56 2 -90 0 -120Z', fill: '#FF7A2F', stroke: INK, w: 10 },
  { d: 'M2 -46C8 -20 34 -10 34 20C34 46 18 62 0 62C-18 62 -34 46 -34 20C-34 4 -24 -4 -20 -20C-10 -12 -6 -8 -4 -2C0 -14 4 -28 2 -46Z', fill: '#FFD23F' },
]
export const steam: Shape[] = [oval(0, 0, 26, 20), oval(30, -16, 30, 24), oval(64, -8, 22, 18)].flatMap((d): Shape[] => [{ d, fill: INK, stroke: INK, w: 12 }]).concat(
  [oval(0, 0, 26, 20), oval(30, -16, 30, 24), oval(64, -8, 22, 18)].map((d) => ({ d, fill: '#FFFFFF' })),
)
export const pan: Shape[] = [
  { d: 'M-30 0L-120 30', stroke: INK, w: 34 },
  { d: 'M-30 0L-120 30', stroke: '#6B4F3A', w: 20 },
  { d: 'M-40 -14L140 -14C138 26 100 40 50 40C0 40 -38 26 -40 -14Z', fill: '#2A2A3B', stroke: INK, w: 11 },
  { d: 'M-36 -14L136 -14', stroke: '#6E7080', w: 8 },
]
export const glass: Shape[] = [
  { d: 'M34 36L86 96', stroke: INK, w: 34 },
  { d: 'M34 36L86 96', stroke: '#8B5CF6', w: 20 },
  { d: oval(0, 0, 58), fill: '#CFEFFF', stroke: INK, w: 30, o: 1 },
  { d: oval(0, 0, 58), stroke: '#FBBF24', w: 14 },
  { d: 'M-34 -14Q-26 -36 -4 -38', stroke: '#FFFFFF', w: 9 },
]
export const pad: Shape[] = [
  { d: 'M-96 -40C-70 -56 -40 -44 -30 -36L30 -36C40 -44 70 -56 96 -40C124 -8 134 46 114 66C92 78 66 40 46 26L-46 26C-66 40 -92 78 -114 66C-134 46 -124 -8 -96 -40Z', fill: '#2A2A3B', stroke: INK, w: 12 },
  { d: 'M-70 -22L-70 10M-86 -6L-54 -6', stroke: '#F4F4FA', w: 11 },
  { d: oval(56, -4, 8), fill: '#B6F52B' },
  { d: oval(78, -20, 8), fill: '#F87171' },
  { d: oval(98, -2, 8), fill: '#6CC8FF' },
  { d: oval(78, 14, 8), fill: '#FBBF24' },
]
export const bubble: Shape[] = [
  { d: 'M-80 -46C-80 -70 -66 -80 -46 -80L66 -80C88 -80 100 -70 100 -46L100 -4C100 20 88 30 66 30L-10 30L-46 64L-40 30L-46 30C-68 30 -80 20 -80 -4Z', fill: '#FFFFFF', stroke: INK, w: 11 },
]
export const dots = [-36, 10, 56].map((x): Shape => ({ d: oval(x, -24, 13), fill: '#5B5E6E' }))
export const halo: Shape[] = [
  { d: oval(0, 0, 84, 22), stroke: INK, w: 26 },
  { d: oval(0, 0, 84, 22), stroke: '#FFD23F', w: 13 },
]
export const popcorn: Shape[] = [
  ...[[-44, -72, 24], [-10, -92, 28], [28, -80, 26], [52, -62, 20], [-20, -62, 24], [16, -58, 24]].flatMap(([x, y, r]): Shape[] => [{ d: oval(x, y, r), fill: '#FFF3C4', stroke: INK, w: 9 }]),
  { d: 'M-72 -48L72 -48L52 88L-52 88Z', fill: '#F4F4FA', stroke: INK, w: 11 },
  { d: 'M-44 -44L-34 84L-14 84L-16 -44ZM16 -44L14 84L34 84L44 -44Z', fill: '#F87171' },
]
export const note: Shape[] = [
  { d: 'M0 0L0 -70L46 -82L46 -14', stroke: INK, w: 20 },
  { d: 'M0 0L0 -70L46 -82L46 -14', stroke: '#B6F52B', w: 9 },
  { d: oval(-12, 2, 18, 14), fill: '#B6F52B', stroke: INK, w: 8 },
  { d: oval(34, -12, 18, 14), fill: '#B6F52B', stroke: INK, w: 8 },
]
export const confetti: Shape[] = [[10, 20, '#F87171'], [70, -30, '#FBBF24'], [130, 0, '#6CC8FF'], [380, -20, '#8B5CF6'], [450, 10, '#B6F52B'], [500, 70, '#F87171'], [0, 110, '#8B5CF6'], [40, 190, '#B6F52B'], [505, 170, '#FBBF24'], [-10, 270, '#6CC8FF'], [520, 270, '#8B5CF6']].map(
  ([x, y, fill], i): Shape => {
    const [a, b] = [i % 2 ? 11 : 7, i % 3 ? 9 : 14]
    return { d: `M${+x - a} ${+y - b}L${+x + a} ${+y - b + 5}L${+x + a - 4} ${+y + b}L${+x - a - 3} ${+y + b - 5}Z`, fill: String(fill), stroke: INK, w: 6 }
  },
)
export const brain: Shape[] = [
  { d: 'M-70 24C-96 14 -92 -28 -62 -30C-60 -60 -16 -70 0 -50C16 -70 60 -60 62 -30C92 -28 96 14 70 24C50 40 -50 40 -70 24Z', fill: '#FF9BB3', stroke: INK, w: 12 },
  { d: 'M0 -48C-10 -26 10 -10 0 28M-60 -28C-40 -30 -34 -14 -44 0M-20 -52C-30 -40 -26 -26 -14 -24M-76 12C-60 0 -40 6 -34 20M60 -28C40 -30 34 -14 44 0M22 -52C32 -40 26 -26 14 -24M76 12C60 0 40 6 34 20', stroke: '#D9577B', w: 7 },
]
