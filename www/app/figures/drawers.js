import { HL } from './kernel'
/**
 * Drawers: a cabinet with a drawer for each chat, and in each drawer a copy of the same small project. The pointer
 * pulls out the one at its height, and its neighbours follow a little, staggered from it. At rest two are left
 * open. The slider is how far one comes out.
 */
const { Cam, clamp, disposer, facing, fit, hull, mk, open, place, pointer, poly, prism, proj, put, register } = HL
const { ringAt, rings, rrect, run, solid, tdone, tset, tval, tween } = HL

const N = 5,
  W = 84,
  D = 66,
  H = 25,
  GAP = 3,
  T = 2.4
const REST = [0, 20, 5, 0, 32]
/** The project, the same in every drawer: where each block stands behind the front, and how tall it is. */
const COPY = [
  [8, 30, 26, 46, 27],
  [34, 34, 50, 46, 21],
  [58, 28, 76, 46, 24],
  [8, 9, 30, 22, 22],
  [40, 8, 54, 24, 28],
  [62, 9, 76, 20, 20],
]
const LR = (points) => (points[0][0] <= points[points.length - 1][0] ? points : points.slice().reverse())

function mount({ stage, svg, read }, value) {
  const bag = disposer()
  const C = Cam(45, 0.5, 1.34),
    tall = N * H + GAP
  fit(
    C,
    [
      [0, 0, tall],
      [W, 0, 0],
      [W, D, 0],
      [0, D + 52, 10],
      [W, D + 52, 0],
    ],
    200,
    164,
  )
  const P = proj(C),
    front = facing(C)
  let reach = value,
    act = -1

  const g = mk('g', {}, svg)
  const [foot, lip] = rings(-4, -4, W + 4, D + 1, 7, 2)
  put(solid(g), prism(P, front, foot, lip, -4, tall))

  const drawers = []
  for (let i = 0; i < N; i++) {
    const z = i * H + GAP,
      box = mk('g', {}, g)
    const on = (ring) => poly(ring.map((q) => P(q.u, D + 1, q.v)))
    mk('path', { d: on(rrect(0, z - 0.6, W, z + H - GAP + 0.6, 3.5, 5)), class: 'lo' }, box)
    const body = mk('path', { class: 'sil' }, box),
      rim = mk('path', { class: 'nf' }, box)
    const blocks = COPY.map(() => solid(box))
    const near = mk('path', { class: 'fo' }, box),
      lines = mk('path', { class: 'nf sil' }, box),
      dim = mk('path', { class: 'nf lo' }, box)
    const dots = Array.from({ length: N }, (_, k) =>
      mk('circle', { r: 1.15, class: k === i ? 'dot m' : 'dot off' }, box),
    )
    drawers.push({ z, body, rim, blocks, near, lines, dim, dots, out: tween(REST[i]), drawn: NaN })
  }

  function draw(d, out) {
    if (out === d.drawn) return
    d.drawn = out
    const y = D + 1 + Math.max(0.01, out) + 2,
      z0 = d.z,
      z1 = d.z + H - GAP
    const outer = rrect(0.5, D - 2, W - 0.5, y, 3, 4),
      inner = rrect(0.5 + T, D - 4, W - 0.5 - T, y - T, 1.6, 4)
    const seen = (q) => q.v > D + 0.9
    d.body.setAttribute(
      'd',
      poly(
        hull([
          ...ringAt(P, outer.filter(seen), z0),
          ...ringAt(P, outer.filter(seen), z1),
          P(0.5, D + 1, z1),
          P(W - 0.5, D + 1, z1),
          P(W - 0.5, D + 1, z0),
        ]),
      ),
    )
    const opens = inner.filter((q) => q.v > D + 1)
    d.rim.setAttribute(
      'd',
      out > T + 1 ? poly([P(0.5 + T, D + 1, z1), ...LR(ringAt(P, opens, z1)), P(W - 0.5 - T, D + 1, z1)]) : '',
    )
    d.blocks.forEach((block, k) => {
      const [x0, b0, x1, b1, h] = COPY[k],
        far = Math.max(D + 1, y - b1),
        close = y - b0
      if (close - far < 3) return put(block, { sil: '', crease: '' })
      const [ring, crease] = rings(x0, far, x1, close, 2.2, 0.9)
      put(block, prism(P, front, ring, crease, z0 + 2, z0 + h))
    })
    // The near walls again, over what stands in the drawer.
    const walls = run(outer, front),
      top = LR(ringAt(P, walls, z1)),
      low = LR(ringAt(P, walls, z0))
    const edge = opens.length ? LR(ringAt(P, run(inner, front), z1)) : top
    const face =
      out > T + 1
        ? [...edge, top[top.length - 1], ...low.slice().reverse(), top[0]]
        : [...top, ...low.slice().reverse()]
    d.near.setAttribute('d', poly(face))
    d.lines.setAttribute('d', open([top[0], ...low, top[top.length - 1]]) + open(top))
    const onFront = (ring) => poly(ring.map((q) => P(q.u, y, q.v)))
    d.dim.setAttribute(
      'd',
      (out > T + 1 ? open(edge) : '') + onFront(rrect(W / 2 - 11, z1 - 9, W / 2 + 11, z1 - 4.5, 2.2, 5)),
    )
    d.dots.forEach((dot, k) => place(dot, P(9 + k * 4, y, z0 + 5)))
  }

  const B = register(stage, (_dt, now) => {
    let moves = false
    for (const d of drawers) {
      draw(d, tval(d.out, now))
      if (!tdone(d.out, now)) moves = true
    }
    return moves
  })
  bag.add(B.unregister)

  /** The drawer at the height of the pointer, on the front of the cabinet, which never moves. */
  function hit([x, y]) {
    const a = P(0, D + 1, 0),
      b = P(W, D + 1, 0),
      c = P(0, D + 1, 1),
      along = (x - a[0]) / (b[0] - a[0])
    if (along < -0.5 || along > 1.35) return -1
    const z = (y - a[1] - clamp(along, 0, 1) * (b[1] - a[1])) / (c[1] - a[1])
    return z < -26 || z > tall + 26 ? -1 : clamp(Math.floor((z + 8) / H), 0, N - 1)
  }

  function pull(a, force) {
    if (a === act && !force) return
    const now = performance.now(),
      from = a >= 0 ? a : Math.max(0, act)
    act = a
    drawers.forEach((d, i) => {
      tset(d.out, a < 0 ? REST[i] : i === a ? reach : Math.abs(i - a) === 1 ? 5 : 0, now, Math.abs(i - from) * 45)
      for (const line of [d.body, d.lines]) line.classList.toggle('hi', i === (a < 0 ? 4 : a))
    })
    read.textContent = a < 0 ? 'rest' : `worktree ${a + 1}`
    B.wake()
  }
  pull(-1, true)

  bag.add(pointer(stage, { move: (p) => pull(hit(p)), leave: () => pull(-1) }))
  bag.add(() => svg.replaceChildren())
  return {
    set: (v) => {
      reach = v
      if (act >= 0) pull(act, true)
    },
    destroy: bag.dispose,
  }
}

export default {
  name: 'drawers',
  means: 'A cabinet with a drawer for each chat: every drawer holds its own copy of the same project.',
  rules: [1, 2, 5, 6],
  range: [30, 42, 52],
  tour: [[150, 90], [150, 150], [150, 210], null],
  mount,
}
