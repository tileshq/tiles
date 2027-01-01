// Ported from zenbu-labs/terminal-browser (pixelgui), commit 690f59f,
// pixel/packages/pixel/src/terminal/terminals/ghostty-script.ts, cut to
// listing panes, splitting one, giving one the focus and closing one.
//
// Copyright 2026 Zenbu Labs, Inc.
//
// Permission is hereby granted, free of charge, to any person obtaining a
// copy of this software and associated documentation files (the "Software"),
// to deal in the Software without restriction, including without limitation
// the rights to use, copy, modify, merge, publish, distribute, sublicense,
// and/or sell copies of the Software, and to permit persons to whom the
// Software is furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL
// THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
// FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
// DEALINGS IN THE SOFTWARE.

ObjC.import("Foundation");

const Descriptor = $.NSAppleEventDescriptor;
const WAIT_FOR_REPLY = 3;
const NOT_FOUND = -1728;

function code(text) {
  return ((text.charCodeAt(0) << 24) | (text.charCodeAt(1) << 16) | (text.charCodeAt(2) << 8) | text.charCodeAt(3)) >>> 0;
}
const typeCode = (text) => Descriptor.descriptorWithTypeCode(code(text));
const enumCode = (text) => Descriptor.descriptorWithEnumCode(code(text));
const string = (text) => Descriptor.descriptorWithString(text);
const nothing = Descriptor.nullDescriptor;
// the "every element" ordinal is the four-char code 'all ' stored in native (little-endian) byte order
const everyOrdinal = Descriptor.descriptorWithDescriptorTypeData(
  code("abso"),
  $(" lla").dataUsingEncoding($.NSMacOSRomanStringEncoding),
);

function specifier(wanted, container, form, key) {
  const record = Descriptor.recordDescriptor;
  record.setDescriptorForKeyword(typeCode(wanted), code("want"));
  record.setDescriptorForKeyword(container, code("from"));
  record.setDescriptorForKeyword(enumCode(form), code("form"));
  record.setDescriptorForKeyword(key, code("seld"));
  return record.coerceToDescriptorType(code("obj "));
}
const every = (cls, container) => specifier(cls, container, "indx", everyOrdinal);
const property = (name, of) => specifier("prop", of, "prop", typeCode(name));
const terminal = (id) => specifier("Gtrm", nothing, "ID  ", string(id));

function unwrap(descriptor) {
  if (descriptor.isNil()) return null;
  const type = descriptor.descriptorType;
  if (type === code("list")) {
    const items = [];
    for (let i = 1; i <= descriptor.numberOfItems; i++) items.push(unwrap(descriptor.descriptorAtIndex(i)));
    return items;
  }
  const text = descriptor.stringValue;
  return text.isNil() ? null : ObjC.unwrap(text);
}

function send(pid, eventClass, eventId, params, seconds = 5) {
  const event = Descriptor.appleEventWithEventClassEventIDTargetDescriptorReturnIDTransactionID(
    code(eventClass),
    code(eventId),
    Descriptor.descriptorWithProcessIdentifier(pid),
    -1,
    0,
  );
  for (const keyword of Object.keys(params)) event.setParamDescriptorForKeyword(params[keyword], code(keyword));
  const failure = Ref();
  const reply = event.sendEventWithOptionsTimeoutError(WAIT_FOR_REPLY, seconds, failure);
  if (reply.isNil()) {
    throw new Error("Ghostty did not answer: " + ObjC.unwrap(failure[0].localizedDescription));
  }
  const number = reply.paramDescriptorForKeyword(code("errn"));
  if (!number.isNil()) {
    const message = reply.paramDescriptorForKeyword(code("errs"));
    const detail = message.isNil() ? "" : ": " + ObjC.unwrap(message.stringValue);
    const error = new Error("Ghostty refused the request (" + number.int32Value + ")" + detail);
    error.code = number.int32Value;
    throw error;
  }
  return reply.paramDescriptorForKeyword(code("----"));
}

const get = (pid, name, of) => unwrap(send(pid, "core", "getd", { "----": property(name, of) }));

// Whether Ghostty is the app in front; no answer counts as no.
function frontmost(pid) {
  try {
    const answer = send(pid, "core", "getd", { "----": property("pisf", nothing) }, 1);
    return !answer.isNil() && Boolean(answer.booleanValue);
  } catch (error) {
    return false;
  }
}

// One line per terminal: its id, a tab, and its tty, empty in a Ghostty that does not report ttys.
function list(pid) {
  const terminals = every("Gtrm", every("Gtab", every("Gwnd", nothing)));
  const ids = get(pid, "ID  ", terminals);
  let ttys = null;
  try {
    ttys = get(pid, "Gtty", terminals);
  } catch (error) {
    if (error.code !== NOT_FOUND) throw error;
  }
  let out = "";
  ids.forEach((tabs, w) => {
    tabs.forEach((panes, t) => {
      panes.forEach((id, i) => {
        out += id + "\t" + ((ttys ? ttys[w][t][i] : "") ?? "") + "\n";
      });
    });
  });
  return out;
}

function run(argv) {
  const [pid, command, ...rest] = argv;
  const target = Number(pid);
  if (command === "list") return list(target);
  if (command === "split") {
    const [id, directory, line, ...variables] = rest;
    const configuration = Descriptor.recordDescriptor;
    configuration.setDescriptorForKeyword(string(directory), code("GScD"));
    // The split's own command, so no shell starts and no line is typed.
    // Ghostty keeps such a split open after the command ends, whatever GScW
    // says, so the pane in it closes it (`close`, below).
    configuration.setDescriptorForKeyword(string(line), code("GScC"));
    const environment = Descriptor.listDescriptor;
    variables.forEach((variable, i) => environment.insertDescriptorAtIndex(string(variable), i + 1));
    configuration.setDescriptorForKeyword(environment, code("GScE"));
    // Asked before the split as well as after, since splitting may itself
    // bring Ghostty to the front.
    const inFront = frontmost(target);
    const made = send(target, "Ghst", "Splt", { "----": terminal(id), GSpd: enumCode("GSrt"), GSpS: configuration });
    // Fcus brings Ghostty to the front, so it is sent only to one that is.
    if (inFront && frontmost(target)) {
      try {
        send(target, "Ghst", "Fcus", { "----": terminal(id) });
      } catch (error) {
        // The split is open; only the focus stayed in it.
      }
    }
    // Which terminal the split is, asked of the one the event returned. A
    // Ghostty that does not say leaves the split open after its pane.
    let split = "";
    try {
      if (!made.isNil()) split = unwrap(send(target, "core", "getd", { "----": property("ID  ", made) }, 2)) ?? "";
    } catch (error) {
      // The split is open; only its id is not known.
    }
    return typeof split === "string" && split ? "ok\t" + split : "ok";
  }
  if (command === "close") {
    send(target, "Ghst", "Clos", { "----": terminal(rest[0]) }, 2);
    return "ok";
  }
  throw new Error("unknown command " + command);
}
