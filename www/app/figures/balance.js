import { HL } from './kernel'
/**
 * Balance: a pair of scales with a block on one pan and a pile of sheets on the other. It tips to the side of the
 * pointer, and both pans hang straight all the time. At rest it leans a little. The slider is how far it tips.
 */
const { Cam, circ, clamp, disposer, facing, fit, hull, mk, pointer, poly, prism, proj, put, register, ringAt } = HL
const { rings, seg, solid, spring, stepS } = HL

const ARM = 46,
  TOP = 88,
  HANG = 40,
  PAN = 21,
  SIDE = Math.SQRT1_2
const REST = 0.13

function mount({ stage, svg, read }, value) {
  const bag = disposer()
  const C = Cam(45, 0.5, 1.62)
  fit(
    C,
    [
      [-52, 52, 20],
      [52, -52, 20],
      [26, 26, -9],
      [0, 0, TOP + 12],
    ],
    200,
    166,
  )
  const P = proj(C),
    front = facing(C)
  let most = value,
    over = null

  const g = mk('g', {}, svg)
  put(solid(g), prism(P, front, circ(27, 64), circ(24.8, 64), -9, -3))
  put(solid(g), prism(P, front, circ(17, 64), circ(15.2, 64), -3, 2))
  put(solid(g), prism(P, front, circ(3.4, 32), circ(2, 32), 2, TOP))

  const beam = mk('path', { class: 'sil' }, g)
  const knob = solid(g)
  put(knob, prism(P, front, circ(5, 32), circ(3.2, 32), TOP - 2, TOP + 9))

  const pans = [-1, 1].map((side) => {
    const ropes = mk('path', { class: 'nf lo' }, g)
    const dish = solid(g)
    const load = side < 0 ? [solid(g)] : [0, 1, 2].map(() => solid(g))
    return { side, ropes, dish, load, near: mk('path', { class: 'nf' }, g) }
  })
  const tilt = spring(REST)
  let drawn = NaN

  function draw(a) {
    const end = (side) => {
      const r = Math.cos(a) * ARM * side
      return [r * SIDE, -r * SIDE, TOP + 2 - Math.sin(a) * ARM * side]
    }
    const thick = (at, h) => [-h, h].map((z) => P(at[0], at[1], at[2] + z))
    beam.setAttribute('d', poly(hull([...thick(end(-1), 1.2), ...thick([0, 0, TOP + 2], 3.4), ...thick(end(1), 1.2)])))
    for (const pan of pans) {
      const [x, y, z] = end(pan.side),
        floor = z - HANG
      const around = (r, n) => circ(r, n).map((q) => ({ ...q, u: q.u + x, v: q.v + y }))
      put(pan.dish, prism(P, front, around(PAN, 56), around(PAN - 2, 56), floor - 4, floor))
      const hook = P(x, y, z)
      const to = (t) => seg(hook, P(x + Math.cos(t) * (PAN - 1), y + Math.sin(t) * (PAN - 1), floor))
      // Two ropes go behind what lies on the pan, and one comes down in front of it.
      pan.ropes.setAttribute('d', to(Math.PI * 1.02) + to(Math.PI * 1.48))
      pan.near.setAttribute('d', to(Math.PI * 0.25))
      if (pan.side < 0) {
        const [ring, inner] = rings(x - 9, y - 9, x + 9, y + 9, 4, 1.8)
        put(pan.load[0], prism(P, front, ring, inner, floor, floor + 17))
      } else {
        pan.load.forEach((sheet, i) => {
          const s = [0, 1.6, -1][i]
          const [ring, inner] = rings(x - 11 + s, y - 8 - s, x + 11 + s, y + 8 - s, 3, 1.4)
          put(sheet, prism(P, front, ring, inner, floor + i * 3.4, floor + i * 3.4 + 2.6))
        })
      }
    }
  }

  const B = register(stage, (dt) => {
    const moves = stepS(tilt, dt)
    if (tilt.x !== drawn) {
      drawn = tilt.x
      draw(drawn)
    }
    return moves
  })
  bag.add(B.unregister)

  function retarget() {
    // A finger on the middle holds it even.
    const far = over ? clamp((over[0] - 200) / 110, -1, 1) : 0
    const isEven = Boolean(over) && Math.abs(far) < 0.14
    tilt.t = over ? (isEven ? 0 : far * most) : REST
    const side = over ? (isEven ? 0 : Math.sign(far)) : -1
    for (const pan of pans) for (const el of pan.load) el.sil.classList.toggle('hi', pan.side === side)
    knob.sil.classList.toggle('hi', side === 0)
    read.textContent = over ? ['yours', 'even', 'ours'][side + 1] : 'rest'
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
      most = v
      retarget()
    },
    destroy: bag.dispose,
  }
}

export default {
  name: 'balance',
  means: 'A pair of scales that tips to the side of the pointer, and is even in the middle.',
  rules: [1, 5, 8, 9],
  range: [0.22, 0.34, 0.46],
  tour: [[90, 180], [310, 180], [200, 110], null],
  mount,
}
