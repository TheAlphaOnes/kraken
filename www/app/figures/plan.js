import { HL } from './kernel'
/**
 * Plan: a drawing board with the footprints of a system on it, dashed, and the wires between them. Around the
 * pointer the parts stand up out of their footprints, the nearer the higher. At rest the first ones are built.
 * The slider is the radius.
 */
const { Cam, disposer, facing, fit, flatDot, mk, place, pointer, poly, prism, proj, put, register, ringAt, rings } = HL
const { seg, solid, spring, stepS, unproj } = HL

const W = 132
const PARTS = [
  { name: 'gateway', at: [8, 10, 40, 34], h: 46, rest: 30 },
  { name: 'auth', at: [56, 8, 82, 30], h: 54, rest: 13 },
  { name: 'queue', at: [98, 12, 124, 44], h: 30, rest: 0.6 },
  { name: 'api', at: [10, 54, 44, 86], h: 62, rest: 47 },
  { name: 'billing', at: [60, 48, 86, 76], h: 42, rest: 20 },
  { name: 'search', at: [100, 62, 124, 86], h: 50, rest: 0.6 },
  { name: 'store', at: [12, 102, 62, 124], h: 24, rest: 9 },
  { name: 'jobs', at: [82, 98, 124, 122], h: 34, rest: 0.6 },
]
const WIRES = [
  [3, 0],
  [3, 4],
  [4, 1],
  [3, 6],
  [4, 5],
  [5, 2],
  [6, 7],
]
const middle = (p) => [(p.at[0] + p.at[2]) / 2, (p.at[1] + p.at[3]) / 2]

function mount({ stage, svg, read }, value) {
  const bag = disposer()
  const C = Cam(45, 0.5, 1.5)
  fit(
    C,
    [
      [-6, -6, 40],
      [W + 6, W + 6, -6],
      [W + 6, -6, 0],
      [-6, W + 6, 0],
    ],
    200,
    166,
  )
  const P = proj(C),
    front = facing(C)
  let radius = value,
    over = null

  const g = mk('g', {}, svg)
  const [board, lip] = rings(-6, -6, W + 6, W + 6, 8, 2)
  put(solid(g), prism(P, front, board, lip, -5, 0))
  // The pins that hold the sheet, and the sheet.
  mk('path', { d: poly(ringAt(P, rings(0, 0, W, W, 3, 1)[0], 0)), class: 'nf lo' }, g)
  for (const [x, y] of [
    [4, 4],
    [W - 4, 4],
    [4, W - 4],
    [W - 4, W - 4],
  ])
    place(flatDot(g, C, 1, 'dot off'), P(x, y, 0))
  for (const [a, b] of WIRES) {
    const [ax, ay] = middle(PARTS[a]),
      [bx, by] = middle(PARTS[b])
    mk('path', { d: seg(P(ax, ay, 0), P(bx, ay, 0)) + seg(P(bx, ay, 0), P(bx, by, 0)), class: 'nf lo' }, g)
  }

  const parts = PARTS.map((p) => ({ ...p, mid: middle(p), sp: spring(p.rest, { eps: 0.04 }), drawn: NaN }))
  for (const p of parts) {
    const [x0, y0, x1, y1] = p.at
    mk('path', { d: poly(ringAt(P, rings(x0 - 3, y0 - 3, x1 + 3, y1 + 3, 5, 1)[0], 0)), class: 'dash' }, g)
  }
  for (const p of parts.slice().sort((a, b) => a.mid[0] + a.mid[1] - b.mid[0] - b.mid[1])) {
    ;[p.ring, p.inner] = rings(...p.at, 4, 1.3)
    p.el = solid(g)
  }
  const first = parts[3]
  let chosen = first

  const B = register(stage, (dt) => {
    let moves = false
    for (const p of parts) {
      if (stepS(p.sp, dt)) moves = true
      const h = Math.max(0.6, p.sp.x)
      if (h !== p.drawn) put(p.el, prism(P, front, p.ring, p.inner, 0, (p.drawn = h)))
      p.el.sil.classList.toggle('hi', p === chosen)
    }
    return moves
  })
  bag.add(B.unregister)

  function retarget() {
    chosen = first
    if (over) {
      // Above the sheet, because that is where the eye takes a part that stands.
      const [x, y] = unproj(C, over[0], over[1], 10)
      const far = parts.map((p) => Math.hypot(p.mid[0] - x, p.mid[1] - y))
      chosen = parts[far.indexOf(Math.min(...far))]
      parts.forEach((p, i) => {
        p.sp.t = p === chosen ? p.h : Math.max(0.6, p.h * 0.8 * Math.exp(-((far[i] / radius) ** 2)))
      })
    } else for (const p of parts) p.sp.t = p.rest
    read.textContent = over ? chosen.name : 'rest'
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
      radius = v
      if (over) retarget()
    },
    destroy: bag.dispose,
  }
}

export default {
  name: 'plan',
  means: 'A drawing board: the parts of a system stand up out of their footprints around the pointer.',
  rules: [1, 3, 5, 6],
  range: [30, 52, 84],
  tour: [[200, 70], [292, 150], [200, 205], null],
  mount,
}
