// node --test crates/tiles-cli/src/window.spec.ts
//
// Runs window.js as osascript would for tiles open, over a stand-in for the
// AppKit and Foundation objects it uses, and checks the window's Copy and
// Download buttons and their keys (ADR-217): each runs the tiles program on
// the card, shows what it printed, and nothing opens a right-click menu. The
// script registers no Objective-C class, which hangs on some Macs, and says
// it is up only after the window is. As in JavaScript for Automation, an
// array's count and a task's exit status read as strings.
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
// property set, the runs of tiles, the timers, and what happened in order.
function open(
  answer: (args: string[]) => Answer = () => ({ status: 0, out: "" }),
  env: Record<string, string> = {},
) {
  const sets: Sets = [];
  const buttons: any[] = [];
  const items: any[] = [];
  const runs: Ran[] = [];
  const timers: { seconds: number; repeats: boolean; block: () => void }[] = [];
  const views: any[] = [];
  const arrays: any[] = [];
  const events: string[] = [];
  // $(text) is an NSString; $(list) an NSArray.
  const bridge: any = Object.assign(
    (value: unknown) =>
      typeof value === "string" ? { dataUsingEncoding: () => value } : value,
    {
    NSMakeRect: rect,
    NSMakeSize: (width: number, height: number) => ({ width, height }),
    NSMakePoint: (x: number, y: number) => ({ x, y }),
    NSHomeDirectory: () => ({ js: HOME }),
    NSUTF8StringEncoding: 4,
    NSLineBreakByTruncatingMiddle: 5,
    NSApplication: {
      sharedApplication: objc("app", sets, { terminate: () => events.push("terminate") }),
    },
    NSProcessInfo: {
      processInfo: {
        environment: {
          objectForKey: (key: string) =>
            key in env ? { isNil: () => false, js: env[key] } : { isNil: () => true },
        },
      },
    },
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
    // An NSMutableArray whose count reads as a string.
    NSMutableArray: {
      get array() {
        const held: unknown[] = [];
        const array = {
          held,
          get count() {
            return String(held.length);
          },
          addObject: (o: unknown) => held.push(o),
          get removeAllObjects() {
            held.length = 0;
            return undefined;
          },
        };
        arrays.push(array);
        return array;
      },
    },
    NSButton: {
      buttonWithTitleTargetAction: (title: string, target: any, action: unknown) => {
        const button = objc(`button ${title}`, sets, {
          title,
          target,
          action,
          frame: rect(0, 0, title.length * 10, 24),
          setFrameOrigin: (p: { x: number }) => {
            button.at = p.x;
          },
          // A click, or the button's key, sends its action to its target.
          performClick: () => {
            events.push(`click ${title}`);
            if (action === "addObject:") target.addObject(button);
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
      alloc: {
        initWithContentRectStyleMaskBackingDefer: (f: unknown) =>
          objc("window", sets, { frame: f, makeKeyAndOrderFront: () => events.push("window front") }),
      },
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
    NSFileHandle: {
      fileHandleWithNullDevice: "null",
      fileHandleWithStandardOutput: { writeData: (data: string) => events.push(`printed ${JSON.stringify(data)}`) },
    },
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
              task.terminationStatus = String(status);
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
      registerSubclass: () => {
        throw new Error("registerSubclass hangs on macOS 13 on Intel");
      },
    },
    $: bridge,
  });
  vm.runInContext(SCRIPT, context);
  context.run(["/c/a1b2c3.png", "Signups dipped in W3", "dark", TILES, "a1b2c3"]);
  // A click or its key sends the button's action; the window's timer then
  // looks.
  const look = timers.find((t) => t.repeats && t.seconds === 0.25);
  const click = (title: string) => buttons.find((b) => b.title === title).performClick(null);
  const press = (title: string) => {
    click(title);
    look?.block();
  };
  return {
    sets,
    buttons,
    items,
    runs,
    timers,
    views,
    arrays,
    events,
    click,
    look: look!,
    press,
    // Every line shown beside the buttons so far, in order.
    get line() {
      return sets.filter((s) => s.on === "line" && s.key === "stringValue").map((s) => s.value);
    },
  };
}

test("the window shows two buttons, Copy then Download, each sending addObject: to its own array", () => {
  const { buttons, arrays } = open();
  const shown = [...buttons].sort((a, b) => a.at - b.at);
  assert.deepEqual(
    shown.map((b) => b.title),
    ["Copy", "Download"],
  );
  for (const b of shown) {
    assert.ok(arrays.includes(b.target), `${b.title} sends to an NSMutableArray`);
    assert.equal(b.action, "addObject:");
  }
  assert.notEqual(shown[0].target, shown[1].target, "each its own");
});

test("Cmd-C and Cmd-S are the buttons' keys, and Cmd-W and Cmd-Q stay in the menu", () => {
  const { buttons, items } = open();
  const keys = buttons.map((b) => [b.title, b.keyEquivalent, b.keyEquivalentModifierMask]);
  assert.deepEqual(
    keys.sort(),
    [
      ["Copy", "c", 1 << 20],
      ["Download", "s", 1 << 20],
    ],
  );
  assert.deepEqual(
    items.map((i) => [i.key, i.action]),
    [
      ["w", "performClose:"],
      ["q", "terminate:"],
    ],
  );
});

test("the script says it is up after the window is put in front", () => {
  const { events } = open();
  assert.deepEqual(events, ["window front", 'printed "tiles window ready\\n"']);
});

test("each action runs the tiles program on the card and shows what it printed", () => {
  const answers: Record<string, Answer> = {
    copy: { status: 0, out: "Copied card a1b2c3's picture to the clipboard.\n" },
    save: { status: 0, out: `Saved card a1b2c3 to ${HOME}/Downloads/signups-dipped-in-w3-a1b2c3.png\n` },
  };
  const opened = open((args) => answers[args[0]]);
  opened.press("Copy");
  opened.press("Download");
  assert.deepEqual(opened.runs, [
    { path: TILES, args: ["copy", "a1b2c3"] },
    { path: TILES, args: ["save", "a1b2c3"] },
  ]);
  assert.deepEqual(opened.line, [
    "Copied card a1b2c3's picture to the clipboard.",
    "Saved card a1b2c3 to ~/Downloads/signups-dipped-in-w3-a1b2c3.png",
  ]);
  for (const a of opened.arrays) assert.equal(a.held.length, 0, "every press was taken");
  opened.look.block();
  assert.equal(opened.runs.length, 2, "a button runs once a press");
});

test("a refusal is shown in its own words, and what was said clears unless something newer was", () => {
  const opened = open(() => ({ status: 1, err: "tiles: no card a1b2c3 in the cache\n" }));
  opened.press("Copy");
  assert.deepEqual(opened.line, ["no card a1b2c3 in the cache"]);
  const clears = opened.timers.filter((t) => !t.repeats);
  assert.equal(clears.length, 1);
  assert.equal(clears[0].seconds, 4);
  opened.press("Download");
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

test("a press whose count reads as the string \"1\" runs its action once, and \"0\" runs nothing", () => {
  const opened = open(() => ({ status: 0, out: "Copied card a1b2c3's picture to the clipboard.\n" }));
  opened.look.block();
  assert.deepEqual(opened.runs, [], "both read \"0\"");
  opened.click("Copy");
  assert.equal(opened.buttons.find((b) => b.title === "Copy").target.count, "1");
  opened.look.block();
  opened.look.block();
  assert.deepEqual(opened.runs, [{ path: TILES, args: ["copy", "a1b2c3"] }]);
  assert.deepEqual(opened.line, ["Copied card a1b2c3's picture to the clipboard."]);
});

test("two presses before one look run the action once, and a press after it runs it again", () => {
  const opened = open(() => ({ status: 0, out: "Saved card a1b2c3 to /tmp/x.png\n" }));
  opened.click("Download");
  opened.click("Download");
  opened.look.block();
  assert.deepEqual(opened.runs, [{ path: TILES, args: ["save", "a1b2c3"] }]);
  opened.look.block();
  assert.equal(opened.runs.length, 1, "nothing left over for the next look");
  opened.click("Download");
  opened.look.block();
  assert.deepEqual(opened.runs, [
    { path: TILES, args: ["save", "a1b2c3"] },
    { path: TILES, args: ["save", "a1b2c3"] },
  ]);
});

test("CI's check presses the button it names after the window is up, and the window closes once it ran", () => {
  const opened = open(() => ({ status: 0, out: "Saved card a1b2c3 to /tmp/x.png\n" }), { TILES_WINDOW_PRESS: "save" });
  const once = opened.timers.filter((t) => !t.repeats && t.seconds === 0.5);
  assert.equal(once.length, 1);
  once[0].block();
  opened.timers.find((t) => t.repeats && t.seconds === 0.25)!.block();
  assert.deepEqual(opened.runs, [{ path: TILES, args: ["save", "a1b2c3"] }]);
  assert.deepEqual(opened.events, ["window front", 'printed "tiles window ready\\n"', "click Download", "terminate"]);
});

test("without the check, nothing is pressed and nothing closes the window", () => {
  const opened = open(() => ({ status: 0, out: "" }), { TILES_WINDOW_PRESS: "rm" });
  assert.equal(opened.timers.filter((t) => !t.repeats && t.seconds === 0.5).length, 0);
  opened.timers.find((t) => t.repeats && t.seconds === 0.25)!.block();
  assert.deepEqual(opened.runs, []);
  assert.ok(!opened.events.includes("terminate"));
});
