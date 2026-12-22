// node --test crates/tiles-cli/src/pane/open/ghostty.spec.ts
//
// Runs ghostty.js as osascript would, over a stand-in for Foundation's Apple
// event descriptors and a Ghostty that records each event it is sent.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import vm from "node:vm";

const SCRIPT = readFileSync(new URL("./ghostty.js", import.meta.url), "utf8");
const LINE = " exec /opt/tiles pane a1b2c3 --linked";
const VARIABLES = ["TILES_PANE_LINE=/dev/ttys009:00000000000000ff", "TILES_CACHE_DIR=/My \"Cards\"/é=x's"];

const spell = (n: number) => String.fromCharCode(n >>> 24, (n >>> 16) & 255, (n >>> 8) & 255, n & 255);
const NIL = { isNil: () => true };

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
    return this.value;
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

// Opens a split in a Ghostty that answers each event by `answer`, and returns
// what the script said and the events: each one's name, its fields, and how
// long it was given.
function split(answer: (name: string, nth: number) => Answer) {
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
        if (result !== undefined) reply.fields["----"] = new Descriptor(result);
        return reply;
      };
      return event;
    },
  };
  const bridge = Object.assign(() => ({ dataUsingEncoding: () => null }), { NSAppleEventDescriptor: api });
  const context: any = vm.createContext({
    ObjC: { import: () => {}, unwrap: (value: unknown) => value },
    $: bridge,
    Ref: () => [],
  });
  vm.runInContext(SCRIPT, context);
  const said = context.run(["9", "split", "B", "/My Work", LINE, ...VARIABLES]);
  return { said, events, names: events.map((e) => e.name) };
}

const front = (...states: Answer[]) => (name: string, nth: number): Answer =>
  name === "get pisf" ? (states[nth] ?? states.at(-1)!) : {};
const YES = { result: true };
const NO = { result: false };

test("the split gets the command typed into its own shell, and is given none to keep it open", () => {
  const { said, events } = split(front(YES));
  assert.equal(said, "ok");
  const opened = events.find((e) => e.name === "Splt")!;
  assert.equal(opened.fields["----"].fields.seld.value, "B");
  assert.equal(opened.fields.GSpd.value, "GSrt");
  const { GScE: environment, ...configuration } = opened.fields.GSpS.fields;
  const given = Object.entries(configuration).map(([key, d]: [string, any]) => [key, d.value]);
  assert.deepEqual(given, [["GScD", "/My Work"], ["GScI", LINE + "\n"]]);
  assert.deepEqual(environment.items.map((d: Descriptor) => d.value), VARIABLES);
});

test("a Ghostty in front gives the focus back to the agent's pane", () => {
  const { names, events } = split(front(YES));
  assert.deepEqual(names, ["get pisf", "Splt", "get pisf", "Fcus"]);
  assert.equal(events[3].fields["----"].fields.seld.value, "B");
});

test("a Ghostty behind another app is sent nothing that raises it, even where the split did", () => {
  assert.deepEqual(split(front(NO)).names, ["get pisf", "Splt"]);
  assert.ok(!split(front(NO, YES)).names.includes("Fcus"), "the split raised it");
  assert.ok(!split(front(YES, NO)).names.includes("Fcus"), "the user left it meanwhile");
});

test("a check that fails counts as not in front, and the split still opens", () => {
  for (const failed of [{ refuse: -1728 }, { silent: true } as const, {}]) {
    const before = split(front(failed, YES));
    assert.equal(before.said, "ok");
    assert.ok(before.names.includes("Splt") && !before.names.includes("Fcus"));
    const after = split(front(YES, failed));
    assert.equal(after.said, "ok");
    assert.ok(!after.names.includes("Fcus"));
  }
});

test("a focus that is refused leaves the split open, and a refused split is said", () => {
  const refuse = (which: string) => (name: string): Answer => (name === which ? { refuse: -10000 } : YES);
  assert.equal(split(refuse("Fcus")).said, "ok");
  assert.throws(() => split(refuse("Splt")), /Ghostty refused the request/);
});

test("the checks take little of the time the whole script is given", () => {
  const { events } = split(front(YES));
  assert.deepEqual(events.filter((e) => e.name === "get pisf").map((e) => e.seconds), [1, 1]);
});
