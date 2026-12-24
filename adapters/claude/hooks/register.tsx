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
//
// A card wider than the room `e.viewport.columns` leaves, less the indent of
// the row it stands in, when that room is under 30 columns, the narrowest card
// Tiles lays out, is its title instead, cut with an ellipsis, as Pi's is
// (ADR-083); a resize that makes room draws the picture again. Pi puts a dim
// line saying why under the title only where all of it fits, and its 31
// columns never fit a room under 30, so none is drawn here.

import type { Register } from 'claude-code'

import { RESULT_INDENT, asTitle, cardFrom, cardsIn, isChart } from './card'

/** The columns right of `indent` in a viewport `columns` wide, at least
 * 1; undefined where the surface has not measured. */
const room = (columns: number | undefined, indent: number) =>
  columns === undefined ? undefined : Math.max(1, columns - indent)

export const register: Register = on => {
  on('ui.render', { component: 'ToolResult', surface: 'terminal' }, async ($, e, next) => {
    if (!isChart(e.props.tool) || e.props.isErrored) {
      return next(e)
    }
    const card = cardFrom(e.props.output)
    if (card === null) {
      return next(e)
    }
    const { Box, Image, Text } = $.ui.resolve(e)
    if (asTitle(card, room(e.viewport?.columns, RESULT_INDENT))) {
      return <Text wrap="truncate-end">{card.alt}</Text>
    }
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
    const { Box, Image, Text } = $.ui.resolve(e)
    const columns = room(e.viewport?.columns, 0)
    return (
      <Box flexDirection="column">
        {line}
        {cards.map((card, i) => asTitle(card, columns) ? (
          <Text key={`${card.id}-${i}`} wrap="truncate-end">{card.alt}</Text>
        ) : (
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
