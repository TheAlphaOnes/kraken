import { HL } from './kernel'
/**
 * Ledger: what was received from one person, as a field of bars. Each row is a kind of report and each column a
 * day. The bar under the pointer takes the bright stroke and its day rises with it. At rest the newest day is
 * bright. The heights are real numbers, given with `data`. The slider is the lift.
 */
const { Cam, clamp, disposer, facing, fit, mk, pointer, prism, proj, put, register, rings, solid, spring, stepS } = HL
const { unproj } = HL

const CELL = 14,
  ROW = 26,
  TALL = 58
const SAMPLE = {
  days: Array.from({ length: 14 }, (_, i) => `day ${i + 1}`),
  rows: [
    { name: 'performance', counts: [6, 9, 14, 11, 3, 0, 8, 22, 31, 18, 12, 9, 26, 17] },
    { name: 'usage', counts: [12, 20, 34, 28, 9, 2, 17, 48, 60, 41, 25, 18, 52, 37] },
    { name: 'crash', counts: [0, 1, 0, 0, 0, 0, 2, 0, 1, 0, 0, 0, 3, 0] },
  ],
}

function mount({ stage, svg, read, data = SAMPLE }, value) {
  const bag = disposer()
  const X = data.days.length * CELL,
    Y = data.rows.length * ROW
  const C = Cam(45, 0.5, 1.42)
  fit(
    C,
    [
      [-6, -6, TALL * 0.7],
      [X + 6, Y + 6, -6],
      [X + 6, -6, 0],
      [-6, Y + 6, 0],
    ],
    200,
    166,
  )
  const P = proj(C),
    front = facing(C)
  let lift = value,
    chosen = null

  const g = mk('g', {}, svg)
  const [board, lip] = rings(-6, -6, X + 6, Y + 6, 8, 2)
  put(solid(g), prism(P, front, board, lip, -6, 0))
  // Roots, so that one busy day does not flatten all the others.
  const most = Math.sqrt(Math.max(1, ...data.rows.flatMap((row) => row.counts)))
  const bars = data.rows.flatMap((row, j) =>
    row.counts.map((count, i) => ({ i, j, count, h: count ? 3 + (Math.sqrt(count) / most) * (TALL - 3) : 0.7 })),
  )
  bars.sort((a, b) => a.i * CELL + a.j * ROW - b.i * CELL - b.j * ROW)
  for (const bar of bars) {
    ;[bar.ring, bar.inner] = rings(
      bar.i * CELL + 2,
      bar.j * ROW + 5,
      (bar.i + 1) * CELL - 2,
      (bar.j + 1) * ROW - 5,
      3,
      1,
    )
    bar.sp = spring(bar.h, { eps: 0.04 })
    bar.el = solid(g)
  }
  const newest = bars.filter((bar) => bar.count).sort((a, b) => b.i - a.i || b.h - a.h)[0] ?? null

  const B = register(stage, (dt) => {
    let moves = false
    for (const bar of bars) {
      if (stepS(bar.sp, dt)) moves = true
      if (bar.sp.x !== bar.drawn)
        put(bar.el, prism(P, front, bar.ring, bar.inner, 0, Math.max(0.7, (bar.drawn = bar.sp.x))))
    }
    return moves
  })
  bag.add(B.unregister)

  function choose(next) {
    chosen = next
    for (const bar of bars) {
      bar.sp.t = bar.h + (chosen && bar.count && bar.i === chosen.i ? lift : 0)
      bar.el.sil.classList.toggle('hi', bar === (chosen ?? newest))
    }
    read.textContent = chosen ? `${data.days[chosen.i]} · ${data.rows[chosen.j].name} ${chosen.count}` : 'rest'
    B.wake()
  }
  choose(null)

  bag.add(
    pointer(stage, {
      move: (p) => {
        // The bar that stands there at rest, the nearest to the eye first. Else the ground tells.
        const seen = bars.findLast((bar) => {
          const x0 = bar.i * CELL + 2,
            y0 = bar.j * ROW + 5,
            x1 = x0 + CELL - 4,
            y1 = y0 + ROW - 10
          return (
            p[0] > P(x0, y1, 0)[0] &&
            p[0] < P(x1, y0, 0)[0] &&
            p[1] > P((x0 + x1) / 2, (y0 + y1) / 2, bar.h)[1] - 4 &&
            p[1] < P(x1, y1, 0)[1]
          )
        })
        if (seen?.count) return choose(seen)
        const [x, y] = unproj(C, p[0], p[1], 4)
        if (x < -CELL * 2 || x > X + CELL * 2 || y < -ROW || y > Y + ROW) return choose(null)
        const i = clamp(Math.floor(x / CELL), 0, data.days.length - 1),
          j = clamp(Math.floor(y / ROW), 0, data.rows.length - 1)
        choose(bars.find((bar) => bar.i === i && bar.j === j))
      },
      leave: () => choose(null),
    }),
  )
  bag.add(() => svg.replaceChildren())
  return {
    set: (v) => {
      lift = v
      choose(chosen)
    },
    destroy: bag.dispose,
  }
}

export default {
  name: 'ledger',
  means: 'A field of bars, a row for each kind of report and a column for each day.',
  rules: [1, 5, 8, 10],
  range: [3, 8, 14],
  tour: [[130, 130], [210, 170], [280, 215], null],
  mount,
}
