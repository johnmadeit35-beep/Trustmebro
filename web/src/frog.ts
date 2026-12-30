/** The mascot, drawn from code. The dashboard, the stickers and the meme cards all use this one drawing. */

export type Shape = { d: string; fill?: string; stroke?: string; w?: number; o?: number }
export type Layer = { id: string; shapes: Shape[]; pivot?: [number, number] }
export type Hand = 'open' | 'fist' | 'thumb' | 'point'
/** Where a hand is, how it is turned (degrees, 0 = fingers up) and what it does. */
export type Arm = { at: [number, number]; turn?: number; hand?: Hand; bend?: [number, number] }
export type Look = {
  glasses?: 'on' | 'down' | 'up' | 'off'
  eyes?: 'open' | 'half' | 'wide' | 'squint' | 'shut' | 'dead' | 'spiral' | 'side' | 'blank'
  mouth?: 'smirk' | 'smile' | 'laugh' | 'frown' | 'flat' | 'o' | 'wobble' | 'teeth' | 'tongue' | 'yawn'
  brows?: 'angry' | 'sad' | 'up' | 'one'
  skin?: 'green' | 'grey' | 'red' | 'bone' | 'ghost'
  left?: Arm
  right?: Arm
  hat?: 'chef' | 'headset' | 'party' | 'crown' | 'detective'
  tears?: boolean
  sweat?: boolean
  body?: boolean
}

export const INK = '#0B0C12'
const SKIN = {
  green: { base: '#A4E323', light: '#D3FF78', shade: '#6DB010', dark: '#35610A' },
  grey: { base: '#A9ADB8', light: '#CFD3DC', shade: '#7C808D', dark: '#4A4D58' },
  red: { base: '#FF6A4D', light: '#FFB199', shade: '#C93A24', dark: '#6E1408' },
  bone: { base: '#F2EFE6', light: '#FFFFFF', shade: '#CFC9B8', dark: '#6B6557' },
  ghost: { base: '#9BE8E0', light: '#D8FFFB', shade: '#5DB4AC', dark: '#1F5A55' },
}

const n = (x: number) => Math.round(x * 10) / 10
/** Ellipse as four curves, so every drawing is made of the same few path commands. */
export function oval(x: number, y: number, rx: number, ry = rx): string {
  const [a, b] = [rx * 0.5523, ry * 0.5523]
  const c = (...p: number[]) => `C${p.map(n).join(' ')}`
  return (
    `M${n(x - rx)} ${n(y)}` +
    c(x - rx, y - b, x - a, y - ry, x, y - ry) +
    c(x + a, y - ry, x + rx, y - b, x + rx, y) +
    c(x + rx, y + b, x + a, y + ry, x, y + ry) +
    c(x - a, y + ry, x - rx, y + b, x - rx, y) +
    'Z'
  )
}
const line = (pts: [number, number][]) => pts.map(([x, y], i) => `${i ? 'L' : 'M'}${n(x)} ${n(y)}`).join('')
/** Mirrors a path left to right around the middle of the 512 canvas. */
export const flip = (d: string) => {
  let x = true
  return d.replace(/[MLCQZ]|-?[\d.]+/g, (t) => {
    if (/[A-Z]/.test(t)) return ((x = true), t)
    const v = x ? String(n(512 - Number(t))) : t
    x = !x
    return `${v} `
  })
}
const both = (d: string, s: Omit<Shape, 'd'>): Shape[] => [{ d, ...s }, { d: flip(d), ...s }]
/** One outline around several overlapping shapes. */
const joined = (ds: string[], fill: string, w = 14): Shape[] => [
  ...ds.map((d) => ({ d, fill: INK, stroke: INK, w })),
  ...ds.map((d) => ({ d, fill })),
]

function hand({ at: [x, y], turn = 0, hand = 'open' }: Arm, c: (typeof SKIN)['green']): Shape[] {
  const r = (turn * Math.PI) / 180
  const p = (dx: number, dy: number): [number, number] => [x + dx * Math.cos(r) - dy * Math.sin(r), y + dx * Math.sin(r) + dy * Math.cos(r)]
  const finger = (to: [number, number], from: [number, number] = [0, 0]) => ({ d: line([p(...from), p(...to)]), tip: oval(...p(...to), 15) })
  const f =
    hand === 'open'
      ? [finger([-42, -22]), finger([-18, -56]), finger([18, -58]), finger([44, -26])]
      : hand === 'thumb'
        ? [finger([-4, -62], [-16, -10])]
        : hand === 'point'
          ? [finger([0, -74], [0, -10])]
          : []
  const palm = hand === 'open' ? [oval(...p(0, 0), 32)] : [oval(...p(-8, 0), 31, 29), oval(...p(14, 2), 28, 27)]
  const knuckles = hand === 'open' ? [] : [-12, 2, 16].map((dy) => ({ d: line([p(18, dy - 3), p(38, dy - 1)]), stroke: c.dark, w: 5 }))
  return [
    ...f.flatMap((f) => [
      { d: f.d, stroke: INK, w: 38 },
      { d: f.tip, fill: INK, stroke: INK, w: 14 },
    ]),
    ...palm.map((d) => ({ d, fill: INK, stroke: INK, w: 14 })),
    ...f.flatMap((f) => [
      { d: f.d, stroke: c.base, w: 24 },
      { d: f.tip, fill: c.base },
    ]),
    ...palm.map((d) => ({ d, fill: c.base })),
    ...f.map((f) => ({ d: f.tip, fill: c.light, o: 0.45 })),
    ...knuckles,
  ]
}

function arm(a: Arm, side: 1 | -1, c: (typeof SKIN)['green']): Shape[] {
  const [sx, sy] = [256 + side * 150, 470]
  const [hx, hy] = a.at
  const [bx, by] = a.bend ?? [256 + side * 225, Math.max(hy + 60, 400)]
  const at = (t: number): [number, number] => [
    (1 - t) ** 2 * sx + 2 * t * (1 - t) * bx + t * t * hx,
    (1 - t) ** 2 * sy + 2 * t * (1 - t) * by + t * t * hy,
  ]
  const sleeve = `M${sx} ${sy}Q${n(bx)} ${n(by)} ${n(hx)} ${n(hy)}`
  return [
    { d: sleeve, stroke: INK, w: 72 },
    { d: sleeve, stroke: '#1D1D2A', w: 58 },
    { d: line([at(0.8), at(0.93)]), stroke: '#F4F4FA', w: 52 },
    { d: line([at(0.8), at(0.82)]), stroke: INK, w: 60 },
    ...hand(a, c),
  ]
}

export function frog(look: Look = {}): Layer[] {
  const { glasses = 'on', eyes = 'half', mouth = 'smirk', brows, skin = 'green', left, right, hat, tears, sweat, body = true } = look
  const c = SKIN[skin]
  const layers: Layer[] = []
  const add = (id: string, shapes: Shape[], pivot?: [number, number]) => shapes.length && layers.push({ id, shapes, pivot })

  if (body)
    add('body', [
      { d: 'M58 520C60 428 112 378 196 352L316 352C400 378 452 428 454 520Z', fill: '#1D1D2A', stroke: INK, w: 14 },
      { d: 'M196 344L256 500L316 344Z', fill: '#F4F4FA', stroke: INK, w: 8 },
      { d: 'M242 384L270 384L290 486L256 520L222 486Z', fill: '#7C4DF0', stroke: INK, w: 8 },
      { d: 'M256 392L270 392L288 484L256 516Z', fill: '#5B2BD1', o: 0.55 },
      { d: 'M232 352L280 352L270 390L242 390Z', fill: '#9B78FA', stroke: INK, w: 8 },
      ...both('M196 344L160 372L184 418L168 432L248 520L256 500Z', { fill: '#2A2A3B', stroke: INK, w: 8 }),
      { d: 'M352 446L392 440L388 458L356 462Z', fill: '#8B5CF6', stroke: INK, w: 5 },
    ], [256, 512])

  const face: Shape[] = [
    ...joined([oval(256, 226, 172, 122), oval(164, 128, 64, 60), oval(348, 128, 64, 60)], c.base),
    { d: 'M92 214C96 316 176 348 256 348C336 348 416 316 420 214C406 300 330 326 256 326C182 326 106 300 92 214Z', fill: c.shade, o: 0.75 },
    { d: 'M110 250Q256 330 402 250C388 306 322 334 256 334C190 334 124 306 110 250Z', fill: c.light },
    { d: 'M118 104C124 84 144 74 160 74C142 84 130 96 126 114Z', fill: '#FFFFFF', o: 0.55 },
    { d: 'M302 104C308 84 328 74 344 74C326 84 314 96 310 114Z', fill: '#FFFFFF', o: 0.55 },
    ...both(oval(238, 206, 6, 5), { fill: c.dark }),
    ...both(oval(122, 236, 22, 13), { fill: skin === 'green' ? '#FF8FA3' : c.shade, o: 0.38 }),
    { d: oval(236, 126, 9, 6), fill: c.shade, o: 0.6 },
    { d: oval(262, 114, 6, 4), fill: c.shade, o: 0.6 },
    { d: oval(280, 132, 7, 5), fill: c.shade, o: 0.6 },
  ]
  add('head', face, [256, 330])

  const see = glasses !== 'on'
  if (see) {
    const s: Shape[] = []
    for (const x of [164, 348]) {
      const [y, ball] = [126, oval(x, 126, 46, 44)]
      if (eyes === 'dead') {
        s.push({ d: ball, fill: skin === 'bone' ? '#15151D' : '#FFFFFF', stroke: INK, w: 9 })
        if (skin !== 'bone') s.push({ d: `M${x - 20} ${y - 20}L${x + 20} ${y + 20}M${x + 20} ${y - 20}L${x - 20} ${y + 20}`, stroke: INK, w: 12 })
        else s.push({ d: oval(x + 8, y - 8, 8), fill: '#B6F52B' })
        continue
      }
      if (eyes === 'shut') {
        s.push({ d: `M${x - 40} ${y + 6}Q${x} ${y - 34} ${x + 40} ${y + 6}`, stroke: INK, w: 13 })
        continue
      }
      s.push({ d: ball, fill: '#FFFFFF', stroke: INK, w: 9 })
      if (eyes === 'spiral') {
        const pts = Array.from({ length: 46 }, (_, i): [number, number] => {
          const [a, r] = [i * 0.42, 4 + i * 0.8]
          return [x + Math.cos(a) * r, y + Math.sin(a) * r]
        })
        s.push({ d: line(pts), stroke: '#7C4DF0', w: 6 })
        continue
      }
      if (eyes === 'blank') {
        s.push({ d: oval(x, y, 7), fill: INK })
        continue
      }
      const dx = eyes === 'side' ? 20 : 0
      const r = eyes === 'wide' ? 10 : 20
      s.push({ d: oval(x + dx, y + (eyes === 'half' || eyes === 'side' ? 8 : 0), r, r * 1.15), fill: INK })
      if (eyes !== 'wide') s.push({ d: oval(x + dx - 6, y - 1, 6), fill: '#FFFFFF' })
      const lid = eyes === 'half' || eyes === 'side' ? 0 : eyes === 'squint' ? 14 : null
      if (lid !== null) {
        s.push({ d: `M${x - 52} ${y + lid - 6}C${x - 52} ${y - 62} ${x + 52} ${y - 62} ${x + 52} ${y + lid - 6}Z`, fill: c.base })
        s.push({ d: `M${x - 46} ${y + lid - 6}L${x + 46} ${y + lid - 6}`, stroke: INK, w: 9 })
      }
      if (eyes === 'squint') {
        s.push({ d: `M${x - 52} ${y + 22}C${x - 40} ${y + 56} ${x + 40} ${y + 56} ${x + 52} ${y + 22}Z`, fill: c.base })
        s.push({ d: `M${x - 44} ${y + 24}L${x + 44} ${y + 24}`, stroke: INK, w: 9 })
      }
    }
    add('eyes', s, [256, 126])
  }

  const dark = '#3B0B1E'
  const m: Shape[] =
    skin === 'bone'
      ? [
          { d: 'M150 262Q256 318 362 262L352 296Q256 344 160 296Z', fill: '#FFFFFF', stroke: INK, w: 9 },
          ...[186, 210, 233, 256, 279, 302, 326].map((x) => ({ d: `M${x} ${n(276 + 16 * (1 - Math.abs(x - 256) / 106))}L${x} ${n(302 + 16 * (1 - Math.abs(x - 256) / 106))}`, stroke: INK, w: 6 })),
        ]
      : {
          smirk: [
            { d: 'M136 246C196 294 296 296 372 232', stroke: INK, w: 11 },
            { d: 'M360 220C374 224 382 236 380 250', stroke: INK, w: 9 },
          ],
          smile: [
            { d: 'M126 244Q256 328 386 244', stroke: INK, w: 11 },
            { d: 'M116 252Q118 238 132 234', stroke: INK, w: 9 },
            { d: 'M396 252Q394 238 380 234', stroke: INK, w: 9 },
          ],
          laugh: [
            { d: 'M128 236Q256 262 384 236C380 322 318 346 256 346C194 346 132 322 128 236Z', fill: dark, stroke: INK, w: 11 },
            { d: 'M150 244Q256 266 362 244L356 262Q256 284 156 262Z', fill: '#FFFFFF' },
            { d: 'M186 318C200 292 312 292 326 318C310 336 284 341 256 341C228 341 202 336 186 318Z', fill: '#FF6B8B' },
          ],
          frown: [{ d: 'M162 292Q256 226 350 292', stroke: INK, w: 11 }],
          flat: [{ d: 'M158 266L354 266', stroke: INK, w: 11 }],
          o: [{ d: oval(256, 280, 30, 36), fill: dark, stroke: INK, w: 11 }],
          wobble: [{ d: 'M150 274C172 246 196 292 222 270C246 250 268 294 294 270C316 250 338 290 362 262', stroke: INK, w: 11 }],
          teeth: [
            { d: 'M146 242Q256 266 366 242Q360 312 256 316Q152 312 146 242Z', fill: '#FFFFFF', stroke: INK, w: 11 },
            { d: 'M154 280Q256 296 358 280', stroke: INK, w: 6 },
            ...[186, 221, 256, 291, 326].map((x) => ({ d: `M${x} 254L${x} 308`, stroke: INK, w: 6 })),
          ],
          tongue: [
            { d: 'M126 244Q256 328 386 244', stroke: INK, w: 11 },
            { d: 'M236 282C236 330 244 352 266 352C290 352 298 326 296 274Z', fill: '#FF6B8B', stroke: INK, w: 9 },
            { d: 'M266 290L267 326', stroke: '#C73A5E', w: 5 },
          ],
          yawn: [
            { d: oval(256, 286, 52, 46), fill: dark, stroke: INK, w: 11 },
            { d: oval(256, 312, 32, 16), fill: '#FF6B8B' },
          ],
        }[mouth]
  add('mouth', m, [256, 270])

  if (tears)
    add('tears', both('M120 176C108 220 106 262 118 318C126 350 176 356 182 320C174 268 180 220 192 178Z', { fill: '#6CC8FF', stroke: '#2C7FC4', w: 6, o: 0.95 }).concat(
      both('M142 190C134 230 134 270 142 312', { stroke: '#E3F6FF', w: 8, o: 0.9 }),
    ), [256, 180])

  if (glasses !== 'off') {
    const dy = { on: 0, down: 62, up: -90, off: 0 }[glasses]
    const y = (v: number) => n(v + dy)
    const lens = `M92 ${y(112)}C92 ${y(98)} 100 ${y(94)} 112 ${y(94)}L232 ${y(98)}C244 ${y(99)} 250 ${y(106)} 249 ${y(118)}C246 ${y(170)} 214 ${y(194)} 172 ${y(194)}C124 ${y(194)} 94 ${y(164)} 92 ${y(112)}Z`
    add('glasses', [
      { d: `M236 ${y(116)}Q256 ${y(100)} 276 ${y(116)}`, stroke: INK, w: 18 },
      { d: `M94 ${y(108)}L74 ${y(120)}`, stroke: INK, w: 16 },
      { d: `M418 ${y(108)}L438 ${y(120)}`, stroke: INK, w: 16 },
      ...both(lens, { fill: '#12121B', stroke: INK, w: 12 }),
      { d: `M116 ${y(108)}L156 ${y(108)}L124 ${y(160)}C112 ${y(146)} 108 ${y(126)} 116 ${y(108)}Z`, fill: '#8B5CF6', o: 0.75 },
      { d: `M172 ${y(108)}L190 ${y(108)}L148 ${y(178)}L136 ${y(170)}Z`, fill: '#A78BFA', o: 0.55 },
      { d: `M288 ${y(108)}L328 ${y(108)}L290 ${y(168)}C278 ${y(152)} 270 ${y(134)} 270 ${y(118)}Z`, fill: '#8B5CF6', o: 0.75 },
      { d: `M344 ${y(108)}L362 ${y(108)}L318 ${y(180)}L305 ${y(174)}Z`, fill: '#A78BFA', o: 0.55 },
    ], [256, 140 + dy])
  }

  const b = glasses === 'on' ? 80 : 68
  if (brows)
    add('brows', {
      angry: both(`M112 ${b - 14}L212 ${b + 26}`, { stroke: INK, w: 16 }),
      sad: both(`M116 ${b + 22}L206 ${b - 12}`, { stroke: INK, w: 16 }),
      up: both(`M118 ${b - 4}Q164 ${b - 44} 210 ${b - 4}`, { stroke: INK, w: 14 }),
      one: [
        { d: `M118 ${b + 12}L208 ${b + 16}`, stroke: INK, w: 14 },
        { d: `M300 ${b - 14}Q348 ${b - 58} 396 ${b - 16}`, stroke: INK, w: 14 },
      ],
    }[brows], [256, b])

  if (sweat)
    add('sweat', [
      { d: 'M432 118C454 152 462 168 462 184C462 200 448 210 434 210C420 210 408 200 408 184C408 168 418 150 432 118Z', fill: '#6CC8FF', stroke: INK, w: 9 },
      { d: 'M424 176Q424 192 436 196', stroke: '#E3F6FF', w: 6 },
    ], [434, 160])

  if (hat) add('hat', HATS[hat], [256, 90])
  if (left) add('left', arm(left, -1, c), [106, 470])
  if (right) add('right', arm(right, 1, c), [406, 470])
  return layers
}

const HATS: Record<NonNullable<Look['hat']>, Shape[]> = {
  chef: [
    ...joined([oval(196, 22, 50, 42), oval(256, 2, 58, 48), oval(316, 22, 50, 42), 'M188 26L324 26L316 86L196 86Z'], '#F7F7FB'),
    { d: 'M222 34L226 72M256 30L256 72M290 34L286 72', stroke: '#C9CAD6', w: 6 },
    { d: 'M190 72L322 72L318 96L194 96Z', fill: '#E4E5EE', stroke: INK, w: 9 },
  ],
  headset: [
    { d: 'M84 176C76 28 436 28 428 176', stroke: INK, w: 34 },
    { d: 'M84 176C76 28 436 28 428 176', stroke: '#2A2A3B', w: 20 },
    { d: 'M100 116C130 48 382 48 412 116', stroke: '#8B5CF6', w: 6 },
    ...both('M58 150C58 134 70 128 86 128L98 128L98 232L86 232C70 232 58 224 58 210Z', { fill: '#2A2A3B', stroke: INK, w: 12 }),
    ...both('M72 154L72 206', { stroke: '#B6F52B', w: 9 }),
    { d: 'M86 228C96 286 140 306 186 300', stroke: INK, w: 14 },
    { d: oval(194, 299, 18, 12), fill: '#2A2A3B', stroke: INK, w: 9 },
  ],
  party: [
    { d: 'M196 88L262 -58L320 84Q258 108 196 88Z', fill: '#8B5CF6', stroke: INK, w: 12 },
    { d: 'M216 46L300 34L311 62L205 72Z', fill: '#B6F52B' },
    { d: 'M236 0L280 -10L289 12L227 22Z', fill: '#FBBF24' },
    { d: oval(262, -58, 18), fill: '#F87171', stroke: INK, w: 9 },
  ],
  crown: [
    { d: 'M176 82L160 -10L212 32L256 -34L300 32L352 -10L336 82Q256 100 176 82Z', fill: '#FBBF24', stroke: INK, w: 12 },
    { d: 'M178 74Q256 92 334 74', stroke: '#B7791F', w: 8 },
    { d: oval(256, 48, 13, 15), fill: '#8B5CF6', stroke: INK, w: 6 },
    ...both(oval(204, 52, 8), { fill: '#F87171', stroke: INK, w: 5 }),
  ],
  detective: [
    { d: 'M150 78C158 -14 218 -42 256 -20C294 -42 354 -14 362 78Z', fill: '#6B4F3A', stroke: INK, w: 12 },
    { d: 'M158 46Q256 74 354 46L360 78Q256 104 152 78Z', fill: '#2A2A3B', stroke: INK, w: 7 },
    { d: 'M76 98C130 56 382 56 436 98C390 122 122 122 76 98Z', fill: '#7D5E46', stroke: INK, w: 12 },
  ],
}

const attr = (s: Shape) =>
  `<path d="${s.d}" fill="${s.fill ?? 'none'}"` +
  (s.stroke ? ` stroke="${s.stroke}" stroke-width="${s.w ?? 8}" stroke-linecap="round" stroke-linejoin="round"` : '') +
  (s.o != null ? ` opacity="${s.o}"` : '') +
  '/>'
export const draw = (layers: Layer[]) => layers.map((l) => `<g data-part="${l.id}">${l.shapes.map(attr).join('')}</g>`).join('')
export const svg = (inner: string, box = '40 -10 432 522', extra = '') => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}"${extra}>${inner}</svg>`

/** How the mascot looks in each of the bot's moods, and when it is not running. */
export const MOODS: Record<string, Look> = {
  sarcastic: { glasses: 'down', eyes: 'half', brows: 'one' },
  deadpan: { mouth: 'flat' },
  chaotic: { glasses: 'off', eyes: 'spiral', mouth: 'tongue' },
  sleepy: { glasses: 'up', eyes: 'shut', mouth: 'yawn' },
  philosophical: { glasses: 'up', eyes: 'half', mouth: 'flat' },
  detective: { hat: 'detective', mouth: 'smirk' },
  corporate: { mouth: 'smile' },
  dramatic: { glasses: 'off', eyes: 'wide', mouth: 'o', brows: 'sad' },
  confused: { glasses: 'off', eyes: 'open', mouth: 'wobble', brows: 'one' },
  suspicious: { glasses: 'down', eyes: 'side', mouth: 'flat', brows: 'one' },
  npc: { glasses: 'off', eyes: 'blank', mouth: 'flat', skin: 'grey' },
  mysterious: { brows: 'one', mouth: 'smirk' },
  overconfident: { hat: 'crown', mouth: 'smirk' },
  chill: {},
  offline: { glasses: 'off', eyes: 'shut', mouth: 'flat', skin: 'grey' },
  error: { glasses: 'off', eyes: 'dead', mouth: 'wobble' },
}
