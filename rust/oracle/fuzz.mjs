// Runs the original oracle and the Rust CLI on the same random fixtures and prints every
// difference. Finds what the recorded cases miss; a find worth keeping becomes a case in cases.mjs.
//   node rust/oracle/fuzz.mjs [rounds] [seed]
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const original = root + "oracle/bin/out/oracle.exe";
const port = root + "app/target/release/oracle.exe";
const rounds = Number(process.argv[2] ?? 10);
let seed = Number(process.argv[3] ?? Date.now() % 1e9);
console.log(`seed ${seed}, ${rounds} rounds`);

const random = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const int = n => Math.floor(random() * n);
const pick = list => list[int(list.length)];
const many = (max, make) => Array.from({ length: int(max + 1) }, make);
const maybe = make => (random() < 0.5 ? undefined : make());

const chars = ["a", "B", "z", "0", " ", ".", "\\", "/", "-", "ї", "Ж", "ß", "ς", "Σ", "İ", "ı", "ſ", "\u212a", "é", "\u00a0", "\u2028", "😀", "𐐨", "𐐀", "ǆ", "ǅ", "\"", "<", "+", "\t", "\n", "\u0001", "\u007f", "\ufeff", "\u180e"];
const word = () => many(6, () => pick(chars)).join("");
const name = () => pick(["api", "API", "web", "їжак", "ЇЖАК", "Claude", " ", "", word()]);
const states = ["idle", "thinking", "tool", "permission", "background", "done", "", "Thinking", "x"];
const number = () => pick([0, -0, 1, 59.9, 60, 3600, 1e9, 1.8e9, -5, random() * 100, random() * 1e-6, random() * 1e18, 1e16, 1e17, 2147483648, -2147483649, Math.round(random() * 1e5) / 100]);
const id = () => pick(["a", "b", "c", "d", "e", "f", "A"]);
const session = () => ({ state: pick(states), label: name(), project: name(), title: name(), sessionId: id(), ts: pick([1, 2, 3, number()]), startedAt: number(), detail: pick(["", "Bash", "to use Bash.", " USE x. ", " use use ...", word()]), lastTurnSeconds: pick([0, 19.99, 20, number()]) });

const numberText = () => pick(["0", "-0", "1.0", "1e0", "1E+5", "10", "99.95", "100.5", "-3", "1e400", "01", "1.", ".5", "+1", "1800000000", "1800000000.5", "1e16", "0.1e-5", String(random() * 100), String(random() * 1e20)]);
const stringText = () => pick(['""', '"x"', '"\\u0041"', '"\\ud83d"', '"\\ud83d\\ude00"', '"\\x"', '"\t"', '"Crab"', '"1"', '"2026-10-15T20:09:59.55Z"', JSON.stringify(word())]);
const jsonText = depth => {
  const kind = int(depth > 0 ? 7 : 5);
  const space = pick(["", "", "", " ", "\r\n"]);
  const comma = pick([",", ",", ",", ",", ",", ",,", ", "]);
  if (kind < 2) return numberText();
  if (kind === 2) return stringText();
  if (kind === 3) return pick(["true", "false", "null", "True", "nul"]);
  if (kind === 4) return pick(["{}", "[]", "{", "]", ""]);
  if (kind === 5) return `[${space}${many(3, () => jsonText(depth - 1)).join(comma)}]`;
  return `{${many(3, () => `${stringText()}${space}:${jsonText(depth - 1)}`).join(comma)}}`;
};
/** An object with these keys, mostly of the right type, sometimes repeated, broken or of another type. */
const objectText = fields => {
  const all = Object.entries(fields).filter(() => random() < 0.8);
  if (random() < 0.2 && all.length) all.push(pick(all));
  const text = `{${all.map(([key, value]) => `"${key}":${random() < 0.08 ? jsonText(2) : value()}`).join(",")}}`;
  return random() < 0.04 ? text.slice(0, int(text.length)) : text;
};
/** Without 1e400: the oracle can't print an infinite number. */
const finite = () => numberText().replace("1e400", "1e300");
const good = () => pick(["0", "10", "10.0", "33.35", "99.95", "100", "120", "-1", "1800000000", String(random() * 100), String(Math.round(random() * 1000) / 10)]);

const two = n => String(n).padStart(2, "0");
const date = () => `${pick([2026, 2024, 1970, 1969, 2100, 9999])}-${two(1 + int(13))}-${two(1 + int(31))}${pick(["T", "T", "T", " "])}${two(int(25))}:${two(int(61))}${pick(["", `:${two(int(60))}`, `:${two(int(60))}.${int(1e9)}`])}${pick(["", "Z", "+00:00", "+03:00", "-05:30", "+14:00"])}`;

const stateFile = () => objectText({ state: () => JSON.stringify(pick(states)), label: stringText, project: stringText, sessionId: stringText, startedAt: finite, ts: () => pick(["1799999990", "1799999000", finite()]), pid: () => pick(["0", "7", finite()]), detail: stringText, lastTurnSeconds: finite });
const usageWindow = () => objectText({ pct: good, resetsAt: good });
const usageJson = () => objectText({ fiveHour: usageWindow, sevenDay: usageWindow, source: stringText, ts: good });
const response = () => {
  const window = () => objectText({ utilization: good, resets_at: () => pick([good(), "null", JSON.stringify(date()), JSON.stringify(date())]) });
  return objectText({ five_hour: window, seven_day: window });
};
const settingsJson = () => objectText({
  ShowTimer: () => pick(["true", "false"]), showusagebars: () => pick(["true", "false"]), NotifyFinished: () => "false", Unknown: () => jsonText(2),
  Monitors: () => pick(["[]", "null", `[${stringText()}]`, '["\\\\\\\\.\\\\DISPLAY1",null]']),
  Style: () => pick(['"Crab"', '"crab, Code"', '" 2"', "1", "-7", stringText(), numberText()]),
});
const guid = () => {
  const text = "3f2b8c1e-7a4d-4e9b-9c6a-1d5e0f2a8b47".split("");
  for (let n = int(3); n > 0; n--) text[int(36)] = pick(["+", "0", "x", "X", "F", "-", " ", "g", "ї"]);
  return pick(["", " "]) + text.join("") + pick(["", "", "\n", "a"]);
};
const editor = () => pick(["C:\\E\\Code.exe", "c:\\e\\CODE.EXE", "C:\\E\\Їжак.exe", "C:\\E\\їЖАК.exe"]);
const bundled = () => ["C:", pick(["x", "a\nb", "ї"]), pick(["anthropic.claude-code-2.1", "Anthropic.Claude-Code-ї", "anthropic.claude-code-", "other"]), pick(["resources", "Resources", "x"]), "native-binary", pick(["claude.exe", "CLAUDE", "claude.exe\n", "claude.exe.exe"])].join(pick(["\\", "/"]));
const js = () => ["registerUriHandler ", pick(["case ", "case", "case\u00a0\n", "Case "]), pick(['"', "'", "`", ""]), "/open", pick(['"', "'", "`", "x"]), ' "claude-vscode.primaryEditor.open"'].filter(() => random() < 0.93).join("");

const T = 1800000000;
const steps = (n, make) => Array.from({ length: n }, make);
const data = ".claude/statusbar/";
const fixtures = {
  state: () => ({ steps: steps(40, () => ({ now: T, write: { [data + "state.json"]: stateFile() } })) }),
  store: () => ({
    steps: steps(25, (_, i) => ({
      now: T + i * pick([1, 100, 5000]),
      write: Object.fromEntries(many(3, () => random() < 0.8
        ? [`${data}sessions.d/${pick(["s1", "s2", "S3", "s4", "ї5", "x.tmp"])}`, stateFile()]
        : [`.claude/sessions/${pick([7, 8])}.json`, objectText({ sessionId: () => JSON.stringify(pick(["s1", "s2"])), name: stringText, nameSource: () => pick(['"derived"', '"user"']) })])),
      delete: i > 0 && random() < 0.3 ? [`${data}sessions.d/${pick(["s1", "s2", "S3", "ї5"])}`] : [],
      gone: random() < 0.1 ? [pick([7, 1, 10])] : [],
    })).map(step => (step.write = { [data + "sessions.d/keep"]: "{}", ...step.write }, step)),
  }),
  focus: () => ({ calls: steps(40, () => ({ sessions: many(6, session), current: pick([null, id()]) })) }),
  text: () => ({ groups: steps(20, () => many(7, session)), now: number(), sessions: steps(40, session), durations: steps(30, number), subjects: steps(30, () => word() + pick([" use ", " USE ", "use", ""]) + word() + pick(["", ".", ". ", "..."])) }),
  transitions: () => ({ updates: steps(40, () => many(6, session)) }),
  policy: () => ({ calls: steps(30, () => ({ kind: pick(["PermissionRequested", "PermissionResolved", "Finished", "Ended"]), settings: { ShowNotifications: random() < 0.8, NotifyPermission: random() < 0.5, NotifyFinished: random() < 0.5 }, lastTurnSeconds: pick([19.999, 20, number()]), busy: random() < 0.2, looking: random() < 0.2 })) }),
  layout: () => ({ place: steps(20, () => ({ left: random() * 4000 - 2000, width: random() * 500, top: random() * 2000 - 500, count: int(4), height: random() * 90 })), tops: steps(20, () => ({ anchor: random() * 2000, heights: many(4, () => random() * 90) })) }),
  settings: () => ({ parse: steps(80, () => (random() < 0.1 ? jsonText(3) : settingsJson())) }),
  usage: () => ({ steps: steps(40, () => ({ now: pick([0, 50, T, T + 1]), write: { [data + "usage.json"]: usageJson() } })) }),
  usagefile: () => ({ culture: pick(["", "uk-UA", "en-US"]), calls: steps(50, () => ({ existing: maybe(usageJson), status: maybe(() => pick(["a", "b"])), source: pick(["api", "cache", "a long source"]), response: response(), ts: int(1e9) })) }),
  updater: () => ({ culture: "uk-UA", steps: steps(25, () => ({ write: { ".claude.json": objectText({ cachedUsageUtilization: () => objectText({ fetchedAtMs: () => pick([good(), String(T * 1000 + int(1e6))]), utilization: response }), x: () => jsonText(3) }) } })) }),
  window: () => ({
    calls: steps(40, () => {
      const exes = ["claude.exe", "node.exe", "Code.exe", "explorer.exe", "SYSTEM", "cmd.exe"];
      const pids = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
      return { pid: pick([1, 1, 1, 0, 2]), project: name(), processes: pids.map(p => [p, pick([p + 1, p + 1, p + 1, 0, int(11)]), p === 1 ? pick(exes.slice(0, 2)) : pick(exes)]), windows: many(5, (_, i) => [100 + i, 1 + int(10), name() + word(), int(9)]) };
    }),
    exes: steps(30, () => pick(["", "C:\\x\\", "c:/", "x:", "\\"]) + pick(["claude", "Claude", "node", "NODE", "nodejs", word()]) + pick(["", ".exe", ".", ".a.b"])),
  }),
  chattab: () => ({ plans: steps(50, () => { const e = editor(); return { id: guid(), session: random() < 0.9 ? bundled() : null, parent: random() < 0.6 ? e : editor(), owner: e, product: pick(['{"urlProtocol":"vscode"}', jsonText(1)]), noRoute: random() < 0.2 }; }), products: steps(30, () => `{"urlProtocol":${JSON.stringify(pick(["vscode", "a+b.c-1", "A", "1a", "a\n", "a\n\n", "a".repeat(32), "a".repeat(33), "", "ї", "a b"]))}}`), extensions: steps(40, js) }),
  ui: () => ({ culture: pick(["uk-UA", "en-US", "de-DE", "fr-FR", "pl-PL", "es-ES", "ja-JP"]), describe: steps(40, () => [[random() * 100, int(4e9)], random() < 0.5]), bars: steps(30, () => [random() * 100, 0]), dots: steps(20, () => { const all = steps(1 + int(9), (_, i) => ({ ...session(), sessionId: `s${i}` })); return { focus: `s${int(all.length)}`, sessions: all, hover: pick([null, `s${int(9)}`]) }; }), toasts: steps(15, () => ({ kind: pick(["PermissionRequested", "Finished"]), name: "N", session: session() })) }),
};

let compared = 0, differences = 0, refused = 0;
for (let round = 0; round < rounds; round++)
  for (const [command, make] of Object.entries(fixtures)) {
    const input = JSON.stringify(make(), (_, v) => (Object.is(v, -0) ? 0 : v));
    const run = exe => spawnSync(exe, [command], { input, encoding: "utf8" });
    const [a, b] = [run(original), run(port)];
    const [x, y] = [a.stdout.split("\r\n"), b.stdout.split("\r\n")];
    if (a.status !== 0) {
      // The fixture itself made the original throw where the widget would; nothing to compare.
      refused++;
      console.log(`original refused ${command}: ${a.stderr.split("\n")[0].slice(0, 300)}`);
      continue;
    }
    if (b.status !== 0) console.log(`port failed on ${command}: ${b.stderr.slice(0, 500)}`);
    compared += x.length - 1;
    for (let i = 0; i < Math.max(x.length, y.length); i++)
      if (x[i] !== y[i]) {
        if (++differences <= 15) console.log(`\n${command} round ${round} line ${i}\n  original ${x[i]}\n  port     ${y[i]}`);
        if (process.env.SHOW_INPUT) console.log("  input    " + input.slice(0, 4000));
        break;
      }
  }
console.log(`\n${compared} results compared, ${differences} fixtures differ, ${refused} refused by the original`);
process.exitCode = differences ? 1 : 0;
