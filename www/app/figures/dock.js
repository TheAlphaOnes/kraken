import { HL } from './kernel'
/**
 * Dock: a block hangs over the socket that it fits, held by dashed lines. It comes down as the pointer comes near,
 * and lands when the sign-in is approved. The eight dots on its lid are the eight letters of the code. The slider
 * is how close it comes by itself.
 */
const { Cam, clamp, disposer, extremes, facing, fit, flatDot, lerp, mk, place, pointer, prism, proj, put, register } =
  HL
const { poly, ringAt, rings, seg, solid, spring, stepS } = HL

const HIGH = 66,
  LOW = -7

function mount({ stage, svg, read }, value) {
  const bag = disposer()
  const C = Cam(45, 0.5, 1.72)
  fit(
    C,
    [
      [-56, -44, -16],
      [56, 44, -16],
      [56, -44, 0],
      [-56, 44, 0],
      [0, 0, 104],
    ],
    200,
    166,
  )
  const P = proj(C),
    front = facing(C)
  let near = value,
    over = null,
    isIn = false

  const g = mk('g', {}, svg)
  const [foot, lip] = rings(-56, -44, 56, 44, 12, 2)
  put(solid(g), prism(P, front, foot, lip, -16, 0))
  const [hole, deep] = rings(-33, -23, 33, 23, 8, 2)
  mk('path', { d: poly(ringAt(P, hole, 0)) }, g)
  mk('path', { d: poly(ringAt(P, deep, 0)), class: 'nf lo' }, g)
  for (const x of [-44, 44]) place(flatDot(g, C, 1.6, 'dot off'), P(x, 0, 0))

  const guides = mk('path', { class: 'nf dash' }, g)
  const block = solid(g),
    [ring, inner] = rings(-31, -21, 31, 21, 7, 2)
  const dots = Array.from({ length: 8 }, () => flatDot(g, C, 1.7, 'dot m'))
  const z = spring(HIGH * 0.72)
  let drawn = NaN

  const B = register(stage, (dt) => {
    const moves = stepS(z, dt)
    if (z.x !== drawn) {
      drawn = z.x
      const base = Math.max(0, drawn),
        top = drawn + 24
      guides.setAttribute(
        'd',
        base > 0.5
          ? extremes(P, ring)
              .map((q) => seg(P(q.u, q.v, 0), P(q.u, q.v, base)))
              .join('')
          : '',
      )
      put(block, prism(P, front, ring, inner, base, top))
      dots.forEach((dot, k) => place(dot, P(((k % 4) - 1.5) * 9 + (k % 4 > 1 ? 3 : -3), k < 4 ? -6 : 6, top)))
    }
    return moves
  })
  bag.add(B.unregister)

  function retarget() {
    const far = over ? clamp(Math.hypot(over[0] - 200, over[1] - 170) / 170, 0, 1) : 0.72
    z.t = isIn ? LOW : over ? lerp(near, HIGH, far) : HIGH * far
    for (const dot of dots) dot.classList.toggle('m', !isIn)
    block.sil.classList.toggle('hi', true)
    read.textContent = isIn ? 'signed in' : over ? 'waiting' : 'rest'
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
      near = v
      retarget()
    },
    /** The sign-in was approved, so the block lands. */
    land: (now) => {
      isIn = now
      retarget()
    },
    destroy: bag.dispose,
  }
}

export default {
  name: 'dock',
  means: 'A block hangs over the socket it fits, and comes down as the pointer comes near.',
  rules: [3, 5, 8, 9],
  range: [30, 12, 3],
  tour: [[90, 90], [200, 170], [300, 120], null],
  mount,
}
