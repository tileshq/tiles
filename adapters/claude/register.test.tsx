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

// ADR-083: a card that would stand under 30 columns, the narrowest card
// Tiles lays out, is its title instead, cut where the pane is narrower.
const TITLE = { type: 'Text', text: /Signups/ } as const

test('under 30 columns a card wider than the pane is its title', async ($, on) => {
  engineLine(on)
  for (const columns of [29, 24, 3]) {
    const ui = await $.ui.mount({ ...GROUP, viewport: { columns, rows: 45 } })
    expect(await ui.find({ type: 'Image' })).toBeUndefined()
    expect((await ui.find(TITLE))?.text).toBe('Signups')
    expect((await ui.find(TITLE))?.props.wrap).toBe('truncate-end')
    expect((await ui.find({ type: 'Text', text: /Called tiles/ }))?.text).toBe('Called tiles')
    await ui.unmount()
  }
})

test('at 30 columns and wider, or in a pane not measured, the card stays a picture', async ($, on) => {
  engineLine(on)
  for (const viewport of [{ columns: 30, rows: 45 }, { columns: 120, rows: 45 }, undefined]) {
    const ui = await $.ui.mount({ ...GROUP, viewport })
    expect((await ui.find({ type: 'Image' }))?.props.source).toEqual({ file: PNG, format: 'png' })
    expect(await ui.find(TITLE)).toBeUndefined()
    await ui.unmount()
  }
})

test("in a result row the 30 columns are counted right of the row's indent", async ($, on) => {
  engineRow(on)
  const title = await $.ui.mount({ ...ROW, viewport: { columns: 34, rows: 45 } })
  expect(await title.find({ type: 'Image' })).toBeUndefined()
  expect((await title.find(TITLE))?.text).toBe('Signups')
  expect(await title.find({ type: 'Text', text: /raw result/ })).toBeUndefined()
  await title.unmount()
  const picture = await $.ui.mount({ ...ROW, viewport: { columns: 35, rows: 45 } })
  expect((await picture.find({ type: 'Image' }))?.props.source).toEqual({ file: PNG, format: 'png' })
  await picture.unmount()
})

test('under 30 columns a card that fits keeps its picture, beside one that does not', async ($, on) => {
  engineLine(on)
  const png = '/tmp/cache/cards/d4e5f6.png'
  const small = { ...CALL, output: `Tiles drew "Churn" as a line card (id d4e5f6, 20x8 cells).\n  PNG: ${png}` }
  const ui = await $.ui.mount({ ...GROUP, viewport: { columns: 24, rows: 45 }, props: { ...GROUP.props, calls: [CALL, small] } })
  expect((await ui.findAll({ type: 'Image' })).map(image => image.props.source.file)).toEqual([png])
  expect((await ui.find(TITLE))?.text).toBe('Signups')
  expect(await ui.find({ type: 'Text', text: /Churn/ })).toBeUndefined()
  await ui.unmount()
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
