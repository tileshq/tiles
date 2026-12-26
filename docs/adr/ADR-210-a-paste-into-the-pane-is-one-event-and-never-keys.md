# ADR-210: A paste into the pane is one event and never keys

- Status: Accepted; amends [ADR-063](ADR-063-interactive-pane-in-the-skia-engine.md)'s input parser, where Control-C ended any sequence and the loop had no timer: Control-C does not end a paste, and the loop waits 50 ms after a lone ESC
- Date: 2026-12-26
- Decision: The pane turns on bracketed paste and reads a paste as one event that is never keys, Control-C inside it included; it reads typed text as UTF-8, Enter, Tab, Backspace, Left and Right, a lone ESC as Escape after 50 ms with nothing after it, and the button held on motion; none of the new events acts yet

## Context

The pane read every printable ASCII byte as a key. Text pasted into it was typed keys: a pasted `q` closed the pane, a pasted `r` cleared what was picked, and `s`, `d` and `u` sorted and drilled cards. A sentence pasted by mistake reset, sorted and drilled fourteen times and then closed the pane.

The pane is to let a person move and resize its cards and type a section's title. Its input could not carry that. A motion report did not say whether a button was held, so a drag read as a hover. Enter, Tab, Backspace, Escape, Left and Right were dropped, and so was every byte outside ASCII, so no title could be typed. This record is the input those steps read. It changes what the pane does in one way only: a paste does nothing.

## Decision

- **Bracketed paste.** The pane turns on mode 2004 as it takes the screen, before its start-up probe, and again when it runs after a stop. `LEAVE` turns it off, so every way out does. The terminal then sends pasted text between `CSI 200 ~` and `CSI 201 ~`.
- **One event, never keys.** The parser reads a paste as one `Event::Paste` holding its bytes. From the start marker to the whole end marker every byte is the paste's: a key the pane acts on, Control-C, Control-D, an escape sequence, a mouse report, a start marker. Nothing is read from it until the end marker comes. The parser keeps the first 64 KiB (`MAX_PASTE`), reads the rest to the end marker, drops it and says so (`cut`). The pane drops a paste whole and draws nothing for it.
- **Control-C inside a paste is pasted text.** Outside a paste Control-C still ends whatever the parser was reading. Inside one it cannot: text made to be pasted could otherwise hold a Control-C to end the paste early and have its rest read as keys.
- **A stop starts the parser anew.** When the pane stops itself it gives the screen back and throws away what the terminal still sends. The end of a paste or of a report can be among that, so the pane reads from the start once it runs again.
- **One parser from the probe on.** The start-up probe and the loop read with the same parser, so a paste or a report the probe's wait cut in two ends in the loop.
- **Typed text is UTF-8.** A character outside ASCII comes as the `Key::Char` its bytes spell. Bytes that spell none come as U+FFFD, one for each run a lossy decoder would replace: an overlong form, a surrogate, a character cut short, a stray byte. No byte outside ASCII is dropped without a trace. The C1 controls, which UTF-8 spells in two bytes, are no text and are dropped as the C0 ones are.
- **The keys that edit a line.** Enter as a carriage return or a line feed, Tab, Backspace as DEL or Control-H, and Left and Right in cursor and application mode. An arrow with a modifier is still dropped.
- **Escape.** A lone ESC is the Escape key only once nothing follows it, since an arrow, a mouse report and a character typed with Alt held begin with the same byte. Bytes alone cannot say, so the loop waits up to 50 ms after an ESC that began nothing and then tells the parser the terminal is quiet (`Parser::quiet`). Input that came within the wait, or that is there when the wait ends, is read first and goes on from the ESC. An ESC that waits and is then followed, before the quiet, by a report the terminal sends is Escape, read before the report: an SGR mouse report, a focus report or a reply to the probe (device attributes, the cell size, the pixel mouse mode). None of those ever carries Alt as an ESC before it, so Escape pressed while the pointer moves is not lost to the motion report after it. Before a key sequence the ESC is still Alt held and dropped: ESC ESC `[A` is Up alone. A well-formed SGR mouse report the pane does not keep, a sideways wheel step or an extra button, gives the Escape alone. A malformed mouse report, or a reply the pane has no use for, gives no Escape either. A character typed with Alt held, ESC and the character, is dropped whole in ASCII and outside it, so Alt-q is no `q`.
- **The button held.** A motion report names the button held as the pointer moved (`MouseKind::Move { held }`), or none for a hover. A release was read already and still is.
- **Nothing acts yet.** The pane treats motion with a button held as the hover it was, and ignores the new keys, text outside ASCII and releases. The steps that move a card and type a title act on them.

## Consequences

- Pasted text closes nothing, resets nothing and draws nothing. In a terminal without bracketed paste a paste is still typed keys.
- A paste the terminal never ends leaves the pane reading pasted text, keys and Control-C included, until an end marker comes. A signal, the end of input or closing the split still ends the pane.
- A key typed after Escape is itself. Before, the ESC swallowed the key after it.
- Escape pressed as the pointer moves is Escape and then the motion. Two Escape presses within 50 ms read as one, since the second ESC could begin a sequence; so does Escape pressed within 50 ms before an arrow, which reads as the arrow alone.
- The idle pane still wakes for nothing. The one timer runs only while an ESC waits, 50 ms at most.
- The trace gains two lines: `paste bytes=<b> cut=<yes|no>`, which never holds the text, and `escape waited_ms=<w>`.
- Tests: the parser's unit tests in `crates/tiles-term/src/input.rs`; the properties in `crates/tiles-term/tests/pane_input_properties.rs` (typed text comes back character for character, bytes outside ASCII read as a lossy decoder reads them, a paste is one event with every byte and never a key, a paste past the limit is cut and still no key, a lone ESC is Escape only after a silence, an ESC before a report is Escape and before a key is none, Escape and then a mouse report with no silence is Escape and then the report); the `pane_input` fuzz target, which reads its input a second time as pasted and a third as typed; and, through a pseudo-terminal in `crates/tiles-cli/tests/pane.rs`, `pasted_text_is_read_as_no_key`, `a_paste_cut_off_by_a_stop_leaves_the_keys_after_it_read` and `a_key_typed_after_escape_acts_and_alt_q_does_not_quit`.
- Not checked: no run in a real terminal. Which terminals take control characters out of pasted text was not measured; the parser does not rely on it.
