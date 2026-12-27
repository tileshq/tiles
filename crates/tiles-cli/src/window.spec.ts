// node --test crates/tiles-cli/src/window.spec.ts
//
// Runs window.js as osascript would for tiles open, over a stand-in for the
// AppKit and Foundation objects it uses, and checks the window's Copy and
// Download buttons and their keys (ADR-217): each runs the tiles program on
// the card, shows what it printed, and nothing opens a right-click menu.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import vm from "node:vm";

const SCRIPT = readFileSync(new URL("./window.js", import.meta.url), "utf8");
const TILES = "/opt/my tools/tiles";
const HOME = "/Users/me";

// An Objective-C object: what was set on it is kept, any other property is
// a stand-in that may be called, so a method the test does not care about
// does nothing. Every set is recorded in `sets`.
type Sets = { on: string; key: string; value: unknown }[];
function objc(name: string, sets: Sets, props: Record<string, unknown> = {}): any {
  const own: Record<string | symbol, unknown> = { ...props };
  const target = function () {};
  return new Proxy(target, {
    get(_, key) {
      if (key in own) return own[key];
      if (key === "isNil") return () => false;
      if (typeof key === "symbol") return undefined;
      const child = objc(`${name}.${String(key)}`, sets);
      own[key] = child;
      return child;
    },
    set(_, key, value) {
      own[key] = value;
      sets.push({ on: name, key: String(key), value });
      return true;
    },
    apply() {
      return objc(`${name}()`, sets);
    },
  });
}

const rect = (x: number, y: number, width: number, height: number) => ({
  origin: { x, y },
  size: { width, height },
});

type Ran = { path: string; args: string[] };
type Answer = { status: number; out?: string; err?: string };

// Opens card a1b2c3's window with tiles at TILES answering each run by
// `answer`, and returns what was made: the buttons, the menu items, every
// property set, the runs of tiles, the timers, and the registered actions.
function open(answer: (args: string[]) => Answer = () => ({ status: 0, out: "" })) {
  const sets: Sets = [];
  const buttons: any[] = [];
  const items: any[] = [];
  const runs: Ran[] = [];
  const timers: { seconds: number; repeats: boolean; block: () => void }[] = [];
  const views: any[] = [];
  let registered: any = null;
  const instance = objc("actions", sets);
  const bridge: any = Object.assign((list: unknown) => list, {
    NSMakeRect: rect,
    NSMakeSize: (width: number, height: number) => ({ width, height }),
    NSMakePoint: (x: number, y: number) => ({ x, y }),
    NSHomeDirectory: () => ({ js: HOME }),
    NSUTF8StringEncoding: 4,
    NSLineBreakByTruncatingMiddle: 5,
    NSApplication: { sharedApplication: objc("app", sets) },
    NSScreen: {
      mainScreen: {
        frame: rect(0, 0, 1512, 982),
        visibleFrame: rect(0, 0, 1512, 945),
        backingScaleFactor: 2,
      },
    },
    NSImage: {
      alloc: {
        initWithContentsOfFile: () => ({
          isNil: () => false,
          representations: { count: 1, objectAtIndex: () => ({ pixelsWide: 640, pixelsHigh: 400 }) },
        }),
      },
    },
    NSAppearance: { appearanceNamed: (name: unknown) => name },
    NSAppearanceNameAqua: "aqua",
    NSAppearanceNameDarkAqua: "dark",
    NSImageView: { alloc: { initWithFrame: (f: unknown) => objc("card", sets, { frame: f }) } },
    NSView: {
      alloc: {
        initWithFrame: (f: unknown) => {
          const subviews: any[] = [];
          const view = objc("content", sets, { frame: f, subviews, addSubview: (v: any) => subviews.push(v) });
          views.push(view);
          return view;
        },
      },
    },
    NSButton: {
      buttonWithTitleTargetAction: (title: string, target: unknown, action: string) => {
        const button = objc(`button ${title}`, sets, {
          title,
          target,
          action,
          frame: rect(0, 0, title.length * 10, 24),
          setFrameOrigin: (p: { x: number }) => {
            button.at = p.x;
          },
        });
        buttons.push(button);
        return button;
      },
    },
    NSTextField: { labelWithString: (text: string) => objc("line", sets, { stringValue: text }) },
    NSMenu: {
      get new() {
        const added: any[] = [];
        return objc("menu", sets, { added, addItem: (i: any) => added.push(i) });
      },
    },
    NSMenuItem: {
      get new() {
        return objc("menu item", sets);
      },
      get separatorItem() {
        return objc("separator", sets, { separator: true });
      },
      alloc: {
        initWithTitleActionKeyEquivalent: (title: string, action: string, key: string) => {
          const item = objc(`item ${title}`, sets, { title, action, key });
          items.push(item);
          return item;
        },
      },
    },
    NSWindow: {
      alloc: { initWithContentRectStyleMaskBackingDefer: (f: unknown) => objc("window", sets, { frame: f }) },
    },
    NSTimer: {
      scheduledTimerWithTimeIntervalRepeatsBlock: (seconds: number, repeats: boolean, block: () => void) => {
        timers.push({ seconds, repeats, block });
      },
    },
    NSURL: { fileURLWithPath: (path: string) => ({ path }) },
    NSPipe: {
      get pipe() {
        const pipe: any = { text: "" };
        pipe.fileHandleForReading = {
          get readDataToEndOfFile() {
            return pipe.text;
          },
        };
        return pipe;
      },
    },
    NSFileHandle: { fileHandleWithNullDevice: "null" },
    NSString: { alloc: { initWithDataEncoding: (data: string) => ({ js: data }) } },
    NSTask: {
      alloc: {
        get init() {
          const task: any = {
            launchAndReturnError() {
              const args = [...task.arguments];
              runs.push({ path: task.executableURL.path, args });
              const { status, out = "", err = "" } = answer(args);
              task.standardOutput.text = out;
              task.standardError.text = err;
              task.terminationStatus = status;
              return true;
            },
          };
          return task;
        },
      },
    },
  });
  const context: any = vm.createContext({
    ObjC: {
      import: () => {},
      registerSubclass: (spec: any) => {
        registered = spec;
        bridge[spec.name] = { alloc: { init: instance } };
      },
    },
    $: bridge,
  });
  vm.runInContext(SCRIPT, context);
  context.run(["/c/a1b2c3.png", "Signups dipped in W3", "dark", TILES, "a1b2c3"]);
  const press = (selector: string) => registered.methods[selector].implementation(instance);
  return {
    sets,
    buttons,
    items,
    runs,
    timers,
    views,
    registered,
    instance,
    press,
    // Every line shown beside the buttons so far, in order.
    get line() {
      return sets.filter((s) => s.on === "line" && s.key === "stringValue").map((s) => s.value);
    },
  };
}

test("the window shows two buttons, Copy then Download, sent to the card's actions", () => {
  const { buttons, instance, registered } = open();
  const shown = [...buttons].sort((a, b) => a.at - b.at);
  assert.deepEqual(
    shown.map((b) => [b.title, b.action]),
    [
      ["Copy", "copyCard:"],
      ["Download", "saveCard:"],
    ],
  );
  for (const b of shown) assert.equal(b.target, instance);
  assert.deepEqual(Object.keys(registered.methods).sort(), ["copyCard:", "saveCard:"]);
});

test("Cmd-C and Cmd-S run the same actions, and Cmd-W and Cmd-Q stay", () => {
  const { items, instance } = open();
  const keys = items.map((i) => [i.key, i.action]);
  assert.deepEqual(keys, [
    ["c", "copyCard:"],
    ["s", "saveCard:"],
    ["w", "performClose:"],
    ["q", "terminate:"],
  ]);
  for (const item of items.slice(0, 2)) assert.equal(item.target, instance);
});

test("each action runs the tiles program on the card and shows what it printed", () => {
  const answers: Record<string, Answer> = {
    copy: { status: 0, out: "Copied card a1b2c3's picture to the clipboard.\n" },
    save: { status: 0, out: `Saved card a1b2c3 to ${HOME}/Downloads/signups-dipped-in-w3-a1b2c3.png\n` },
  };
  const opened = open((args) => answers[args[0]]);
  opened.press("copyCard:");
  opened.press("saveCard:");
  assert.deepEqual(opened.runs, [
    { path: TILES, args: ["copy", "a1b2c3"] },
    { path: TILES, args: ["save", "a1b2c3"] },
  ]);
  assert.deepEqual(opened.line, [
    "Copied card a1b2c3's picture to the clipboard.",
    "Saved card a1b2c3 to ~/Downloads/signups-dipped-in-w3-a1b2c3.png",
  ]);
});

test("a refusal is shown in its own words, and what was said clears unless something newer was", () => {
  const opened = open(() => ({ status: 1, err: "tiles: no card a1b2c3 in the cache\n" }));
  opened.press("copyCard:");
  assert.deepEqual(opened.line, ["no card a1b2c3 in the cache"]);
  const clears = opened.timers.filter((t) => !t.repeats);
  assert.equal(clears.length, 1);
  assert.equal(clears[0].seconds, 4);
  opened.press("saveCard:");
  clears[0].block();
  assert.deepEqual(opened.line, ["no card a1b2c3 in the cache", "no card a1b2c3 in the cache"], "the newer stays");
  opened.timers.filter((t) => !t.repeats)[1].block();
  assert.equal(opened.line.at(-1), "");
});

test("no view has a right-click menu", () => {
  const { sets } = open();
  assert.deepEqual(
    sets.filter((s) => s.key === "menu"),
    [],
  );
  assert.ok(!/rightMouse|menuForEvent/.test(SCRIPT));
});

test("the card keeps its size above the bar, and the window holds both", () => {
  const { views, sets } = open();
  const content = views[0];
  const [card, ...rest] = content.subviews;
  assert.deepEqual(card.frame.size, { width: 320, height: 200 }, "640x400 pixels at 2x");
  assert.equal(rest.length, 3, "two buttons and the line");
  const window = sets.find((s) => s.on === "window" && s.key === "contentAspectRatio");
  assert.deepEqual(window?.value, { width: 320, height: 240 });
});
