// Tiles for Claude Code (ADR-004): draws a tiles_chart result as the card
// itself, in place of the tool's result row.
//
// Claude Code 2.1.302 mod API (the plugin-authoring types, claude-code.d.ts):
// a `ui.render` hook on the `ToolResult` component receives the tool's name
// and output; `Image` takes `{ file, format: 'png' }`, the terminal reads the
// file itself, and where the terminal shows no pixels it draws `alt` dim in the
// picture's place. It also draws `alt` until the picture is drawn: the types do
// not say so, recorded sessions showed it. Image shows pixels in kitty and
// Ghostty today, so `tiles run claude` loads this mod there and uses the
// wrapper elsewhere.
//
// The default view can fold a tiles_chart call into a `ToolGroup` line
// (`Called tiles`), which raises no `ToolResult`; the group's hook draws the
// cards under that line. Ctrl+O expands the group into rows, and the
// `ToolResult` hook draws there.
//
// Claude Code raises both on every surface attached to the session (the
// desktop app, VS Code, the phone), and only the terminal has `Image`, so both
// hooks match `terminal` alone: anywhere else a hook would replace the result
// with an empty row.

import type { Register } from 'claude-code'

import { cardFrom, cardsIn, isChart } from './card'

export const register: Register = on => {
  on('ui.render', { component: 'ToolResult', surface: 'terminal' }, async ($, e, next) => {
    if (!isChart(e.props.tool) || e.props.isErrored) {
      return next(e)
    }
    const card = cardFrom(e.props.output)
    if (card === null) {
      return next(e)
    }
    const { Box, Image } = $.ui.resolve(e)
    return (
      <Box flexDirection="column">
        <Image
          key={card.id}
          source={{ file: card.png, format: 'png' }}
          columns={card.cols}
          rows={card.rows}
          alt={card.alt}
        />
      </Box>
    )
  })

  on('ui.render', { component: 'ToolGroup', surface: 'terminal' }, async ($, e, next) => {
    const cards = e.props.isExpanded ? [] : cardsIn(e.props.calls)
    if (cards.length === 0) {
      return next(e)
    }
    const line = await next(e)
    const { Box, Image } = $.ui.resolve(e)
    return (
      <Box flexDirection="column">
        {line}
        {cards.map((card, i) => (
          <Image
            key={`${card.id}-${i}`}
            source={{ file: card.png, format: 'png' }}
            columns={card.cols}
            rows={card.rows}
            alt={card.alt}
          />
        ))}
      </Box>
    )
  })
}
