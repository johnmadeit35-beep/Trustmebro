// Draws everything in assets/: mascot, starter stickers, meme card backgrounds and demo clips.
//   node art/build.ts            needs Playwright's Chromium and tools/ffmpeg
import { chromium, type Page } from '@playwright/test'
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { gzipSync } from 'node:zlib'
import { type Layer, type Look, type Shape, INK, MOODS, draw, frog, svg } from '../src/frog.ts'
import * as p from './props.ts'

const out = join(import.meta.dirname, '../../assets')
const ffmpeg = process.env.FFMPEG ?? join(import.meta.dirname, '../../tools', process.platform === 'win32' ? 'ffmpeg.exe' : 'ffmpeg')
const font = readFileSync(join(out, 'fonts/Anton-Regular.ttf')).toString('base64')
const [LEFT, TOP, SIDE] = [-64, -104, 640]
const BOX = `${LEFT} ${TOP} ${SIDE} ${SIDE}`
const L = (id: string, shapes: Shape[], pivot?: [number, number]): Layer => ({ id, shapes, pivot })
const words = (s: string, x: number, y: number, size: number, turn = 0, fill = '#FFFFFF') =>
  `<text x="${x}" y="${y}" font-family="Anton" font-size="${size}" text-anchor="middle" fill="${fill}" stroke="${INK}" stroke-width="${size / 5}" stroke-linejoin="round" paint-order="stroke" transform="rotate(${turn} ${x} ${y})">${s}</text>`
const cutout =
  '<filter id="cut" x="-20%" y="-20%" width="140%" height="140%"><feMorphology in="SourceAlpha" operator="dilate" radius="9" result="fat"/><feGaussianBlur in="fat" stdDeviation="1.6" result="soft"/><feComponentTransfer in="soft" result="edge"><feFuncA type="linear" slope="4" intercept="-1.2"/></feComponentTransfer><feFlood flood-color="#fff"/><feComposite in2="edge" operator="in" result="white"/><feMerge><feMergeNode in="white"/><feMergeNode in="SourceGraphic"/></feMerge></filter>'

type Sticker = { name: string; title: string; emoji: string; collection: string; emotions?: string[]; tags: string[]; look: Look; back?: Layer[]; front?: Layer[]; text?: string; css?: string }
const S = (name: string, title: string, emoji: string, collection: string, tags: string, look: Look, more: Partial<Sticker> = {}): Sticker => ({ name, title, emoji, collection, tags: tags.split(' '), look, ...more })
const cinema: Look = { mouth: 'flat', left: { at: [40, 96], turn: -14, bend: [-20, 330] }, right: { at: [472, 96], turn: 14, bend: [532, 330] } }
const STICKERS: Sticker[] = [
  S('laughing-1', 'Crying laughing', '😂', 'Laughing', 'haha funny joke', { glasses: 'up', eyes: 'shut', mouth: 'laugh' }, { front: [L('drops', [...p.put(p.drop, 20, 210), ...p.put(p.drop, 492, 210), ...p.put(p.drop, 6, 110, 0.6), ...p.put(p.drop, 506, 110, 0.6)])] }),
  S('laughing-2', 'Pointing and laughing', '🤣', 'Laughing', 'haha funny roast', { mouth: 'laugh', right: { at: [470, 262], turn: 48, hand: 'point' } }, { text: words('HAHA', 110, 20, 84, -14, '#B6F52B') }),
  S('skull-1', 'Skull frog', '💀', 'Skull', 'dead funny roast', { skin: 'bone', glasses: 'off', eyes: 'dead' }),
  S('skull-2', 'Went to heaven', '👻', 'Skull', 'dead rip', { skin: 'ghost', glasses: 'off', eyes: 'shut', mouth: 'smile' }, { back: [L('halo', p.put(p.halo, 256, 8))] }),
  S('crying-1', 'Crying with style', '😭', 'Crying', 'sad pain', { tears: true, mouth: 'frown' }),
  S('crying-2', 'Holding it together', '🥲', 'Crying', 'sad pain cope', { glasses: 'off', eyes: 'wide', brows: 'sad', mouth: 'wobble' }, { front: [L('drop', p.put(p.drop, 118, 206, 0.8))], emotions: ['Crying', 'Disappointed'] }),
  S('suspicious-1', 'Side eye', '🤨', 'Suspicious', 'sus doubt hmm', { glasses: 'down', eyes: 'side', mouth: 'flat', brows: 'one' }),
  S('suspicious-2', 'Detective', '🔍', 'Suspicious', 'sus proof source evidence', { hat: 'detective', right: { at: [448, 366], hand: 'fist' } }, { front: [L('lens', p.put(p.glass, 398, 254, 1.05))] }),
  S('angry-1', 'Boiling', '😡', 'Angry', 'mad rage', { skin: 'red', glasses: 'off', eyes: 'squint', brows: 'angry', mouth: 'teeth' }, { back: [L('steam', [...p.put(p.steam, 454, 96), ...p.put(p.steam, -8, 96)])] }),
  S('disappointed-1', 'Facepalm', '🤦', 'Disappointed', 'why bro smh', { mouth: 'frown', right: { at: [262, 160], turn: -26, bend: [540, 330] } }),
  S('disappointed-2', 'Thumbs down', '👎', 'Disappointed', 'no bad loss', { glasses: 'down', eyes: 'half', mouth: 'frown', right: { at: [462, 326], turn: 180, hand: 'thumb', bend: [520, 400] } }, { text: words('L', 60, 72, 150, -12, '#F87171') }),
  S('shocked-1', 'Glasses off', '😱', 'Shocked', 'wow what omg', { glasses: 'off', eyes: 'wide', brows: 'up', mouth: 'o', left: { at: [66, 262], turn: 24, bend: [-20, 400] }, right: { at: [446, 262], turn: -24, bend: [532, 400] } }),
  S('confused-1', 'No thoughts', '🤔', 'Confused', 'what huh question', { glasses: 'off', eyes: 'open', brows: 'one', mouth: 'wobble' }, { text: words('?', 46, 92, 150, -16, '#A78BFA') + words('?', 480, 70, 110, 14, '#B6F52B') }),
  S('congrats-1', 'Party frog', '🎉', 'Congratulations', 'win party birthday yay', { hat: 'party', mouth: 'laugh', right: { at: [462, 330], hand: 'thumb' } }, { back: [L('confetti', p.confetti)] }),
  S('congrats-2', 'Certified W', '🏆', 'Congratulations', 'win w goat king', { hat: 'crown', right: { at: [462, 330], hand: 'thumb' } }, { text: words('W', 58, 88, 150, -10, '#B6F52B') }),
  S('cooking-1', 'Let him cook', '🔥', 'Cooking', 'cook fire food', { hat: 'chef', right: { at: [450, 392], hand: 'fist' } }, { back: [L('fire', p.put(p.flame, 40, 90, 0.8))], front: [L('pan', p.put(p.pan, 408, 332, 0.9)), L('flame', p.put(p.flame, 452, 246, 0.85))] }),
  S('bro-what-1', 'Bro what', '🤷', 'Bro what', 'what huh confused', { glasses: 'down', eyes: 'squint', mouth: 'wobble', right: { at: [462, 300], turn: 26 } }, { text: words('BRO WHAT', 256, 24, 92, -3), emotions: ['Bro what', 'Confused'] }),
  S('cinema-1', 'Absolute cinema', '🎬', 'Absolute cinema', 'movie peak masterpiece', cinema, { text: words('ABSOLUTE CINEMA', 256, 508, 78), css: 'filter:grayscale(1) contrast(1.15)' }),
  S('npc-1', 'NPC', '🤖', 'NPC', 'npc bot loading', { skin: 'grey', glasses: 'off', eyes: 'blank', mouth: 'flat' }, { front: [L('bubble', p.put([...p.bubble, ...p.dots], 440, 30, 0.95))] }),
  S('gaming-1', 'Locked in', '🎮', 'Gaming', 'game gamer clutch', { hat: 'headset', mouth: 'teeth', left: { at: [142, 420], turn: 30, hand: 'fist', bend: [30, 470] }, right: { at: [370, 420], turn: -30, hand: 'fist', bend: [482, 470] } }, { front: [L('pad', p.put(p.pad, 256, 424))] }),
  S('brainrot-1', 'Brain left the chat', '🧠', 'Brainrot', 'brainrot sigma chaos', { glasses: 'off', eyes: 'spiral', mouth: 'tongue' }, { back: [L('brain', p.put(p.brain, 256, 22, 1.2))] }),
  S('trust-1', 'Thumbs up', '😎', 'Custom', 'ok nice yes cool', { right: { at: [462, 326], hand: 'thumb' } }, { emotions: ['Custom', 'Congratulations'] }),
  S('trust-2', 'Trust me bro', '🤝', 'Custom', 'source trust proof', { right: { at: [470, 250], turn: -34, hand: 'point' } }, { text: words('TRUST ME BRO', 256, 508, 90), emotions: ['Custom', 'Suspicious'] }),
  S('popcorn-1', 'Watching the drama', '🍿', 'Custom', 'drama fight watching', { glasses: 'down', eyes: 'side', mouth: 'smile', right: { at: [400, 420], turn: -20, hand: 'fist' } }, { front: [L('popcorn', p.put(p.popcorn, 326, 420, 1.05))], emotions: ['Custom', 'Shocked'] }),
  S('sleep-1', 'Chat is dead', '😴', 'Custom', 'sleep boring dead tired', { glasses: 'up', eyes: 'shut', mouth: 'yawn' }, { text: words('Z', 440, 60, 110, 10, '#A78BFA') + words('Z', 512, -4, 70, 14, '#A78BFA'), emotions: ['Custom', 'Disappointed'] }),
]
const sticker = (s: Sticker) =>
  svg(`<defs>${cutout}</defs><g filter="url(#cut)"><g style="${s.css ?? ''}">${draw([...(s.back ?? []), ...frog(s.look), ...(s.front ?? [])])}${s.text ?? ''}</g></g>`, BOX, ' width="512" height="512"')

// ---- animated stickers (Lottie) ----
type Key = { t: number; v: number[] }
type Move = { p?: Key[]; r?: Key[]; s?: Key[]; o?: Key[] }
const K = 512 / SIDE
const at = ([x, y]: number[]) => [(x - LEFT) * K, (y - TOP) * K].map((v) => Math.round(v * 10) / 10)
/** SVG path to Lottie curves. */
function curves(d: string) {
  const t = d.match(/[MLCQZ]|-?[\d.]+/g) ?? []
  const parts: { v: number[][]; i: number[][]; o: number[][]; c: boolean }[] = []
  let [i, cmd] = [0, '']
  const pt = () => at([Number(t[i++]), Number(t[i++])])
  while (i < t.length) {
    if (/[A-Z]/.test(t[i])) cmd = t[i++]
    let q = parts.at(-1)!
    if (cmd === 'Z') {
      q.c = true
      // A closing point on top of the first one would leave a kink.
      const [a, b] = [q.v[0], q.v.at(-1)!]
      if (q.v.length > 1 && Math.hypot(a[0] - b[0], a[1] - b[1]) < 0.3) {
        q.i[0] = q.i.pop()!
        q.v.pop()
        q.o.pop()
      }
      continue
    }
    if (cmd === 'M') {
      parts.push({ v: [pt()], i: [[0, 0]], o: [[0, 0]], c: false })
      cmd = 'L'
      continue
    }
    const from = q.v.at(-1)!
    let [a, b, to] = [from, from, from]
    if (cmd === 'L') a = b = to = pt()
    else if (cmd === 'C') [a, b, to] = [pt(), pt(), pt()]
    else {
      const m = pt()
      to = pt()
      a = [0, 1].map((k) => from[k] + (2 / 3) * (m[k] - from[k]))
      b = [0, 1].map((k) => to[k] + (2 / 3) * (m[k] - to[k]))
    }
    const r = (v: number) => Math.round(v * 10) / 10
    q.o[q.o.length - 1] = cmd === 'L' ? [0, 0] : [r(a[0] - from[0]), r(a[1] - from[1])]
    q.v.push(to)
    q.i.push(cmd === 'L' ? [0, 0] : [r(b[0] - to[0]), r(b[1] - to[1])])
    q.o.push([0, 0])
  }
  return parts
}
const rgb = (hex: string) => [1, 3, 5].map((i) => Math.round((parseInt(hex.slice(i, i + 2), 16) / 255) * 1000) / 1000).concat(1)
const still = (k: unknown) => ({ a: 0, k })
const keyed = (keys: Key[] | undefined, rest: number[]) =>
  !keys
    ? still(rest.length === 1 ? rest[0] : rest)
    : { a: 1, k: keys.map((k, i) => ({ t: k.t, s: k.v, ...(i < keys.length - 1 ? { i: { x: [0.4], y: [1] }, o: { x: [0.6], y: [0] } } : {}) })) }
function group(s: Shape, extra?: { stroke: string; w: number }) {
  const [stroke, w] = extra ? [extra.stroke, ((s.w ?? 0) + extra.w) * K] : [s.stroke, (s.w ?? 8) * K]
  const it: object[] = curves(s.d).map((k) => ({ ty: 'sh', ks: still(k) }))
  if (stroke) it.push({ ty: 'st', c: still(rgb(stroke)), o: still(100), w: still(Math.round(w * 10) / 10), lc: 2, lj: 2 })
  if (s.fill) it.push({ ty: 'fl', c: still(rgb(extra ? extra.stroke : s.fill)), o: still(100), r: 1 })
  it.push({ ty: 'tr', p: still([0, 0]), a: still([0, 0]), s: still([100, 100]), r: still(0), o: still(100 * (extra ? 1 : (s.o ?? 1))) })
  return { ty: 'gr', it }
}
function lottie(layers: (Layer & { move?: Move })[], frames: number) {
  const make = (l: Layer & { move?: Move }, shapes: object[], ind: number) => {
    const c = at(l.pivot ?? [256, 236])
    const m = l.move ?? {}
    return {
      ddd: 0, ind, ty: 4, nm: l.id, sr: 1, ao: 0, bm: 0, ip: 0, op: frames, st: 0,
      ks: { o: keyed(m.o, [100]), r: keyed(m.r, [0]), p: keyed(m.p?.map((k) => ({ ...k, v: [c[0] + k.v[0] * K, c[1] + k.v[1] * K, 0] })), [...c, 0]), a: still([...c, 0]), s: keyed(m.s?.map((k) => ({ ...k, v: [k.v[0], k.v[1] ?? k.v[0], 100] })), [100, 100, 100]) },
      shapes: shapes.reverse(),
    }
  }
  const art = layers.map((l, i) => make(l, l.shapes.map((s) => group(s)), i + 1))
  const white = layers.map((l, i) => make(l, l.shapes.filter((s) => s.stroke === INK && (s.w ?? 0) >= 9).map((s) => group(s, { stroke: '#FFFFFF', w: 18 })), layers.length + i + 1))
  return { tgs: 1, v: '5.5.2', fr: 60, ip: 0, op: frames, w: 512, h: 512, nm: 'trustmebro', ddd: 0, assets: [], layers: [...art.reverse(), ...white.reverse()] }
}
const HEAD = new Set(['head', 'eyes', 'mouth', 'tears', 'glasses', 'brows', 'sweat', 'hat'])
const withHead = (layers: Layer[], move: Move): (Layer & { move?: Move })[] => layers.map((l) => (HEAD.has(l.id) ? { ...l, pivot: [256, 350], move } : l))
const wave = (frames: number, beats: number, v: number[]): Key[] => Array.from({ length: beats * 2 + 1 }, (_, i) => ({ t: Math.round((frames * i) / (beats * 2)), v: v.map((x) => (i === 0 || i === beats * 2 ? 0 : i % 2 ? x : -x)) }))
const deal = withHead(frog({ eyes: 'half', glasses: 'down' }), { r: [{ t: 0, v: [0] }, { t: 74, v: [0] }, { t: 90, v: [5] }, { t: 110, v: [0] }, { t: 180, v: [0] }] }).map((l) =>
  l.id === 'glasses' ? { ...frog().find((x) => x.id === 'glasses')!, move: { p: [{ t: 0, v: [0, -420] }, { t: 12, v: [0, -420] }, { t: 62, v: [0, 6] }, { t: 74, v: [0, 0] }, { t: 156, v: [0, 0] }, { t: 180, v: [0, -420] }] } } : l,
)
const splash = (x: number, y: number, dx: number, dy: number, from: number): Layer & { move: Move } => ({
  ...L('drop', p.put(p.drop, x, y, 0.7), [x, y]),
  move: { p: [{ t: 0, v: [0, 0] }, { t: from, v: [0, 0] }, { t: from + 40, v: [dx, dy] }, { t: 120, v: [dx, dy] }], o: [{ t: 0, v: [0] }, { t: from, v: [0] }, { t: from + 6, v: [100] }, { t: from + 40, v: [0] }, { t: 120, v: [0] }] },
})
const ANIMATED: [string, string, string, string, string, object][] = [
  ['deal-with-it', 'Deal with it', '😎', 'Congratulations', 'cool win deal', lottie(deal, 180)],
  ['laughing-3', 'Losing it', '😆', 'Laughing', 'haha funny', lottie([...withHead(frog({ glasses: 'off', eyes: 'shut', mouth: 'laugh' }), { p: wave(120, 6, [0, 9]), r: wave(120, 3, [4]) }), splash(110, 190, -70, 60, 4), splash(402, 190, 70, 60, 20), splash(110, 190, -60, -40, 44), splash(402, 190, 60, -40, 64)], 120)],
  ['vibing-1', 'Vibing', '🎶', 'Brainrot', 'music vibe dance', lottie([...withHead(frog({ mouth: 'smile' }), { r: wave(120, 2, [9]), p: wave(120, 2, [14, 0]) }), { ...L('note', p.put(p.note, 40, 150, 0.9), [40, 150]), move: { p: [{ t: 0, v: [0, 40] }, { t: 100, v: [-10, -110] }, { t: 120, v: [-10, -110] }], o: [{ t: 0, v: [0] }, { t: 20, v: [100] }, { t: 80, v: [100] }, { t: 100, v: [0] }, { t: 120, v: [0] }] } }, { ...L('note', p.put(p.note, 450, 110, 0.8), [450, 110]), move: { p: [{ t: 0, v: [0, 50] }, { t: 20, v: [0, 50] }, { t: 118, v: [16, -80] }], o: [{ t: 0, v: [0] }, { t: 20, v: [0] }, { t: 40, v: [100] }, { t: 96, v: [100] }, { t: 118, v: [0] }] } }], 120)],
  ['npc-2', 'Loading an opinion', '💬', 'NPC', 'npc loading slow', lottie([...frog({ skin: 'grey', glasses: 'off', eyes: 'blank', mouth: 'flat' }), L('bubble', p.put(p.bubble, 440, 30, 0.95)), ...p.put(p.dots, 440, 30, 0.95).map((d, i) => ({ ...L('dot', [d]), move: { o: [{ t: 0, v: [0] }, { t: 14 + i * 22, v: [0] }, { t: 22 + i * 22, v: [100] }, { t: 106, v: [100] }, { t: 118, v: [0] }] } }))], 120)],
]

// ---- video stickers and clips ----
/** Renders one picture per frame and hands them to FFmpeg. */
async function film(page: Page, file: string, fps: number, seconds: number, size: number, frame: (t: number) => string, args: string[], clear: boolean) {
  const dir = mkdtempSync(join(tmpdir(), 'tmb-art-'))
  try {
    await page.setViewportSize({ width: size, height: size })
    for (let i = 0; i < fps * seconds; i++) {
      await page.evaluate((h) => (document.body.innerHTML = h), frame(i / (fps * seconds)))
      await page.screenshot({ path: join(dir, `${String(i).padStart(4, '0')}.png`), omitBackground: clear })
    }
    execFileSync(ffmpeg, ['-y', '-loglevel', 'error', '-framerate', String(fps), '-i', join(dir, '%04d.png'), ...args, file])
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}
const sin = (t: number, k = 1, shift = 0) => Math.sin((t * k + shift) * Math.PI * 2)
const turned = (layers: Layer[], ids: string[] | 'head', tf: string) => layers.map((l) => ((ids === 'head' ? HEAD.has(l.id) : ids.includes(l.id)) ? `<g transform="${tf}">${draw([l])}</g>` : draw([l]))).join('')
const cut = (inner: string, css = '') => svg(`<defs>${cutout}</defs><g filter="url(#cut)"><g style="${css}">${inner}</g></g>`, BOX, ' width="512" height="512"')
const VIDEO: [string, string, string, string, string, number, (t: number) => string][] = [
  ['cooking-2', 'Cooking something', '👨‍🍳', 'Cooking', 'cook fire food', 2, (t) => {
    const f = (x: number, y: number, s: number, k: number) => `<g transform="translate(${x} ${y}) scale(${s * (1 + 0.1 * sin(t, 3, k))} ${s * (1 + 0.22 * sin(t, 4, k))}) skewX(${6 * sin(t, 2, k)})">${draw([L('f', p.flame)])}</g>`
    return cut(f(40, 96, 0.8, 0) + turned(frog({ hat: 'chef', right: { at: [450, 392 + 8 * sin(t, 2)], hand: 'fist' } }), 'head', `rotate(${3 * sin(t, 1)} 256 350)`) + `<g transform="translate(0 ${8 * sin(t, 2)})">${draw([L('pan', p.put(p.pan, 408, 332, 0.9))])}${f(452, 246, 0.85, 0.4)}</g>`)
  }],
  ['cinema-2', 'Peak cinema', '🎥', 'Absolute cinema', 'movie peak masterpiece', 3, (t) => {
    const up = 10 * sin(t, 1)
    return cut(`<g transform="translate(256 300) scale(${0.96 + 0.04 * sin(t, 1, -0.25)}) translate(-256 -300)">${draw(frog({ mouth: 'flat', left: { at: [40, 100 + up], turn: -14, bend: [-20, 330] }, right: { at: [472, 100 + up], turn: 14, bend: [532, 330] } }))}</g>`, 'filter:grayscale(1) contrast(1.15)')
  }],
  ['crying-3', 'Waterfall', '😢', 'Crying', 'sad pain', 2, (t) => {
    const run = [0, 0.33, 0.66].map((k) => (t + k) % 1).flatMap((u) => [p.put(p.drop, 130 - 34 * u, 190 + 260 * u, 0.55), p.put(p.drop, 382 + 34 * u, 190 + 260 * u, 0.55)]).flat()
    return cut(turned(frog({ tears: true, mouth: 'wobble' }), 'head', `translate(0 ${4 * sin(t, 4)})`) + draw([L('run', run)]))
  }],
]

// ---- meme card backgrounds, 1080 square, the top 400 pixels stay calm for the caption ----
const rays = (a: string, b: string, spin = 0) =>
  `<rect width="1080" height="1080" fill="${a}"/>${Array.from({ length: 14 }, (_, i) => {
    const [u, v] = [i, i + 0.5].map((k) => (k / 14) * Math.PI * 2 + spin)
    return `<path d="M540 760L${540 + 1500 * Math.cos(u)} ${760 + 1500 * Math.sin(u)}L${540 + 1500 * Math.cos(v)} ${760 + 1500 * Math.sin(v)}Z" fill="${b}"/>`
  }).join('')}<radialGradient id="g" cx="50%" cy="70%" r="75%"><stop offset="0" stop-color="#fff" stop-opacity=".18"/><stop offset=".55" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".45"/></radialGradient><rect width="1080" height="1080" fill="url(#g)"/>`
const stand = (inner: string) => `<g transform="translate(200 460) scale(1.33)">${inner}</g>`
const CARDS: [string, string, string, Look, Layer[]?, Layer[]?][] = [
  ['classic', '#5B2BD1', '#6D3BE8', {}],
  ['laughing', '#3F8F0B', '#51A911', { mouth: 'laugh', glasses: 'up', eyes: 'shut' }],
  ['side-eye', '#0F5E6B', '#14707F', { glasses: 'down', eyes: 'side', mouth: 'flat', brows: 'one' }],
  ['angry', '#6B1414', '#821B1B', { skin: 'red', glasses: 'off', eyes: 'squint', brows: 'angry', mouth: 'teeth' }],
  ['chef', '#B4550B', '#C9661A', { hat: 'chef' }, [], [L('flame', p.put(p.flame, 470, 340, 0.7))]],
  ['detective', '#2B2F4A', '#363B5C', { hat: 'detective', right: { at: [448, 366], hand: 'fist' } }, [], [L('lens', p.put(p.glass, 398, 254, 1.05))]],
  ['npc', '#4B4F5E', '#575B6B', { skin: 'grey', glasses: 'off', eyes: 'blank', mouth: 'flat' }],
  ['crying', '#1F4E8C', '#275C9F', { tears: true, mouth: 'frown' }],
  ['shocked', '#B8860B', '#CB981A', { glasses: 'off', eyes: 'wide', brows: 'up', mouth: 'o', left: { at: [66, 262], turn: 24, bend: [-20, 400] }, right: { at: [446, 262], turn: -24, bend: [532, 400] } }],
  ['gamer', '#241457', '#2E1B6B', { hat: 'headset', mouth: 'teeth' }],
  ['popcorn', '#8C1F4A', '#A12757', { glasses: 'down', eyes: 'side', mouth: 'smile' }, [], [L('popcorn', p.put(p.popcorn, 420, 420, 1.05))]],
  ['skull', '#15151D', '#1D1D28', { skin: 'bone', glasses: 'off', eyes: 'dead' }],
  ['thumbs', '#2E6B3A', '#397D47', { right: { at: [462, 326], hand: 'thumb' } }],
]
const CLIPS: [string, number, (t: number) => string][] = [
  ['frog-vibing', 4, (t) => svg(rays('#5B2BD1', '#6D3BE8', t * 0.45) + stand(turned(frog({ mouth: 'smile' }), 'head', `translate(${12 * sin(t, 4)} 0) rotate(${8 * sin(t, 4)} 256 350)`)) + words('ME AFTER ONE COMPLIMENT', 540, 220, 100), '0 0 1080 1080', ' width="540" height="540"')],
  ['the-frog-is-cooking', 4, (t) => svg(rays('#B4550B', '#C9661A', -t * 0.45) + stand(turned(frog({ hat: 'chef' }), 'head', `rotate(${4 * sin(t, 2)} 256 350)`) + [40, 470].map((x, i) => `<g transform="translate(${x} 330) scale(${0.8 + 0.1 * sin(t, 8, i / 3)} ${0.8 + 0.2 * sin(t, 10, i / 2)})">${draw([L('f', p.flame)])}</g>`).join('')) + words('NOBODY ASKED BUT HE IS COOKING', 540, 220, 82), '0 0 1080 1080', ' width="540" height="540"')],
  ['deal-with-it', 5, (t) => {
    const y = t < 0.5 ? -420 * (1 - (t / 0.5) ** 2) : 0
    return svg(rays('#0F5E6B', '#14707F') + stand(turned(frog({ glasses: 'off', eyes: 'half' }), 'head', `rotate(${t > 0.5 ? 5 * Math.sin(Math.min(1, (t - 0.5) * 8) * Math.PI) : 0} 256 350)`) + `<g transform="translate(0 ${y})">${draw(frog().filter((l) => l.id === 'glasses'))}</g>`) + (t > 0.55 ? words('SOURCE? TRUST ME BRO', 540, 220, 108) : ''), '0 0 1080 1080', ' width="540" height="540"')
  }],
]

const browser = await chromium.launch()
const page = await browser.newPage({ viewport: { width: 512, height: 512 } })
await page.setContent(`<style>@font-face{font-family:Anton;src:url(data:font/ttf;base64,${font})}body{margin:0}svg{display:block}</style><body><p style="font-family:Anton">.</p></body>`)
await page.evaluate(() => document.fonts.ready.then(() => 0))
for (const d of ['cards', 'stickers', 'demo']) {
  mkdirSync(join(out, d), { recursive: true })
  for (const f of readdirSync(join(out, d))) rmSync(join(out, d, f))
}
writeFileSync(join(out, 'mascot.svg'), svg(draw(frog(MOODS.chill))))
const pack: object[] = []
const listed = (file: string, name: string, emoji: string, collection: string, tags: string | string[], emotions?: string[]) =>
  pack.push({ file, name, emoji, collection, emotions: emotions ?? [collection], tags: typeof tags === 'string' ? tags.split(' ') : tags })
const shot = async (html: string, file: string, args: string[], clear: boolean) => {
  await page.evaluate((h) => (document.body.innerHTML = h), html)
  const png = await page.screenshot({ omitBackground: clear })
  execFileSync(ffmpeg, ['-y', '-loglevel', 'error', '-f', 'png_pipe', '-i', '-', ...args, file], { input: png })
}
for (const s of STICKERS) {
  await shot(sticker(s), join(out, 'stickers', `${s.name}.webp`), ['-c:v', 'libwebp', '-quality', '90', '-compression_level', '6'], true)
  listed(`${s.name}.webp`, s.title, s.emoji, s.collection, s.tags, s.emotions)
}
for (const [name, title, emoji, collection, tags, data] of ANIMATED) {
  writeFileSync(join(out, 'stickers', `${name}.tgs`), gzipSync(JSON.stringify(data), { level: 9 }))
  listed(`${name}.tgs`, title, emoji, collection, tags)
}
for (const [name, title, emoji, collection, tags, seconds, frame] of VIDEO) {
  const file = join(out, 'stickers', `${name}.webm`)
  await film(page, file, 24, seconds, 512, frame, ['-c:v', 'libvpx-vp9', '-pix_fmt', 'yuva420p', '-b:v', '420k', '-an'], true)
  listed(`${name}.webm`, title, emoji, collection, tags)
}
writeFileSync(join(out, 'stickers/pack.json'), JSON.stringify(pack, null, 1) + '\n')
await page.setViewportSize({ width: 1080, height: 1080 })
for (const [name, a, b, look, back = [], front = []] of CARDS)
  await shot(svg(rays(a, b, 0.11) + stand(draw([...back, ...frog(look), ...front])), '0 0 1080 1080', ' width="1080" height="1080"'), join(out, 'cards', `${name}.webp`), ['-c:v', 'libwebp', '-quality', '86'], false)
for (const [name, seconds, frame] of CLIPS)
  await film(page, join(out, 'demo', `${name}.mp4`), 20, seconds, 540, frame, ['-c:v', 'libx264', '-crf', '27', '-preset', 'slow', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', '-an'], false)
await browser.close()
for (const d of ['cards', 'stickers', 'demo']) {
  const f = readdirSync(join(out, d)).map((f) => [f, statSync(join(out, d, f)).size] as const)
  console.log(d, f.length, 'files', Math.round(f.reduce((a, x) => a + x[1], 0) / 1024), 'KB, biggest', f.sort((a, b) => b[1] - a[1])[0])
}
