// node --test crates/tiles-cli/src/pane/open/ghostty.spec.ts
//
// Runs ghostty.js as osascript would, over a stand-in for Foundation's Apple
// event descriptors and a Ghostty that records each event it is sent.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import vm from "node:vm";

const SCRIPT = readFileSync(new URL("./ghostty.js", import.meta.url), "utf8");
const LINE = "/opt/tiles pane a1b2c3 --linked";
const VARIABLES = ["TILES_PANE_LINE=/dev/ttys009:00000000000000ff", "TILES_CACHE_DIR=/My \"Cards\"/é=x's"];

const spell = (n: number) => String.fromCharCode(n >>> 24, (n >>> 16) & 255, (n >>> 8) & 255, n & 255);
const NIL = { isNil: () => true };

// A text as Foundation hands one over: an object, which says it is not nil.
class Text extends String {
  isNil() {
    return false;
  }
}

class Descriptor {
  fields: Record<string, any> = {};
  value: unknown;
  items: Descriptor[] = [];
  constructor(value?: unknown) {
    this.value = value;
  }
  isNil() {
    return false;
  }
  get booleanValue() {
    return this.value === true;
  }
  get int32Value() {
    return this.value;
  }
  get stringValue() {
    return typeof this.value === "string" ? new Text(this.value) : NIL;
  }
  setDescriptorForKeyword(value: Descriptor, key: number) {
    this.fields[spell(key)] = value;
  }
  setParamDescriptorForKeyword(value: Descriptor, key: number) {
    this.fields[spell(key)] = value;
  }
  paramDescriptorForKeyword(key: number) {
    return this.fields[spell(key)] ?? NIL;
  }
  insertDescriptorAtIndex(value: Descriptor, index: number) {
    assert.equal(index, this.items.length + 1, "Apple's lists count from 1");
    this.items.push(value);
  }
  coerceToDescriptorType() {
    return this;
  }
}

type Answer = { result?: unknown; refuse?: number; silent?: true };
type Ghostty = (name: string, nth: number) => Answer;

// Runs the script's `words` against a Ghostty that answers each event by
// `answer`, and returns what the script said and the events: each one's name,
// its fields, and how long it was given.
function drive(words: string[], answer: Ghostty) {
  const events: { name: string; fields: Record<string, any>; seconds: number }[] = [];
  const api = {
    descriptorWithTypeCode: (n: number) => new Descriptor(spell(n)),
    descriptorWithEnumCode: (n: number) => new Descriptor(spell(n)),
    descriptorWithString: (text: string) => new Descriptor(text),
    descriptorWithBoolean: (value: boolean) => new Descriptor(value),
    descriptorWithDescriptorTypeData: () => new Descriptor(),
    descriptorWithProcessIdentifier: (pid: number) => new Descriptor(pid),
    get nullDescriptor() {
      return new Descriptor(null);
    },
    get listDescriptor() {
      return new Descriptor();
    },
    get recordDescriptor() {
      return new Descriptor();
    },
    appleEventWithEventClassEventIDTargetDescriptorReturnIDTransactionID(cls: number, id: number, target: Descriptor) {
      assert.equal(target.value, 9, "every event goes to this session's Ghostty");
      const event: any = new Descriptor();
      event.sendEventWithOptionsTimeoutError = (_: number, seconds: number, failure: any[]) => {
        const asked = event.fields["----"].fields.seld?.value;
        const name = spell(id) === "getd" ? `get ${asked}` : spell(id);
        const nth = events.filter((e) => e.name === name).length;
        events.push({ name, fields: event.fields, seconds });
        const { result, refuse, silent } = answer(name, nth);
        if (silent) {
          failure[0] = { localizedDescription: "timed out" };
          return NIL;
        }
        const reply = new Descriptor();
        if (refuse !== undefined) reply.fields.errn = new Descriptor(refuse);
        if (result !== undefined) reply.fields["----"] = result instanceof Descriptor ? result : new Descriptor(result);
        return reply;
      };
      return event;
    },
  };
  const bridge = Object.assign(() => ({ dataUsingEncoding: () => null }), { NSAppleEventDescriptor: api });
  const context: any = vm.createContext({
    ObjC: { import: () => {}, unwrap: (value: unknown) => (value instanceof String ? value.valueOf() : value) },
    $: bridge,
    Ref: () => [],
  });
  vm.runInContext(SCRIPT, context);
  const said = context.run(["9", ...words]);
  return { said, events, names: events.map((e) => e.name) };
}

// Opens a split beside terminal B.
const split = (answer: Ghostty) => drive(["split", "B", "/My Work", LINE, ...VARIABLES], answer);

// What Ghostty answers a split with: the terminal it made, which only Ghostty
// can read, and whose id it gives when asked.
const MADE = new Descriptor("the terminal the split made");
const NEW = "5F1C0E0A-7B1D-4E55-9C3A-0D2B6A1F9E77";
const ASKS_ID = "get ID  ";

const front = (...states: Answer[]) => (name: string, nth: number): Answer => {
  if (name === "get pisf") return states[nth] ?? states.at(-1)!;
  if (name === "Splt") return { result: MADE };
  return name === ASKS_ID ? { result: NEW } : {};
};
const YES = { result: true };
const NO = { result: false };

test("the split is given the pane's command, and nothing is typed into a shell", () => {
  const { events } = split(front(YES));
  const opened = events.find((e) => e.name === "Splt")!;
  assert.equal(opened.fields["----"].fields.seld.value, "B");
  assert.equal(opened.fields.GSpd.value, "GSrt");
  const { GScE: environment, ...configuration } = opened.fields.GSpS.fields;
  const given = Object.entries(configuration).map(([key, d]: [string, any]) => [key, d.value]);
  assert.deepEqual(given, [["GScD", "/My Work"], ["GScC", LINE]]);
  assert.ok(!("GScI" in configuration), "no line for a shell to read, echo or keep");
  assert.deepEqual(environment.items.map((d: Descriptor) => d.value), VARIABLES);
});

test("the script says which terminal the split is, so the pane in it can close it", () => {
  const { said, events } = split(front(YES));
  assert.equal(said, "ok\t" + NEW);
  const asked = events.find((e) => e.name === ASKS_ID)!;
  assert.equal(asked.fields["----"].fields.from, MADE, "asked of the terminal the split event returned");
});

test("a Ghostty that does not say which terminal it made still has its split", () => {
  const unsaid: Answer[] = [{ refuse: -1728 }, { silent: true }, {}, { result: "" }];
  for (const answer of unsaid) {
    const { said, names } = split((name, nth) => (name === ASKS_ID ? answer : front(YES)(name, nth)));
    assert.equal(said, "ok");
    assert.ok(names.includes("Splt") && names.includes("Fcus"));
  }
  // No terminal came back with the split: there is nothing to ask the id of.
  const none = split((name, nth) => (name === "Splt" ? {} : front(YES)(name, nth)));
  assert.equal(none.said, "ok");
  assert.ok(!none.names.includes(ASKS_ID));
});

test("close shuts the one terminal that is named, and a refusal is said", () => {
  const { said, events } = drive(["close", NEW], () => ({}));
  assert.equal(said, "ok");
  assert.equal(events.length, 1, "nothing is listed, split or given the focus");
  assert.equal(events[0].name, "Clos");
  const which = events[0].fields["----"].fields;
  assert.deepEqual([which.want.value, which.form.value, which.seld.value], ["Gtrm", "ID  ", NEW]);
  assert.throws(() => drive(["close", NEW], () => ({ refuse: -1728 })), /Ghostty refused the request/);
  assert.throws(() => drive(["close", NEW], () => ({ silent: true })), /Ghostty did not answer/);
});

test("a Ghostty in front gives the focus back to the agent's pane, before the split's id is asked", () => {
  const { names, events } = split(front(YES));
  assert.deepEqual(names, ["get pisf", "Splt", "get pisf", "Fcus", ASKS_ID]);
  assert.equal(events[3].fields["----"].fields.seld.value, "B");
});

test("a Ghostty behind another app is sent nothing that raises it, even where the split did", () => {
  assert.deepEqual(split(front(NO)).names, ["get pisf", "Splt", ASKS_ID]);
  assert.ok(!split(front(NO, YES)).names.includes("Fcus"), "the split raised it");
  assert.ok(!split(front(YES, NO)).names.includes("Fcus"), "the user left it meanwhile");
});

test("a check that fails counts as not in front, and the split still opens", () => {
  for (const failed of [{ refuse: -1728 }, { silent: true } as const, {}]) {
    const before = split(front(failed, YES));
    assert.equal(before.said, "ok\t" + NEW);
    assert.ok(before.names.includes("Splt") && !before.names.includes("Fcus"));
    const after = split(front(YES, failed));
    assert.equal(after.said, "ok\t" + NEW);
    assert.ok(!after.names.includes("Fcus"));
  }
});

test("a focus that is refused leaves the split open, and a refused split is said", () => {
  const refuse = (which: string): Ghostty => (name, nth) => (name === which ? { refuse: -10000 } : front(YES)(name, nth));
  assert.equal(split(refuse("Fcus")).said, "ok\t" + NEW);
  assert.throws(() => split(refuse("Splt")), /Ghostty refused the request/);
});

test("the checks take little of the time the whole script is given", () => {
  const { events } = split(front(YES));
  assert.deepEqual(events.filter((e) => e.name === "get pisf").map((e) => e.seconds), [1, 1]);
  assert.deepEqual(events.filter((e) => e.name === ASKS_ID).map((e) => e.seconds), [2]);
  assert.deepEqual(drive(["close", NEW], () => ({})).events.map((e) => e.seconds), [2]);
});
