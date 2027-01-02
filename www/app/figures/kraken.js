import { HL } from './kernel'
import { MARKS } from '../components/marks'
import { ARM_PATHS, HEAD_PATH, LOGO_BOX } from './kraken-paths'

/**
 * Kraken: the real logo split into its head and eight separate arms, each extruded with a little
 * thickness so it stands above calm dark water. The arm under the pointer lifts, stretches outward
 * from the body in the bright stroke and holds its agent mark inside its curl, while the head turns
 * gently to look. At rest the two eyes are the bright mark. The slider sets how far an arm reaches.
 */
const { clamp, lerp, mk, open, r2, register, disposer, pointer, reducedMotion, spring, stepS } = HL

/** Scale from the 1024 x 1024 logo space into the 400 x 320 viewBox. */
const K = 0.355
const OX = 200
const OY = 158
/** Rest and lifted thickness, in viewBox units, converted once into logo units. */
const THICK_REST = 4.2 / K
const THICK_LIFT = 8.4 / K
const MAX_REACH = 14.5 / K
const OWN = { box: '-8 -8 16 16', path: 'M0 -6.5 5.2 0 0 6.5 -5.2 0Z' }

const toLogo = ([sx, sy]) => [LOGO_BOX.cx + (sx - OX) / K, LOGO_BOX.cy + (sy - OY) / K]
const toView = ([lx, ly]) => [OX + (lx - LOGO_BOX.cx) * K, OY + (ly - LOGO_BOX.cy) * K]
const smooth = (t) => t * t * (3 - 2 * t)

/** Samples M / L / C commands of an open logo path into fine points for walls, stretching and hit tests. */
function samplePath(d, steps = 4) {
  const tokens = d.match(/[MLC][^MLC]*/g) || []
  const pts = []
  let cur = [0, 0]
  for (const tok of tokens) {
    const t = tok[0]
    const n = (tok.slice(1).match(/-?\d*\.?\d+/g) || []).map(Number)
    if (t === 'M' || t === 'L') {
      cur = [n[0], n[1]]
      pts.push(cur)
    } else if (t === 'C') {
      const [x1, y1, x2, y2, x3, y3] = n
      for (let k = 1; k <= steps; k++) {
        const u = k / steps
        const v = 1 - u
        pts.push([
          v * v * v * cur[0] + 3 * v * v * u * x1 + 3 * v * u * u * x2 + u * u * u * x3,
          v * v * v * cur[1] + 3 * v * v * u * y1 + 3 * v * u * u * y2 + u * u * u * y3,
        ])
      }
      cur = [x3, y3]
    }
  }
  return pts
}

/** Builds a consistently wound, gap-free extrusion skirt dropping downward by `dy` logo units. */
function buildWall(pts, dy) {
  const parts = []
  const h = r2(dy)
  for (let i = 0; i < pts.length - 1; i++) {
    const a = pts[i]
    const b = pts[i + 1]
    if (Math.abs(b[0] - a[0]) < 0.2) continue
    const [l, r] = b[0] >= a[0] ? [a, b] : [b, a]
    parts.push(`M${r2(l[0])} ${r2(l[1])}L${r2(r[0])} ${r2(r[1])}L${r2(r[0])} ${r2(r[1] + h)}L${r2(l[0])} ${r2(l[1] + h)}Z`)
  }
  return parts.join('')
}

/** Smoothly bends a logo point outward from its pinned root (`w = 0`) to its curl (`w = 1`). */
function bendPoint(p, w, dx, dy, rotRad, pivot) {
  if (w === 0) return p
  const a = rotRad * w
  const c = Math.cos(a)
  const s = Math.sin(a)
  const rx = p[0] - pivot[0]
  const ry = p[1] - pivot[1]
  return [pivot[0] + rx * c - ry * s + dx * w, pivot[1] + rx * s + ry * c + dy * w]
}

function mount({ stage, svg, read }, value) {
  const bag = disposer()
  let reach = value
  let over = null
  let act = -1

  const root = mk('g', {}, svg)

  // Calm concentric water ripples under the Kraken, keeping the rest silhouette clear.
  const water = mk('g', {}, root)
  for (const [rx, ry, cls] of [
    [186, 86, 'nf lo dash'],
    [146, 68, 'nf lo dash'],
    [94, 44, 'nf lo'],
    [52, 26, 'nf lo'],
  ]) {
    mk('ellipse', { cx: OX, cy: OY + 46, rx, ry, class: cls }, water)
  }

  // Transform maps logo 1024 space into the 400 x 320 viewBox; vector-effect keeps every stroke crisp.
  const fig = mk('g', { transform: `translate(${OX} ${OY}) scale(${K}) translate(${-LOGO_BOX.cx} ${-LOGO_BOX.cy})` }, root)
  const armsLayer = mk('g', {}, fig)

  const hubX = LOGO_BOX.hub[0]
  const hubY = LOGO_BOX.hub[1]

  const arms = ARM_PATHS.map((def, i) => {
    const pts = samplePath(def.d, 4)
    const dx = def.mark[0] - def.pivot[0]
    const dy = def.mark[1] - def.pivot[1]
    const dist = Math.hypot(dx, dy) || 1
    // Weight stays 0 near the hub so the arm stretches seamlessly from the body and never detaches.
    const weights = pts.map((p) => {
      const along = ((p[0] - def.pivot[0]) * dx + (p[1] - def.pivot[1]) * dy) / (dist * dist)
      return smooth(clamp((along - 0.08) / 0.72, 0, 1))
    })

    const g = mk('g', {}, armsLayer)
    const wall = mk('path', { class: 'fo' }, g)
    const rim = mk('path', { class: 'nf lo' }, g)
    const face = mk('path', { class: 'fo' }, g)
    const edge = mk('path', { class: 'nf sil' }, g)

    // Badge holding the agent mark right in the arm's curl pocket. Ellipse inherits Hairline's plate fill.
    const discR = r2(def.r + 12)
    const badge = mk('g', { transform: `translate(${def.mark[0]} ${def.mark[1]}) scale(0)` }, g)
    mk('ellipse', { rx: discR, ry: discR, class: 'hi' }, badge)
    const mark = MARKS[def.id] || OWN
    const mw = r2(discR * 1.18)
    const markSvg = mk('svg', { x: r2(-mw / 2), y: r2(-mw / 2), width: mw, height: mw, viewBox: mark.box }, badge)
    mk('path', { d: mark.path, class: 'dot', 'fill-rule': 'evenodd' }, markSvg)

    return {
      ...def,
      i,
      pts,
      weights,
      ux: dx / dist,
      uy: dy / dist,
      g,
      wall,
      rim,
      face,
      edge,
      badge,
      push: spring(0),
      tilt: spring(0),
      lift: spring(0),
      show: spring(0, { k: 130, c: 20 }),
      lastKey: '',
      restMark: def.mark,
      restPts: pts.filter((_, k) => k % 3 === 0),
    }
  })

  // Solid collar plate behind the head keeps the neck junction crisp where all eight arms meet.
  const collar = mk('g', {}, fig)
  mk('ellipse', { cx: 508, cy: 526, rx: 46, ry: 30, class: 'fo' }, collar)

  // Head on top of arm roots, keeping both iconic asymmetric eyes as the bright rest mark.
  const headPts = samplePath(HEAD_PATH.d, 5)
  const headFill = `${HEAD_PATH.d}${HEAD_PATH.close}`
  const head = {
    g: mk('g', {}, fig),
    lean: spring(0),
    shiftX: spring(0),
    shiftY: spring(0),
    drawnWall: NaN,
  }
  head.wall = mk('path', { class: 'fo' }, head.g)
  head.rim = mk('path', { d: HEAD_PATH.d, class: 'nf lo' }, head.g)
  head.face = mk('path', { d: headFill, class: 'fo' }, head.g)
  head.edge = mk('path', { d: HEAD_PATH.d, class: 'nf sil' }, head.g)
  head.eyes = HEAD_PATH.eyes.map((d) => mk('path', { d, class: 'sil hi' }, head.g))

  function paintArm(arm, now) {
    const sway = reducedMotion() ? 0 : Math.sin(now / 1700 + arm.i * 1.4)
    const tx = arm.ux * arm.push.x + sway * 2.4
    const ty = arm.uy * arm.push.x - arm.lift.x * 1.6 + sway * 1.9
    const rotDeg = arm.tilt.x + sway * 0.65
    const thick = lerp(THICK_REST, THICK_LIFT, clamp(arm.lift.x / 6, 0, 1))
    const show = clamp(arm.show.x, 0, 1.06)

    // Quantize to skip redundant path writes when settled.
    const key = `${Math.round(tx * 4)}:${Math.round(ty * 4)}:${Math.round(rotDeg * 10)}:${Math.round(thick * 2)}:${Math.round(show * 100)}`
    if (key === arm.lastKey) return
    arm.lastKey = key

    const rotRad = (rotDeg * Math.PI) / 180
    const bent =
      tx === 0 && ty === 0 && rotRad === 0
        ? arm.pts
        : arm.pts.map((p, k) => bendPoint(p, arm.weights[k], tx, ty, rotRad, arm.pivot))

    const isRest = Math.abs(tx) < 0.05 && Math.abs(ty) < 0.05 && Math.abs(rotRad) < 0.001
    const edgeD = isRest ? arm.d : open(bent)
    const fillD = `${edgeD}L${hubX} ${hubY}Z`
    const h = r2(thick)

    arm.wall.setAttribute('d', `${fillD} ${buildWall(bent, h)}`)
    arm.rim.setAttribute('d', edgeD)
    arm.rim.setAttribute('transform', `translate(0 ${h})`)
    arm.face.setAttribute('d', fillD)
    arm.edge.setAttribute('d', edgeD)

    if (show <= 0.015) {
      arm.badge.style.display = 'none'
    } else {
      arm.badge.style.display = ''
      const mp = bendPoint(arm.mark, 1, tx, ty, rotRad, arm.pivot)
      arm.badge.setAttribute('transform', `translate(${r2(mp[0])} ${r2(mp[1])}) scale(${r2(show)})`)
    }
  }

  function paintHead(now) {
    const bob = reducedMotion() ? 0 : Math.sin(now / 2100) * 3.0
    const sway = reducedMotion() ? 0 : Math.sin(now / 2600) * 0.8
    const sx = head.shiftX.x
    const sy = head.shiftY.x + bob
    const rot = head.lean.x + sway
    head.g.setAttribute('transform', `translate(${r2(sx)} ${r2(sy)}) rotate(${r2(rot)} 508 518)`)
    const thick = THICK_REST * 1.08
    if (thick !== head.drawnWall) {
      head.drawnWall = thick
      head.wall.setAttribute('d', `${headFill} ${buildWall(headPts, thick)}`)
      head.rim.setAttribute('transform', `translate(0 ${r2(thick)})`)
    }
  }

  const B = register(stage, (dt, now) => {
    let moves = false
    for (const arm of arms) {
      for (const s of [arm.push, arm.tilt, arm.lift, arm.show]) if (stepS(s, dt)) moves = true
      paintArm(arm, now)
    }
    for (const s of [head.lean, head.shiftX, head.shiftY]) if (stepS(s, dt)) moves = true
    paintHead(now)
    return moves || !reducedMotion()
  })
  bag.add(B.unregister)

  /** Picks the arm whose resting shape or curl pocket is nearest the pointer (Rule 01). */
  function nearest(viewPt) {
    const [lx, ly] = toLogo(viewPt)
    // Inside the head dome itself stays at rest so hovering the face keeps the eyes bright.
    if (Math.hypot((lx - 508) / 76, (ly - 356) / 140) < 1) return -1
    let best = -1
    let bestD = Infinity
    for (const arm of arms) {
      const dMark = Math.hypot(arm.restMark[0] - lx, arm.restMark[1] - ly) * 0.85
      let dCurve = Infinity
      for (const p of arm.restPts) {
        const d = Math.hypot(p[0] - lx, p[1] - ly)
        if (d < dCurve) dCurve = d
      }
      const d = Math.min(dMark, dCurve)
      if (d < bestD) {
        bestD = d
        best = arm.i
      }
    }
    return best
  }

  function retarget() {
    act = over ? nearest(over) : -1
    const [lx, ly] = over ? toLogo(over) : [LOGO_BOX.cx, LOGO_BOX.cy]
    for (const arm of arms) {
      const isAct = arm.i === act
      const sign = arm.ux >= 0 ? 1 : -1
      arm.push.t = isAct ? MAX_REACH * reach : 0
      arm.lift.t = isAct ? clamp(5.2 * reach, 2.2, 6.2) : 0
      arm.tilt.t = isAct ? sign * clamp(3.0 * reach, 1.2, 4.0) : 0
      arm.show.t = isAct ? 1 : 0
      arm.edge.classList.toggle('hi', isAct)
      if (isAct && arm.g.nextSibling) armsLayer.appendChild(arm.g)
    }
    head.shiftX.t = over ? clamp((lx - LOGO_BOX.cx) / 40, -9, 9) : 0
    head.shiftY.t = over ? clamp((ly - LOGO_BOX.cy) / 80, -4, 4) : 0
    head.lean.t = over ? clamp((lx - LOGO_BOX.cx) / 90, -4.5, 4.5) : 0
    for (const eye of head.eyes) eye.classList.toggle('hi', act < 0)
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
    'The Kraken of the logo, split into a head and eight thick arms: the arm under the pointer reaches out and holds its mark.',
  rules: [1, 3, 4, 5, 6, 9],
  range: [0.4, 0.8, 1.2],
  tour: [
    toView([358, 272]).map(r2),
    toView([724, 302]).map(r2),
    toView([806, 442]).map(r2),
    toView([252, 668]).map(r2),
    null,
  ],
  mount,
}
