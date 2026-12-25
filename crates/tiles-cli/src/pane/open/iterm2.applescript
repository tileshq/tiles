-- Ported from zenbu-labs/terminal-browser (pixelgui), commit 690f59f,
-- pixel/packages/pixel/src/terminal/terminals/iterm2.ts, its listing and
-- splitting in one script.
--
-- Copyright 2026 Zenbu Labs, Inc.
--
-- Permission is hereby granted, free of charge, to any person obtaining a
-- copy of this software and associated documentation files (the "Software"),
-- to deal in the Software without restriction, including without limitation
-- the rights to use, copy, modify, merge, publish, distribute, sublicense,
-- and/or sell copies of the Software, and to permit persons to whom the
-- Software is furnished to do so, subject to the following conditions:
--
-- The above copyright notice and this permission notice shall be included in
-- all copies or substantial portions of the Software.
--
-- THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
-- IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
-- FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL
-- THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
-- LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
-- FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
-- DEALINGS IN THE SOFTWARE.

-- argv: the command line, then the ttys of this process and its ancestors,
-- nearest first.
on splitBeside(s, startCommand)
  tell application "iTerm"
    tell s
      split vertically with same profile command startCommand
    end tell
    try
      tell s to select
    end try
  end tell
end splitBeside

on run argv
  set startCommand to item 1 of argv
  set ttys to {}
  repeat with i from 2 to count of argv
    set end of ttys to item i of argv
  end repeat
  if application "iTerm" is running then
    tell application "iTerm"
      repeat with w in windows
        repeat with tb in tabs of w
          repeat with s in sessions of tb
            set sessionTty to ""
            try
              set sessionTty to tty of s
            end try
            if ttys contains sessionTty then
              my splitBeside(s, startCommand)
              return "ok"
            end if
          end repeat
        end repeat
      end repeat
    end tell
  end if
  return "gone"
end run
