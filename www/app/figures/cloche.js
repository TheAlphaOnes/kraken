import { HL } from './kernel'
/**
 * Cloche: marbles under a glass dome on a round foot. They roll after the pointer, and stop where the glass is,
 * however far the pointer goes: what is inside stays inside. At rest they lie in a loose heap with one bright. The
 * slider is how tightly they follow.
 */
const { Cam, circ, disposer, facing, fit, hull, mk, open, place, pointer, poly, prism, proj, put, register } = HL
const { ringAt, run, solid, spring, stepS, unproj } = HL

const R = 58,
  GLASS = 48,
  WALL = 46,
  BALL = 7.2
/** Where the marbles lie around the middle of the heap. */
const HEAP = [
  [0, 0],
  [15, 2],
  [-14, 4],
  [7, 14],
  [-7, -14],
  [9, -13],
  [-8, 17],
  [22, 15],
  [-22, -9],
  [24, -12],
  [-3, 30],
]
const START = [4, 6]

function mount({ stage, svg, read }, value) {
  const bag = disposer()
  const S = 1.72,
    C = Cam(45, 0.5, S)
  fit(
    C,
    [
      [-41, -41, 0],
      [41, 41, -8],
      [41, -41, 0],
      [-41, 41, 0],
      [0, 0, WALL + GLASS + 12],
    ],
    200,
    166,
  )
  const P = proj(C),
    front = facing(C)
  let tight = value,
    over = null

  const g = mk('g', {}, svg)
  put(solid(g), prism(P, front, circ(R, 72), circ(R - 2.2, 72), -8, 0))
  const glass = circ(GLASS, 72)
  mk('path', { d: poly(ringAt(P, glass, 0)), class: 'nf lo' }, g)
  mk('path', { d: poly(ringAt(P, circ(GLASS - 2.4, 72), 0)), class: 'nf lo' }, g)

  const balls = HEAP.map(([x, y]) => {
    const el = mk('g', {}, g)
    return {
      x: spring(START[0] + x),
      y: spring(START[1] + y),
      home: [x, y],
      el,
      body: mk('ellipse', { rx: BALL * S, ry: BALL * S, class: 'sil' }, el),
      shine: mk('path', { class: 'nf lo' }, el),
    }
  })

  // The dome: straight walls, then half a ball. All of it is glass, so nothing of it is filled.
  const cap = []
  for (let k = 0; k <= 18; k++) {
    const a = (k / 18) * (Math.PI / 2)
    cap.push(...ringAt(P, circ(GLASS * Math.cos(a) + 0.01, 40), WALL + GLASS * Math.sin(a)))
  }
  const dome = mk('path', { d: poly(hull([...ringAt(P, glass, 0), ...cap])), class: 'nf sil' }, g)
  mk('path', { d: open(run(glass, front).map((q) => P(q.u, q.v, WALL))), class: 'nf lo' }, g)
  const light = []
  for (let k = 0; k <= 16; k++) {
    const a = (k / 16) * 1.15,
      r = GLASS * Math.cos(a),
      t = (Math.PI / 180) * 96
    light.push(P(Math.cos(t) * r, Math.sin(t) * r, WALL + GLASS * Math.sin(a)))
  }
  mk('path', { d: open([P(Math.cos(1.676) * GLASS, Math.sin(1.676) * GLASS, 14), ...light]), class: 'nf lo' }, g)
  const knob = solid(g)
  put(knob, prism(P, front, circ(6, 32), circ(4.6, 32), WALL + GLASS, WALL + GLASS + 7))

  const B = register(stage, (dt) => {
    let moves = false
    for (const b of balls) for (const s of [b.x, b.y]) if (stepS(s, dt)) moves = true
    // The nearest to the eye is painted last.
    for (const b of balls.slice().sort((p, q) => p.x.x + p.y.x - q.x.x - q.y.x)) {
      const at = P(b.x.x, b.y.x, BALL),
        r = BALL * S
      place(b.body, at)
      b.shine.setAttribute(
        'd',
        open(
          [0, 1, 2, 3, 4, 5].map((k) => {
            const a = 3.5 + k * 0.19
            return [at[0] + Math.cos(a) * r * 0.66, at[1] + Math.sin(a) * r * 0.66]
          }),
        ),
      )
      if (moves || !b.isPlaced) {
        b.isPlaced = true
        dome.before(b.el)
      }
    }
    return moves
  })
  bag.add(B.unregister)

  function retarget() {
    let [x, y] = over ? unproj(C, over[0], over[1], BALL) : START
    const far = Math.hypot(x, y),
      most = GLASS - BALL - 2,
      isOut = Boolean(over) && far > GLASS
    if (far > most) {
      x *= most / far
      y *= most / far
    }
    balls.forEach((b, i) => {
      const k = over ? tight : 1
      let bx = x + b.home[0] * k,
        by = y + b.home[1] * k
      const d = Math.hypot(bx, by)
      if (d > most) {
        bx *= most / d
        by *= most / d
      }
      b.x.t = bx
      b.y.t = by
      b.body.classList.toggle('hi', i === 0 && !isOut)
    })
    dome.classList.toggle('hi', isOut)
    read.textContent = over ? (isOut ? 'stays inside' : 'yours') : 'rest'
    B.wake()
  }
  retarget()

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
      tight = v
      if (over) retarget()
    },
    destroy: bag.dispose,
  }
}

export default {
  name: 'cloche',
  means: 'Marbles under a glass dome: they roll after the pointer, and stop at the glass.',
  rules: [1, 3, 4, 8],
  range: [1.15, 1, 0.86],
  tour: [[160, 210], [240, 200], [372, 120], null],
  mount,
}
