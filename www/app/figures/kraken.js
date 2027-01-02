import { HL } from './kernel'
import { MARKS } from '../components/marks'
/**
 * Kraken: the head of the mark rises out of black water among eight arms, one for each agent, each holding its
 * harness mark at its tip. The arms near the pointer lean to it, the nearest uncurls and takes the bright stroke,
 * and the head turns to look. At rest the eyes are the bright mark. It sways a little, so its loop never ends
 * while it can be seen. The slider is the reach.
 */
const {
  Cam,
  circ,
  clamp,
  fillet,
  fit,
  hull,
  lerp,
  mk,
  open,
  place,
  poly,
  r2,
  proj,
  rad,
  register,
  ringAt,
  run,
  unproj,
} = HL
const { disposer, pointer, reducedMotion, spring, stepS } = HL

const S = 1.34,
  N = 24,
  PER = 4
/** Where each arm leaves the water, how long and thick it is, how it curls, and whose it is. */
const ARMS = [
  { x: -62, y: -14, len: 118, r: 7.4, curl: 4.6, to: 205, who: 'Claude', key: 'claude' },
  { x: -18, y: -66, len: 126, r: 7.6, curl: 4.9, to: 285, who: 'Codex', key: 'codex' },
  { x: -50, y: 44, len: 92, r: 6.6, curl: 4.4, to: 140, who: 'OpenCode', key: 'opencode' },
  { x: 48, y: -54, len: 96, r: 6.8, curl: 4.7, to: 320, who: 'Antigravity', key: 'antigravity' },
  { x: -4, y: 74, len: 74, r: 6, curl: 4.2, to: 100, who: 'Cursor', key: 'cursor' },
  { x: 78, y: -6, len: 70, r: 6, curl: 4.3, to: 350, who: 'Grok Build', key: 'grok' },
  { x: 40, y: 70, len: 50, r: 5.2, curl: 3.9, to: 70, who: 'Sarvam Code', key: 'sarvam' },
  { x: 74, y: 44, len: 42, r: 4.6, curl: 3.6, to: 20, who: 'your own', key: 'own' },
]
/** The mark of an arm that is not a harness: a small diamond. */
const OWN = { box: '-8 -8 16 16', path: 'M0 -6.5 5.2 0 0 6.5 -5.2 0Z' }
/** Radius of the disc each arm holds at its tip, in viewBox units. */
const DISC = 11
/** The head: how wide it is at each height. A neck, then the bulb, which is longer below its middle than above. */
const TOP = 88,
  MID = 54
const wide = (z) =>
  Math.max(z < 30 ? 15 : 0.3, 30 * Math.sqrt(Math.max(0, 1 - ((z - MID) / (z > MID ? TOP - MID : 47)) ** 2)))

function mount({ stage, svg, read }, value) {
  const bag = disposer()
  const C = Cam(45, 0.5, S)
  fit(
    C,
    [
      [-90, 20, 0],
      [20, -90, 0],
      [90, 60, 0],
      [0, 0, 128],
    ],
    200,
    168,
  )
  const P = proj(C)
  let reach = value,
    over = null,
    act = -1

  /** The line through the middle of an arm. Its direction turns from up by a vector, so that no bend ever jumps. */
  function spine(arm, lx, ly, curl) {
    const points = [[arm.x, arm.y, 0]],
      step = arm.len / N,
      cx = Math.cos(rad(arm.to)),
      cy = Math.sin(rad(arm.to))
    for (let i = 1; i <= N; i++) {
      const s = i / N,
        k = curl * s ** 2.6
      const ax = lx * s ** 0.8 + cx * k - cx * 0.35,
        ay = ly * s ** 0.8 + cy * k - cy * 0.35
      const turn = Math.hypot(ax, ay) || 1e-6,
        flat = Math.sin(turn) / turn,
        p = points[i - 1]
      points.push([p[0] + ax * flat * step, p[1] + ay * flat * step, p[2] + Math.cos(turn) * step])
    }
    return points
  }

  const g = mk('g', {}, svg)
  for (const [R, cls] of [
    [132, 'nf lo dash'],
    [104, 'nf lo dash'],
    [36, 'nf lo'],
    [26, 'nf lo'],
  ]) {
    const [cx, cy] = P(0, 0, 0)
    mk('ellipse', { cx, cy, rx: R * S, ry: R * S * 0.5, class: cls }, g)
  }

  const arms = ARMS.map((arm, i) => ({ ...arm, i, lx: spring(0), ly: spring(0), curl: spring(arm.curl) }))
  for (const arm of arms) {
    arm.rest = spine(arm, 0, 0, ARMS[arm.i].curl)
    arm.seen = arm.rest.map((p) => P(...p))
  }
  const head = { x: 0, y: 0, yaw: spring(0), lean: spring(0) }
  for (const part of [...arms, head].sort((a, b) => a.x + a.y - b.x - b.y)) {
    const [cx, cy] = P(part.x, part.y, 0)
    part.g = mk('g', {}, g)
    if (part === head) continue
    for (const k of [2.9, 1.9])
      mk('ellipse', { cx, cy, rx: part.r * k * S, ry: part.r * k * S * 0.5, class: 'nf lo' }, part.g)
    part.pieces = []
    for (let from = 0; from < N; from += PER) {
      const piece = { from, skin: mk('path', { class: 'fo' }, part.g), ribs: mk('path', { class: 'nf lo' }, part.g) }
      piece.sides = mk('path', { class: 'nf sil' }, part.g)
      piece.cups = [0, 1].map(() => mk('circle', { r: 1, class: 'dot m' }, part.g))
      part.pieces.push(piece)
    }
    // The harness mark the arm holds at its tip, in a small disc that follows the tip.
    const mark = MARKS[part.key] || OWN
    part.badge = mk('g', {}, part.g)
    part.disc = mk('ellipse', { rx: DISC, ry: DISC, class: 'sil' }, part.badge)
    const mw = r2(DISC * 1.18)
    const markSvg = mk('svg', { x: r2(-mw / 2), y: r2(-mw / 2), width: mw, height: mw, viewBox: mark.box }, part.badge)
    part.mark = mk('path', { d: mark.path, class: 'dot m', 'fill-rule': 'evenodd' }, markSvg)
  }
  head.neck = mk('path', { class: 'sil' }, head.g)
  head.bulb = mk('path', { class: 'sil' }, head.g)
  head.lines = mk('path', { class: 'nf lo' }, head.g)
  head.eyes = [mk('path', { class: 'hi' }, head.g), mk('path', { class: 'hi' }, head.g)]

  function drawArm(arm, now) {
    const wave = reducedMotion() ? 0 : 0.09 * Math.sin(now / 1300 + arm.i * 1.9)
    const line = spine(arm, arm.lx.x + wave, arm.ly.x - wave * 0.6, arm.curl.x + wave * 1.5)
    const at = line.map((p) => P(...p)),
      left = [],
      right = [],
      ribs = []
    for (let i = 0; i <= N; i++) {
      const a = at[Math.max(0, i - 1)],
        b = at[Math.min(N, i + 1)],
        d = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1
      const tx = (b[0] - a[0]) / d,
        ty = (b[1] - a[1]) / d,
        r = (arm.r * (1 - i / N) ** 0.75 + 0.7) * S
      left.push([at[i][0] + ty * r, at[i][1] - tx * r])
      right.push([at[i][0] - ty * r, at[i][1] + tx * r])
      // How much of its round cut shows, by how far the arm points to the eye there.
      const p = line[Math.max(0, i - 1)],
        q = line[Math.min(N, i + 1)],
        l = Math.hypot(q[0] - p[0], q[1] - p[1], q[2] - p[2]) || 1
      const to = ((q[0] - p[0]) * 0.612 + (q[1] - p[1]) * 0.612 + (q[2] - p[2]) * 0.5) / l
      ribs.push(
        [0, 1, 2, 3, 4, 5, 6].map((k) => {
          const w = Math.cos((k / 6) * Math.PI) * r,
            h = -Math.sin((k / 6) * Math.PI) * r * to
          return [at[i][0] + ty * w + tx * h, at[i][1] - tx * w + ty * h]
        }),
      )
    }
    for (const { from, skin, sides, ribs: rib, cups } of arm.pieces) {
      const to = Math.min(N, from + PER),
        l = left.slice(from, to + 1),
        r = right.slice(from, to + 1)
      const foot = from === 0 ? ribs[0].slice().reverse() : []
      skin.setAttribute('d', poly([...foot, ...l, ...r.reverse()]))
      r.reverse()
      sides.setAttribute(
        'd',
        to === N ? open([...l, ...r.slice().reverse()]) : open(l) + open(r) + (from === 0 ? open(ribs[0]) : ''),
      )
      // The cups sit on the inside of the bend.
      cups.forEach((cup, k) => {
        const i = from + 1 + k * 2,
          a = at[i - 1],
          b = at[i + 1]
        const inside = (at[i][0] - a[0]) * (b[1] - a[1]) - (at[i][1] - a[1]) * (b[0] - a[0]) > 0 ? right : left
        place(cup, [lerp(at[i][0], inside[i][0], 0.55), lerp(at[i][1], inside[i][1], 0.55)])
        cup.setAttribute('r', r2(arm.r * (1 - i / N) * 0.17 * S))
      })
      rib.setAttribute(
        'd',
        ribs
          .slice(from + 1, to)
          .map(open)
          .join(''),
      )
    }
    const tip = at[N]
    arm.badge.setAttribute('transform', `translate(${r2(tip[0])} ${r2(tip[1])})`)
  }

  function drawHead(now) {
    const sway = reducedMotion() ? 0 : Math.sin(now / 1900) * 0.02
    const at = (u, v, z) => P(u + (head.lean.x + sway) * z * 0.7, v - (head.lean.x + sway) * z * 0.7, z)
    const ring = (z) => circ(wide(z), 40).map((q) => at(q.u, q.v, z))
    const side = (k) =>
      [0, 6, 12, 18, 24, 30].map((z) => {
        const p = at(0, 0, z)
        return [p[0] + k * wide(z) * S, p[1]]
      })
    const foot = [1, 2, 3, 4, 5, 6, 7, 8, 9].map((k) => {
      const p = at(0, 0, 0),
        a = (k / 10) * Math.PI
      return [p[0] - Math.cos(a) * wide(0) * S, p[1] + Math.sin(a) * wide(0) * S * 0.5]
    })
    head.neck.setAttribute('d', poly([...side(-1).reverse(), ...foot, ...side(1)]))
    head.bulb.setAttribute('d', poly(hull([26, 32, 38, 44, 50, 56, 62, 68, 73, 77, 81, 84, 86, 87.5].flatMap(ring))))
    head.lines.setAttribute(
      'd',
      [42, 51, 59, 66, 72, 77, 81, 84.5]
        .map((z) => {
          const slope = (wide(z + 1) - wide(z - 1)) / 2
          return open(
            run(circ(wide(z), 48), (q) => (q.nu + q.nv) * 0.612 - slope * 0.5 > 0.02).map((q) => at(q.u, q.v, z)),
          )
        })
        .join(''),
    )
    head.eyes.forEach((eye, k) => {
      const side = k ? 1 : -1
      const spot = ([a, z]) => {
        const t = rad(45 + head.yaw.x) + rad(-side * a)
        return at(Math.cos(t) * wide(z), Math.sin(t) * wide(z), z)
      }
      eye.setAttribute(
        'd',
        poly(
          fillet(
            [
              [9, 29],
              [22, 31.5],
              [38, 40],
              [33, 31],
              [20, 26],
            ].map(spot),
            [1.5, 9, 1.5, 7, 7],
            5,
          ),
        ),
      )
    })
  }

  const B = register(stage, (dt, now) => {
    let moves = false
    for (const arm of arms) {
      for (const s of [arm.lx, arm.ly, arm.curl]) if (stepS(s, dt)) moves = true
      drawArm(arm, now)
    }
    for (const s of [head.yaw, head.lean]) if (stepS(s, dt)) moves = true
    drawHead(now)
    return moves || !reducedMotion()
  })
  bag.add(B.unregister)

  /** The arm whose resting shape is nearest. */
  function nearest([x, y]) {
    const far = arms.map((arm) => Math.min(...arm.seen.map((p) => Math.hypot(p[0] - x, p[1] - y))))
    return far.indexOf(Math.min(...far))
  }

  function retarget() {
    act = over ? nearest(over) : -1
    for (const arm of arms) {
      const tip = arm.rest[14],
        to = over ? unproj(C, over[0], over[1], tip[2]) : null
      const dx = to ? to[0] - arm.x : 0,
        dy = to ? to[1] - arm.y : 0,
        far = Math.hypot(dx, dy) || 1
      const lean = to
        ? clamp(far / arm.len, 0, 1) * (arm.i === act ? 1 : 0.55 * clamp(1 - far / 190, 0.1, 1)) * reach
        : 0
      arm.lx.t = (dx / far) * lean
      arm.ly.t = (dy / far) * lean
      arm.curl.t = arm.i === act ? 1 : ARMS[arm.i].curl
      for (const piece of arm.pieces) piece.sides.classList.toggle('hi', arm.i === act)
      arm.disc.classList.toggle('hi', arm.i === act)
      arm.disc.classList.toggle('sil', arm.i !== act)
      arm.mark.classList.toggle('m', arm.i !== act)
    }
    head.yaw.t = over ? clamp((200 - over[0]) / 7, -24, 24) : 0
    head.lean.t = over ? clamp((over[0] - 200) / 1600, -0.1, 0.1) : 0
    for (const eye of head.eyes) {
      eye.classList.toggle('hi', act < 0)
      eye.classList.toggle('sil', act >= 0)
    }
    read.textContent = act < 0 ? 'rest' : arms[act].who
    B.wake()
  }

  bag.add(
    pointer(stage, {
      move: (p) => {
        over = p
        retarget()
      },
      leave: () => {
        over = null
        retarget()
      },
    }),
  )
  bag.add(() => svg.replaceChildren())
  return {
    set: (v) => {
      reach = v
      if (over) retarget()
    },
    destroy: bag.dispose,
  }
}

export default {
  name: 'kraken',
  means:
    'A kraken rises from black water, one arm for each agent, each holding its mark: the arm nearest the pointer uncurls and reaches for it.',
  rules: [1, 3, 5, 9],
  range: [0.4, 0.8, 1.2],
  tour: [[70, 110], [250, 60], [330, 190], [150, 230], null],
  mount,
}
