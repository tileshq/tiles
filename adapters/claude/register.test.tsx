// claude plugin test adapters/claude
//
// Each test mounts a component through the mod on the engine's own kit; the
// `ui.render` hook on `on` stands for what Claude Code draws beneath the mod.
import { expect, test } from 'claude-code/testing'

// The chart tool as Claude Code names it (ADR-116), then the same tool under
// an older Tiles server's name, whose cards still show: both hooks take both.
const TOOLS = ['mcp__tiles__chart', 'mcp__tiles__tiles_chart'] as const
const PNG = '/tmp/cache/cards/a1b2c3.png'
const OUTPUT = `Tiles drew "Signups" as a column card (id a1b2c3, 52x12 cells).\n  PNG: ${PNG}`
const CALL = {
  tool: TOOLS[0] as string,
  input: {},
  isRunning: false,
  isErrored: false,
  isInterrupted: false,
  output: OUTPUT,
}
const GROUP = {
  plugin: 'tiles',
  surface: 'terminal',
  component: 'ToolGroup',
  requestId: 'group',
  props: { calls: [CALL], isActive: false, isExpanded: false },
} as const
const ROW = {
  plugin: 'tiles',
  surface: 'terminal',
  component: 'ToolResult',
  requestId: 'row',
  props: { tool_use_id: 'row', tool: CALL.tool, output: OUTPUT, isErrored: false, isExpanded: true },
} as const

const engineLine = on =>
  on('ui.render', ($, e) => {
    const { Text } = $.ui.resolve(e)
    return <Text>Called tiles</Text>
  })

const engineRow = on =>
  on('ui.render', ($, e) => {
    const { Text } = $.ui.resolve(e)
    return <Text>raw result</Text>
  })

for (const tool of TOOLS) {
  test(`the default view draws the card under the folded line (${tool})`, async ($, on) => {
    engineLine(on)
    const ui = await $.ui.mount({ ...GROUP, props: { ...GROUP.props, calls: [{ ...CALL, tool }] } })
    expect((await ui.find({ type: 'Text', text: /Called tiles/ }))?.text).toBe('Called tiles')
    expect((await ui.find({ type: 'Image' }))?.props.source).toEqual({ file: PNG, format: 'png' })
    expect((await ui.find({ type: 'Image' }))?.props.alt).toBe('Signups')
    await ui.unmount()
  })

  test(`the expanded row still draws the card in place of the result (${tool})`, async ($, on) => {
    engineRow(on)
    const ui = await $.ui.mount({ ...ROW, props: { ...ROW.props, tool } })
    expect((await ui.find({ type: 'Image' }))?.props.source).toEqual({ file: PNG, format: 'png' })
    expect((await ui.find({ type: 'Image' }))?.props.alt).toBe('Signups')
    expect(await ui.find({ type: 'Text', text: /raw result/ })).toBeUndefined()
    await ui.unmount()
  })
}

// The Mac pass of 2026-11-30: a card drawn in a wide pane, then a split
// narrowed the pane to 39 columns by 45 rows. The card stayed 52 columns
// wide and Claude Code cut it at the pane's edge.
const NARROWED = { columns: 39, rows: 45 }

test('a card wider than the pane is drawn within it, its shape kept', async ($, on) => {
  engineLine(on)
  const ui = await $.ui.mount({ ...GROUP, viewport: NARROWED })
  expect((await ui.find({ type: 'Image' }))?.props).toMatchObject({ columns: 39, rows: 9 })
  await ui.unmount()
})

test("in a result row the card is fitted right of the row's indent", async ($, on) => {
  engineRow(on)
  const ui = await $.ui.mount({ ...ROW, viewport: NARROWED })
  expect((await ui.find({ type: 'Image' }))?.props).toMatchObject({ columns: 34, rows: 8 })
  await ui.unmount()
})

test("in a pane no wider than a result row's indent the card keeps one column", async ($, on) => {
  engineRow(on)
  const ui = await $.ui.mount({ ...ROW, viewport: { columns: 3, rows: 45 } })
  expect((await ui.find({ type: 'Image' }))?.props).toMatchObject({ columns: 1, rows: 1 })
  await ui.unmount()
})

test('each card of a folded run is fitted on its own', async ($, on) => {
  engineLine(on)
  const narrow = { ...CALL, output: OUTPUT.replace('52x12', '30x10').replaceAll('a1b2c3', 'd4e5f6') }
  const ui = await $.ui.mount({ ...GROUP, viewport: NARROWED, props: { ...GROUP.props, calls: [CALL, narrow] } })
  const images = await ui.findAll({ type: 'Image' })
  expect(images.map(image => [image.props.columns, image.props.rows])).toEqual([[39, 9], [30, 10]])
  await ui.unmount()
})

test('a card that fits, or a pane not measured, keeps its own size', async ($, on) => {
  engineLine(on)
  for (const viewport of [{ columns: 120, rows: 45 }, { columns: 52, rows: 45 }, undefined]) {
    const ui = await $.ui.mount({ ...GROUP, viewport })
    expect((await ui.find({ type: 'Image' }))?.props).toMatchObject({ columns: 52, rows: 12 })
    await ui.unmount()
  }
})

test('an expanded group is left to its rows', async ($, on) => {
  engineLine(on)
  const ui = await $.ui.mount({ ...GROUP, props: { ...GROUP.props, isExpanded: true } })
  expect(await ui.find({ type: 'Image' })).toBeUndefined()
  await ui.unmount()
})

test('a group with no finished chart is left to Claude Code', async ($, on) => {
  engineLine(on)
  const calls = [{ ...CALL, tool: 'Read' }, { ...CALL, isErrored: true }, { ...CALL, output: undefined, isRunning: true }]
  const ui = await $.ui.mount({ ...GROUP, props: { ...GROUP.props, calls } })
  expect(await ui.find({ type: 'Image' })).toBeUndefined()
  expect((await ui.find({ type: 'Text', text: /Called tiles/ }))?.text).toBe('Called tiles')
  await ui.unmount()
})

test('a folded run draws each finished chart, in the order the model made them', async ($, on) => {
  engineLine(on)
  const png = '/tmp/cache/cards/d4e5f6.png'
  const second = { ...CALL, output: `Tiles drew "Churn" as a line card (id d4e5f6, 40x10 cells).\n  PNG: ${png}` }
  const ui = await $.ui.mount({ ...GROUP, props: { ...GROUP.props, calls: [CALL, { ...CALL, tool: 'Read' }, second] } })
  const images = await ui.findAll({ type: 'Image' })
  expect(images.map(image => image.props.source.file)).toEqual([PNG, png])
  await ui.unmount()
})

test("a row of another tool, or a chart's error, is left to Claude Code", async ($, on) => {
  engineRow(on)
  const rows = [
    { tool: 'Read' },
    { tool: 'mcp__tiles__theme' },
    { tool: 'mcp__other__chart' },
    ...TOOLS.map(tool => ({ tool, isErrored: true })),
  ]
  for (const row of rows) {
    const ui = await $.ui.mount({ ...ROW, props: { ...ROW.props, ...row } })
    expect(await ui.find({ type: 'Image' })).toBeUndefined()
    expect((await ui.find({ type: 'Text', text: /raw result/ }))?.text).toBe('raw result')
    await ui.unmount()
  }
})

for (const surface of ['desktop', 'vscode', 'mobile'] as const) {
  for (const tool of TOOLS) {
    test(`${surface}, which has no Image, keeps Claude Code's own row (${tool})`, async ($, on) => {
      engineRow(on)
      const row = await $.ui.mount({ ...ROW, surface, props: { ...ROW.props, tool } })
      expect((await row.find({ type: 'Text', text: /raw result/ }))?.text).toBe('raw result')
      await row.unmount()
      const group = await $.ui.mount({ ...GROUP, surface, props: { ...GROUP.props, calls: [{ ...CALL, tool }] } })
      expect((await group.find({ type: 'Text', text: /raw result/ }))?.text).toBe('raw result')
      await group.unmount()
    })
  }
}
