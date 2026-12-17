// Writes the oracle's input cases as JSONL for `rust-anything app record --inputs`.
// Usage: node rust/oracle/cases.mjs > inputs.jsonl
// The cases of tests/ are carried over; names with "edge" are new. File contents are always
// strings (or base64 bytes), so both programs read the same bytes.

const NOW = 1_800_000_000;
const cases = [];
const add = (command, name, fixture) =>
  cases.push({ name: `${command}-${name}`, args: [command], stdin: JSON.stringify(fixture) });
const j = JSON.stringify;
const SB = ".claude/statusbar/";
const S = SB + "sessions.d/";
const status = (state, o = {}) => j({ state, label: "", project: "proj", sessionId: "raw-id", transcript: "", startedAt: 0, ts: NOW, ...o });
const store = (name, ...steps) => add("store", name, { steps: steps.map((s) => ({ now: NOW, ...s })) });
const file = (id, content) => ({ [S + id]: content });
const files = (...pairs) => Object.assign({}, ...pairs);

// ----- SessionStore -----
store("parses", { write: file("abc", status("thinking", { startedAt: NOW - 5 })) });
{
  const rec = ".claude/sessions/42.json";
  const title = (c) => ({ write: { [rec]: typeof c === "string" ? c : j(c) } });
  store("title", { write: file("abc", status("tool", { pid: 42 })) },
    title({ sessionId: "abc", name: "proj-ee", nameSource: "derived" }),
    title({ sessionId: "abc", name: "Fix login", nameSource: "auto" }),
    title('{"sessionId":'),
    title({ sessionId: "other", name: "Not this one", nameSource: "auto" }),
    title({ sessionId: "abc", name: "  Пробіли й 😀  ", nameSource: 5 }),
    title({ sessionId: "abc", name: 7 }), title("[]"),
    title({ sessionId: "abc", name: "\u00a0\u2003x\ufeff " }),
    { delete: [rec] }, { write: file("abc", status("tool", { pid: 0 })) });
}
store("missing-directory", {}, { write: file("a", status("tool")) }, { rmdir: [SB + "sessions.d"] });
store("skips-garbage", { write: files(file("legacy", ""), file("garbage", "{not json"), file("partial", '{"state":"thin'),
  file("x.123.tmp", status("tool")), file("y.TMP", status("tool")), file("good", status("tool"))) });
store("valid-later", { write: file("a", '{"state":') }, { write: file("a", status("tool")) });
store("cached-by-time", { write: file("a", status("thinking")) },
  { write: file("a", status("permission")), mtime: { [S + "a"]: 1_700_000_000 } }, { mtime: { [S + "a"]: 1_700_000_001 } });
store("deleted-file", { write: files(file("a", status("idle")), file("b", status("idle"))) }, { delete: [S + "a"] });
store("first-seen-order", { write: file("zzz", status("idle")) }, { write: file("aaa", status("idle")) },
  { write: file("zzz", status("tool")) }, { delete: [S + "zzz"] }, { write: file("zzz", status("idle")) });
store("stale", ...[900, 901].map((age) => ({ write: file("a", status("tool", { ts: NOW - age, label: "x", pid: 7, startedAt: 5, detail: "d" })) })));
store("stale-states", { write: files(...["thinking", "permission", "background", "done", "idle", "other"].map((s) => file(s, status(s, { ts: NOW - 901 })))) });
store("leftovers", { write: files(...["idle", "done", "background", "thinking", "other"]
  .flatMap((s) => [43200, 43201].map((age) => file(`${s}-${age}`, status(s, { ts: NOW - age }))))) });
store("unused-hidden", { write: file("spare", status("idle", { transcript: "{dir}/spare.jsonl" })) },
  { write: files({ "resumed.jsonl": "{}" }, file("resumed", status("idle", { transcript: "{dir}/resumed.jsonl" })), file("older-hooks", status("idle"))) },
  { write: files({ "spare.jsonl": "{}" }, file("spare", status("thinking", { transcript: "{dir}/spare.jsonl" }))) },
  { write: file("spare", status("done", { transcript: "{dir}/none.jsonl" })) });
store("process-gone", { write: files(file("crashed", status("thinking", { pid: 111 })), file("live", status("thinking", { pid: 222 })),
  file("older", status("thinking")), file("negative", status("thinking", { pid: -5 }))), gone: [111, 0, -5] }, { gone: [222] });
store("nothing", {});
store("edge-case-of-names", { write: file("Abc", status("tool")) }, { delete: [S + "Abc"], write: file("aBC", status("tool")) });
store("edge-subfolder", { mkdir: [S + "folder"], write: file("a", status("tool")) });

const interrupted = (name, transcript, o = {}) =>
  store("interrupt-" + name, { write: files({ "t.jsonl": transcript }, file("a", status("thinking", { transcript: "{dir}/t.jsonl", ...o }))) });
const MARK = '{"text":"[Request interrupted by user]"}';
interrupted("last-line", `{"a":1}\n${MARK}\n`);
interrupted("not-last", `${MARK}\n{"a":1}\n`);
interrupted("quoted-prompt", '{"type":"user","message":{"content":"why was it interrupted by user?"}}\n');
interrupted("quoted-tool", '{"toolUseResult":{"stdout":"LastLineContains(t, \\"text\\":\\"[Request interrupted by user\\")"}}\n');
interrupted("for-tool-use", '{"text":"[Request interrupted by user for tool use]"}\n');
interrupted("other-case", '{"TEXT":"[request INTERRUPTED by user]"}\n');
interrupted("edge-long-s", '{"text":"[Reque\u017ft interrupted by u\u017fer]"}\n');
interrupted("edge-blank-lines-after", `${MARK}\r\n  \r\n\t\n\u00a0\n`);
interrupted("edge-no-newline", MARK);
interrupted("edge-empty", "");
interrupted("edge-only-blank", "\n\n  \n");
interrupted("edge-only-newline", "\n");
interrupted("edge-bom", "\ufeff" + MARK);
interrupted("edge-marker-outside-window", MARK.slice(0, -1) + "x".repeat(8200) + "}");
interrupted("edge-marker-at-window-start", "y".repeat(50) + "\n" + MARK.slice(0, -1) + " ".repeat(8192 - MARK.length) + "}");
interrupted("edge-cut-inside-a-character", "😀".repeat(3000) + MARK);
interrupted("edge-long-file", '{"a":"щ"}\n'.repeat(2000) + MARK + "\n");
interrupted("edge-background-state", MARK, { state: "background" });
interrupted("edge-permission-state", MARK, { state: "permission" });
interrupted("edge-done-state", MARK, { state: "done" });
const bytes = (...parts) => ({ b64: Buffer.concat(parts.map((p) => Buffer.from(p))).toString("base64") });
interrupted("edge-invalid-utf8", bytes([0xff, 0xc3, 0x28, 0xe2, 0x82], MARK));
store("interrupt-edge-transcript-is-a-folder", { mkdir: ["folder"], write: file("a", status("tool", { transcript: "{dir}/folder" })) },
  { write: file("a", status("idle", { transcript: "{dir}/folder" })) });

// ----- StateStore, and JSON reading: one state.json after another -----
const state = (name, ...texts) => add("state", name, { steps: texts.map((t) =>
  typeof t === "string" || t.b64 ? { now: NOW, write: { [SB + "state.json"]: t } } : { now: NOW, ...t }) });
state("reads", j({ state: "tool", label: "Editing", sessionId: "s1", startedAt: NOW - 3, ts: NOW }));
state("missing", {});
state("counts", { write: files(file("a", ""), file("b", j({ state: "idle" }))) }, { mkdir: [S + "folder"] }, { rmdir: [SB + "sessions.d"] });
state("kept-after-delete", status("tool"), { delete: [SB + "state.json"] });
state("kept-while-broken", status("tool"), "{", status("done"));
state("stale", status("tool"), { now: NOW + 900 }, { now: NOW + 900.5 }, { now: NOW + 901 }, { now: NOW });
const one = (extra) => `{"state":"tool","ts":${NOW},${extra}}`;
state("edge-empty", "", " ", "null", "[]", "5", '"x"', "{}", '{"state":""}', '{"state":null}', '{"state":5,"label":true}');
state("edge-types", one('"label":null,"project":{},"pid":"12","detail":[1]'), one('"startedAt":"5"'), one('"lastTurnSeconds":false'));
state("edge-pid", ...["12.9", "-3.7", "1e3", "2147483648", "-2147483649", "1e300", "0.5"].map((n) => one(`"pid":${n}`)));
state("edge-numbers", ...["-0", "0.1", "123456789012345678901234567890", "1.7976931348623157e308", "5e-324", "1e-999", "1E+2", "100000000000000000000",
  "1e15", "1e16", "0.0001", "0.00001", "12345.678"].map((n) => one(`"startedAt":${n}`)));
state("edge-bad-numbers", ...["01", "+1", ".5", "1.", "1e", "0x1", "NaN", "Infinity", "-", "1 2"].map((n) => one(`"label":"L${n}","startedAt":${n}`)));
state("edge-unicode", one('"label":"Їжак 😀 \\u0457\\ud83d\\ude00 \\/ \\b\\f\\n\\r\\t \\" \\\\"'), one('"label":"e\u0301 \u200d \u2028 \u00ad \u007f \u0080"'),
  one("\"label\":\"<a href='x'>&+`\""));
state("edge-lone-surrogate", one('"label":"ok"'), one('"label":"\\ud83d"'), one('"other":"\\ud83d","label":"still read"'), one('"label":"\\ude00x"'), one('"label":"after"'));
state("edge-escapes", ...["\\x41", "\\u12", "\\u12G4", "\\", "a\tb", "a\nb", "\\U0041"].map((t) => one(`"label":"${t}"`)));
state("edge-duplicate-keys", `{"state":"idle","state":"tool","ts":1,"ts":${NOW},"label":"a","label":"b","label":5}`, one('"\\u006cabel":"escaped key"'), one('"Label":"other case"'));
state("edge-syntax", "{,}", '{"state":"tool",}', '{"state" "tool"}', '{state:"tool"}', "{'state':'tool'}", '{"state":"tool"} x', '{"state":"tool"}{}',
  '// c\n{"state":"tool"}', '{"state":tru}', '{"state":True}', "{", '{"a":[1,]}', '{"a":[1 2]}', '{"a":}', '{"a":[}', '{"state":"done"}');
state("edge-depth", ...[62, 63, 64, 65].map((n) => `{"a":${"[".repeat(n)}${"]".repeat(n)},"state":"tool","label":"${n}","ts":${NOW}}`));
state("edge-whitespace", `\r\n\t {"state"\t:\r"tool" ,\n"ts": ${NOW}} \n`, '\u00a0{"state":"tool"}', '\f{"state":"tool"}', '{"state":"done"}\0');
const utf16 = (text) => Buffer.from(text, "utf16le");
state("edge-encodings", bytes([0xef, 0xbb, 0xbf], status("tool", { label: "bom" })), bytes([0xff, 0xfe], utf16(status("tool", { label: "utf16 ї" }))),
  bytes([0xfe, 0xff], utf16(status("tool", { label: "utf16be" })).swap16()),
  bytes(`{"state":"tool","ts":${NOW},"label":"`, [0xff, 0x41, 0xc3, 0xe2, 0x82, 0x42, 0xf0, 0x9f, 0x98], '"}'),
  bytes(`{"state":"tool","ts":${NOW},"label":"`, [0xed, 0xa0, 0x80, 0xc0, 0xaf, 0xf5, 0x80], '"}'));

// ----- SessionFocus -----
const s = (sessionId, st, ts = 0) => ({ sessionId, state: st, ts });
const pick = (sessions, current = null) => ({ sessions, current });
add("focus", "tests", { calls: [pick([]), pick([s("a", "idle")]), pick([s("a", "idle")], "gone"),
  ...[["permission", "thinking"], ["permission", "tool"], ["thinking", "done"], ["thinking", "background"], ["background", "done"], ["tool", "idle"], ["done", "idle"]]
    .flatMap(([hi, lo]) => [null, "lo"].map((c) => pick([s("lo", lo, 100), s("hi", hi, 1)], c))),
  pick([s("first", "thinking", 10), s("newer", "tool", 20)], "first"), pick([s("a", "thinking", 10), s("b", "tool", 20), s("c", "idle", 30)]),
  pick([s("first", "done", 30), s("other", "thinking", 20)], "first"), pick([s("a", "thinking", 10), s("b", "permission", 20)], "a"),
  pick([s("a", "thinking", 10), s("b", "tool", 30)], "b"), pick([s("a", "idle", 5), s("b", "idle", 9)], "ended")],
ranks: ["permission", "thinking", "tool", "background", "done", "idle", "something-new", "", "Permission"] });
add("focus", "edge-ties", { calls: [pick([s("a", "tool", 5), s("b", "tool", 5)]), pick([s("a", "tool", 5), s("b", "thinking", 5), s("c", "tool", 4)]),
  pick([s("", "tool", 1), s("b", "tool", 2)], ""), pick([s("A", "idle", 1), s("b", "idle", 2)], "a"), pick([s("x", "idle", -1), s("y", "idle", 0)])] });

// ----- SessionNames, SessionOrder, SessionText -----
const p = (sessionId, project, ts = 0, title = "") => ({ sessionId, project, ts, title });
add("text", "names-and-order", { groups: [[p("1", "api"), p("2", "web"), p("3", "api"), p("4", "API")], [p("1", "api", 0, "Fix login"), p("2", "api")],
  [p("1", ""), p("2", "  ")], [p("1", "api", 10), p("2", "web", 30), p("3", "API", 40), p("4", "web", 20)], []] });
add("text", "edge-names", { groups: [[p("1", "Їжак"), p("2", "їЖАК"), p("3", "straße"), p("4", "STRASSE"), p("5", "STRAßE")], [p("1", "\u017fet"), p("2", "set"), p("3", "SET")],
  [p("1", "İx"), p("2", "ix"), p("3", "ıx"), p("4", "IX")], [p("1", "K"), p("2", "k"), p("3", "\u212a")], [p("1", "σ"), p("2", "ς"), p("3", "Σ")], [p("1", "𐐨"), p("2", "𐐀")],
  [p("1", "a", 5), p("2", "b", 5), p("3", "a", 5)], [p("1", "x", 0, "Claude"), p("2", "", 0, " "), p("3", "\u00a0")],
  [p("1", "ǆ"), p("2", "ǅ"), p("3", "Ǆ"), p("4", "µ"), p("5", "μ"), p("6", "ᾳ"), p("7", "ᾼ"), p("8", "ŉ")]] });
const t = (st, startedAt, ts) => ({ state: st, startedAt, ts });
add("text", "time", { now: 10000, sessions: [t("tool", 9940, 9990), t("tool", 0, 9990), t("permission", 9940, 9990), t("done", 0, 9941), t("done", 0, 9940), t("idle", 0, 6400), t("idle", 0, 0),
  t("background", 1, 9999), t("thinking", 10005, 0), t("done", 0, 10050), t("done", 0, 6400.5), t("idle", 0, 9940.5), t("idle", 0, 0.5), t("x", 5, 9000)] });
const q = (st, label, detail, title = "") => ({ state: st, label, detail, title, project: "api" });
add("text", "status", { sessions: [q("thinking", "", ""), q("tool", "Editing", "", "Fix login"), q("tool", "", ""), q("permission", "", ""), q("permission", "", "Bash"),
  q("permission", "", "Claude needs your permission to use Write"), q("background", "2 background tasks", ""), q("background", "", ""), q("done", "x", ""), q("idle", "x", "y", "\t"),
  q("whatever", "", ""), q("permission", "", " "), q("tool", " ", "")] });
add("text", "durations", { durations: [0, -5, 59.9, 60, 192, 3600, 3900, 3599.99, 86400, 360000, 2147483647, 2147483648, 1e300, -1e300, 0.9999999] });
add("text", "subjects", { subjects: ["Bash", " Bash. ", "to use Write", "Claude needs your permission to use Bash", "a USE b use c...", " use ", "x use ", "use Bash", "mcp__x__y.",
  "Дозвіл use Їжак.", "İİ use x", "a u\u017fe b", "İ".repeat(5) + " USE y.", "x use a. ", "x use . . ."] });

// ----- SessionTransitions, NotificationPolicy, ToastLayout -----
const u = (sessionId, st, lastTurnSeconds = 0) => ({ sessionId, state: st, lastTurnSeconds });
const updates = (name, ...list) => add("transitions", name, { updates: list });
updates("first-sight", [u("a", "permission"), u("b", "done", 300)]);
updates("permission", [u("a", "thinking")], [u("a", "permission")], [u("a", "permission")], [u("a", "tool")]);
updates("finish-from-permission", [u("a", "permission")], [u("a", "done", 40)]);
updates("background-is-not-finished", [u("a", "thinking")], [u("a", "background")], [u("a", "tool")], [u("a", "done", 600)]);
updates("separate-sessions", [u("a", "thinking"), u("b", "thinking")], [u("a", "thinking"), u("b", "done", 30)]);
updates("ends-once", [u("a", "permission"), u("b", "idle")], [u("b", "idle")], [u("b", "idle")]);
updates("edge-swap", [u("a", "tool"), u("b", "tool"), u("c", "tool")], [u("d", "tool"), u("b", "done")], [], [u("a", "done")], [u("a", "permission"), u("A", "done")]);
updates("edge-ended-order", [u("a", "tool"), u("b", "tool"), u("c", "tool"), u("d", "tool")], [u("a", "tool"), u("c", "tool"), u("d", "tool")],
  [u("e", "tool"), u("a", "tool"), u("c", "tool"), u("d", "tool")], []);
updates("edge-duplicate-ids", [u("a", "tool"), u("a", "done")], [u("a", "tool")], [u("a", "done"), u("a", "done")]);

const kinds = ["PermissionRequested", "PermissionResolved", "Finished", "Ended"];
add("policy", "all", { calls: kinds.flatMap((kind) => [{}, { ShowNotifications: false }, { NotifyPermission: false }, { NotifyFinished: false }]
  .flatMap((settings) => [{}, { busy: true }, { looking: true }].map((o) => ({ kind, settings, lastTurnSeconds: 60, ...o })))) });
add("policy", "turn-length", { calls: [19.9, 19.999999, 20, 600, 0, -1].map((lastTurnSeconds) => ({ kind: "Finished", settings: {}, lastTurnSeconds })) });
const place = (left, width, count, top = 1043, height = 52) => ({ left, width, top, count, height });
add("layout", "tests", { place: [place(1400, 247, 2), place(1360, 287, 2), place(1500, 0, 1), place(0, 220, 3), place(-440.5, 219.9, 2, 12.25), place(10, 230, 0)],
  tops: [{ anchor: 1000, heights: [50, 40, 60] }, { anchor: 1000, heights: [] }, { anchor: 0.1, heights: [0.2, 33.3] }] });

// ----- Settings -----
const FULL = { ShowTimer: false, PlayCompletionSound: true, ShowUsageBars: false, OpenChatTab: false, ShowNotifications: false, NotifyPermission: false, NotifyFinished: false,
  Monitors: ["\\\\.\\DISPLAY2"], Style: "Crab" };
add("settings", "save-defaults", { save: true });
add("settings", "round-trip", { file: j(FULL), save: true });
add("settings", "file-broken", { file: "{", save: true });
add("settings", "file-bom", { file: "\ufeff" + j(FULL), save: true });
add("settings", "parse", { parse: ["{}", j(FULL), j({ FetchUsageOnline: true, UsageApiOptIn: true, UsageRefreshMinutes: 2 }), '{"showtimer":false,"STYLE":"crab","monitors":["a","b"]}',
  '{"Style":"Code"}', '{"Style":"code"}', '{"Style":2}', '{"Style":7}', '{"Style":-1}', "null"] });
add("settings", "edge-parse", { parse: ["", " ", "[]", "5", "{", '{"ShowTimer":1}', '{"ShowTimer":"true"}', '{"ShowTimer":null}', '{"Monitors":null}', '{"Monitors":"x"}', '{"Monitors":[null]}',
  '{"Monitors":[1]}', '{"Monitors":{}}', '{"Monitors":["a"],"Monitors":["b"]}', '{"Monitors":["a","a"]}', '{"ShowTimer":false,"showTimer":true}', '{"ShowTimer":false,}', '{"ShowTimer":false} x',
  '{"Other":{"deep":[1,{"a":null}]},"ShowTimer":false}', '{"Other":"\\ud800","ShowTimer":false}', '{"\\u0053howTimer":false}', '{"ShowTimer ":false}', '/*c*/{"ShowTimer":false}',
  '{"\u017fhowTimer":false}', '{"Monitor\u017f":["x"]}'] });
add("settings", "edge-style", { parse: ["nope", "", "2", " Crab ", "Spark, Crab", "Code,Crab", "-1", "+2", "3000000000", "CRAB", "Crab,", "\u212arab"].map((v) => j({ Style: v }))
  .concat(["null", "1.5", "1.0", "3000000000", "true", "[]", "1e0"].map((v) => `{"Style":${v}}`)) });
add("settings", "edge-escaping", { parse: [j({ Monitors: ["Їжак 😀 é \u2028 \u00a0", "<>&'\"+`\\/", "\b\f\n\r\t\u0001\u007f\u0080", "~ !#$%()*,-.:;=?@[]^_{|}", "\ufeff\ufffd\uffff"] }),
  '{"Monitors":["\\ud800"]}', '{"Monitors":["a\\udc00b"]}'] });

// ----- UsageStore -----
const USAGE = SB + "usage.json";
const usage = (name, ...steps) => add("usage", name, { steps: steps.map((c) => (typeof c === "string" ? { now: NOW, write: { [USAGE]: c } } : { now: NOW, ...c })) });
usage("missing", {});
usage("parses", j({ fiveHour: { pct: 31, resetsAt: NOW + 3600 }, sevenDay: { pct: 24.5, resetsAt: NOW + 86400 }, source: "api", ts: NOW - 10 }),
  { now: NOW + 3600 }, { now: NOW + 3599.5 }, { now: NOW + 86401 });
usage("past-reset", j({ fiveHour: { pct: 97, resetsAt: NOW - 1 }, sevenDay: { pct: 40, resetsAt: NOW + 10 } }), j({ fiveHour: { pct: 97, resetsAt: NOW } }), j({ fiveHour: { pct: 97, resetsAt: -5 } }));
usage("absent-and-clamped", j({ fiveHour: { pct: 140, resetsAt: 0 } }), j({ sevenDay: { pct: -3 } }), j({ fiveHour: null, sevenDay: null }));
usage("deleted", j({ fiveHour: { pct: 10, resetsAt: 0 } }), { delete: [USAGE] });
usage("edge", "", "[]", "{", j({ fiveHour: { pct: "5" }, sevenDay: [] }), j({ fiveHour: { pct: 1, resetsAt: "x" }, source: 5, ts: "1" }), j({ fiveHour: { resetsAt: 5 }, source: "ї" }),
  '{"source":"\\ud800","fiveHour":{"pct":1}}', '{"fiveHour":{"pct":-0.0}}', '{"fiveHour":{"pct":1e999}}');
usage("broken-keeps-old", j({ fiveHour: { pct: 10 } }), "{", j({ fiveHour: { pct: 20 } }));

// ----- UsageUpdater and UsageFile -----
const claude = (fetchedAtMs, five, seven) => j({ numStartups: 12, oauthAccount: { emailAddress: "someone@example.com" }, cachedUsageUtilization: { fetchedAtMs, utilization: {
  five_hour: { utilization: five, resets_at: "2026-10-15T20:09:59.550255+00:00" }, seven_day: { utilization: seven, resets_at: "2026-10-16T15:59:59.550282+00:00" } } } });
const CJ = ".claude.json";
const updater = (name, steps, o = {}) => add("updater", name, { steps, ...o });
const cj = (c) => ({ write: { [CJ]: typeof c === "string" ? c : j(c) } });
updater("copies", [cj(claude(1_800_000_000_000, 31, 24)), {}, cj(claude(1_800_000_100_999, 31, 24)), cj(claude(1_800_000_200_000, 32.25, 24))]);
updater("older-cache", [{ write: { [USAGE]: j({ fiveHour: { pct: 50, resetsAt: 0 }, sevenDay: null, source: "statusline", ts: 1_800_000_100 }), [CJ]: claude(1_800_000_000_000, 31, 24) } },
  cj(claude(1_800_000_100_500, 31, 24)), cj(claude(1_800_000_101_000, 31, 24))]);
updater("missing-or-broken", [{}, cj("{ not json"), cj(claude(1_800_000_000_000, 5, 6))]);
updater("edge", [cj("{}"), cj("[]"), cj({ cachedUsageUtilization: null }), cj({ cachedUsageUtilization: { fetchedAtMs: "1", utilization: {} } }),
  cj({ cachedUsageUtilization: { fetchedAtMs: 1e12, utilization: { five_hour: null } } }),
  cj(j({ history: "cut", cachedUsageUtilization: { fetchedAtMs: 1.5e12, utilization: { seven_day: { utilization: 7 } } } }).replace("cut", "\\ud83d")),
  { write: { [USAGE]: "{", [CJ]: claude(1, 1, 1) } }, cj(claude(-5000, 1, 1))]);
updater("culture", [cj(claude(1_800_000_000_000, 31.25, 24.96))], { culture: "uk-UA" });
const response = (utilization, resets_at) => j({ five_hour: { utilization, resets_at } });
const write = (text, ts = 1, source = "api") => ({ response: text, ts, source });
add("usagefile", "unchanged", { calls: [write(response(10, 0), 1), write(response(10, 0), 2), write(response(11, 0), 3)] });
add("usagefile", "status", { calls: [...["ok", "ok", "HTTP 500", "ok"].map((st) => ({ source: "api", status: st })), { source: "a-longer-source", status: "ok" }] });
add("usagefile", "unrecognised", { calls: ["{}", "[]", '{"five_hour":{"utilization":"x"}}', "5", '{"five_hour":5,"seven_day":{"utilization":1}}', "x"].map((r) => write(r)) });
add("usagefile", "edge-statusline-values", { calls: [j({ fiveHour: { pct: 10, resetsAt: 0 }, sevenDay: null, ts: 5 }), '{"fiveHour":{"pct":10.0,"resetsAt":0},"sevenDay":null}',
  '{"sevenDay":null, "fiveHour" : { "pct" : 10 , "resetsAt" : 0 } }', '{"fiveHour":{"resetsAt":0,"pct":10}}', '{"fiveHour":{"pct":10,"resetsAt":0}}', "[]"]
  .map((existing) => ({ existing, ...write(response(10, 0)) })).concat([{ existing: '{"ts":"x"}' }, { existing: "[]" }, { existing: '{"ts":7.5}' }]) });
add("usagefile", "edge-numbers", { calls: [0, 100, 101, -1, 0.1, 33.333333333333336, 1e-7, 99.95, 0.05, 0.25, 0.35, 12.449, 1 / 3].map((n, i) => write(response(n, n * 1e9), i)) });
add("usagefile", "edge-dates", { calls: ["2026-10-15T20:09:59.550255+00:00", "2026-10-15T20:09:59Z", "2026-10-15T20:09:59.5Z", "2026-10-15T20:09:58.5Z", "2026-10-15T20:09:59.4999Z", "2026-10-15T20:09:59",
  "2026-10-15T23:09:59+03:00", "2026-10-15T14:39:59-05:30", "2026-10-15", "2026-10-15T20:09", "2026-10-15T20:09Z", "2026-10-15 20:09:59", "2026-10-15T20:09:59.1234567Z", "2026-10-15T20:09:59.123456789Z",
  " 2026-10-15T20:09:59Z ", "2024-02-29T00:00:00Z", "2026-02-29T00:00:00Z", "2026-13-01T00:00:00Z", "2026-10-15T25:00:00Z", "2026-10-15T24:00:00Z", "2026-10-15T20:60:00Z", "2026-10-15T20:09:60Z",
  "2026-10-15T20:09:59+15:00", "1969-12-31T23:59:58.5Z", "0001-01-01T00:00:00Z", "", "soon", "2026-10-15T", null, true, 1.5].map((d, i) => write(response(i + 1, d), i)) });

// ----- SessionWindows -----
const ANTIGRAVITY = [[14944, 16340, "claude.exe"], [16340, 23160, "Antigravity IDE.exe"], [23160, 7552, "Antigravity IDE.exe"], [7552, 7000, "explorer.exe"]];
const w = (pid, project, processes, ...windows) => ({ pid, project, processes, windows });
const deep = Array.from({ length: 10 }, (_, i) => [i + 1, i + 2, i ? `p${i + 1}.exe` : "claude.exe"]);
add("window", "tests", { calls: [
  w(14944, "claude-status-bar", ANTIGRAVITY, [1, 23160, "claude-status-bar - Antigravity IDE", 5], [9, 7552, "Program Manager", 90]),
  ...["claude-status-bar", "CLAUDE-STATUS-BAR"].map((name) => w(14944, name, ANTIGRAVITY, [1, 23160, "notes - Antigravity IDE", 1],
    [2, 23160, "claude-status-bar - Antigravity IDE", 7], [3, 23160, "api - Antigravity IDE", 3])),
  ...["unrelated", "", "  "].map((name) => w(14944, name, ANTIGRAVITY, [1, 23160, "notes - Antigravity IDE", 4], [2, 23160, "api - Antigravity IDE", 2])),
  w(500, "my-api", [[500, 400, "claude.exe"], [400, 300, "pwsh.exe"], [300, 7552, "WindowsTerminal.exe"], [7552, 7000, "explorer.exe"]], [7, 300, "PowerShell", 3]),
  w(10, "", [[10, 20, "node.exe"], [20, 1, "WindowsTerminal.exe"]], [4, 20, "Terminal", 1]),
  w(500, "", [[500, 400, "claude.exe"], [400, 7552, "cmd.exe"], [7552, 7000, "explorer.exe"]], [9, 7552, "Program Manager", 90]),
  w(99999, "x", ANTIGRAVITY, [1, 23160, "x", 1]), w(0, "x", ANTIGRAVITY, [1, 23160, "x", 1]),
  w(14944, "x", [[14944, 1, "notepad.exe"]], [5, 14944, "Untitled - Notepad", 1]),
  w(1, "", [[1, 2, "claude.exe"], [2, 3, "a.exe"], [3, 1, "b.exe"]]),
  w(1, "", deep, [1, 10, "far", 1]), w(1, "", deep, [1, 9, "too far", 1]), w(1, "", deep, [1, 8, "just in reach", 1])],
exes: ["claude.exe", "Claude.EXE", "claude", "node.exe", "nodejs.exe", "notepad.exe", ""] });
add("window", "edge", { calls: [w(-4, "", ANTIGRAVITY), w(1, "їжак", [[1, 0, "claude.exe"]], [1, 1, "x", 2], [2, 1, "ЇЖАК - Code", 3]), w(1, "", [[1, 0, "claude.exe"]]),
  w(1, "", [[1, 2, "claude.exe"], [2, 3, "SIHOST.exe"], [3, 0, "x.exe"]], [1, 3, "t", 1]), w(1, "", [[1, 2, "claude.exe"], [2, 3, "system"], [3, 0, "x.exe"]], [1, 3, "t", 1]),
  w(1, "", [[1, 99, "claude.exe"]]), w(1, "", [[1, 2, "claude-code.exe"], [2, 0, "x"]], [8, 2, "t", 1], [9, 2, "u", 1])],
exes: ["C:\\x\\claude.exe", "c:/x/node.exe", "claude.exe.old", ".exe", "node.", "node", "claude-x.y.z", "C:\\claude\\x.exe", "NODE.COM", "nod\u0435.exe", "x:node.exe"] });

// ----- ChatTabLink -----
const ID = "3f2b8c1e-7a4d-4e9b-9c6a-1d5e0f2a8b47";
const AG = "C:\\Users\\me\\AppData\\Local\\Programs\\Antigravity IDE\\Antigravity IDE.exe";
const AGC = "c:\\Users\\me\\.antigravity-ide\\extensions\\anthropic.claude-code-2.1.296-win32-x64\\resources\\native-binary\\claude.exe";
const TAIL = AGC.slice(AGC.indexOf("anthropic"));
const VS = "C:\\Program Files\\Microsoft VS Code\\Code.exe";
const VSC = "C:\\Users\\me\\.vscode\\extensions\\anthropic.claude-code-2.1.144-win32-x64\\resources\\native-binary\\claude.exe";
const FORK = "D:\\Tools\\SomeFork\\SomeFork.exe";
const plan = (o) => ({ id: ID, session: AGC, parent: AG, owner: AG, product: '{"nameShort":"Antigravity IDE","urlProtocol":"antigravity-ide"}', ...o });
const plans = (name, list) => add("chattab", name, { plans: list.map(plan) });
plans("plans", [{}, { session: VSC, parent: VS, owner: VS, product: '{"urlProtocol":"vscode"}' },
  { session: "D:\\data\\.some-fork\\extensions\\anthropic.claude-code-3.0.0\\resources\\native-binary\\claude.exe", parent: FORK, owner: FORK, product: '{"urlProtocol":"some-fork"}' },
  { session: "C:\\Users\\me\\.local\\bin\\claude.exe", parent: "C:\\Program Files\\PowerShell\\7\\pwsh.exe" }, { parent: "C:\\Program Files\\Git\\usr\\bin\\bash.exe" },
  { session: "C:\\Users\\me\\AppData\\Roaming\\npm\\node_modules\\@anthropic-ai\\claude-code\\claude.exe" },
  ...["not-a-guid", "", ID + "&prompt=rm -rf", `{${ID}}`, ID.replaceAll("-", ""), ID.toUpperCase()].map((id) => ({ id })),
  { noRoute: true }, { session: null }, { parent: null }, { owner: null }, { product: null }]);
plans("edge-ids", [` ${ID} `, `\t${ID}\n`, "+" + ID.slice(1), "0x" + ID.slice(2), "+0x" + ID.slice(3), ID.slice(0, 9) + "+a4d" + ID.slice(13), ID.slice(0, 9) + "0x4d" + ID.slice(13),
  ID.slice(0, 24) + "0x5e0f2a8b47", ID.slice(0, 24) + "+d5e0f2a8b47", "00000000-0000-0000-0000-000000000000", ID.slice(0, 35), ID + "0", ID.replace("-", "_"), "ї" + ID.slice(1), "g" + ID.slice(1),
  "0X" + ID.slice(2), "++" + ID.slice(2), "0x0x" + ID.slice(4)].map((id) => ({ id })));
plans("edge-paths", [AGC.replaceAll("\\", "/"), AGC.toUpperCase(), AGC.replace(".exe", ""), AGC.replace(".exe", ".exe.exe"), AGC + "\n", AGC + "\n\n", AGC.replace("-2.1.296-win32-x64", "-"),
  AGC.replace("-2.1.296-win32-x64", ""), TAIL, "\\" + TAIL, AGC.replace("claude.exe", "claude.EXE"), AGC.replace("resources", "re\u017fources"), AGC.replace("anthropic", "anthrop\u0130c"),
  AGC.replace("native", "nat\u0131ve"), AGC.replace("-2.1.296-win32-x64", "-😀ї"), AGC.replace("\\resources", "\\x\\resources"), "c:\\a\nb\\" + TAIL].map((session) => ({ session }))
  .concat([{ parent: AG.toLowerCase() }, { parent: AG.replaceAll("\\", "/") }]));
const proto = (v) => j({ urlProtocol: v });
add("chattab", "products", { products: ["", " ", "not json", "[]", "null", '{"nameShort":"Code"}', proto(42), proto("vscode://evil"), proto("bad scheme"), proto("VSCode"), proto("1code"), proto("vscode"),
  proto(""), proto("vscode\n"), proto("vscode\n\n"), proto("a".repeat(32)), proto("a".repeat(33)), proto("a+b.c-d9"), proto("ї"), proto("a"), '{"urlProtocol":"a","urlProtocol":"b"}'] });
const OPEN = '"claude-vscode.primaryEditor.open"';
add("chattab", "routes", { extensions: [
  `$.subscriptions.push(w1.window.registerUriHandler({handleUri(_){switch(_.path){case"/install-plugin":{return}case"/open":{w1.commands.executeCommand(${OPEN},R,A);return}}}}))`,
  `registerUriHandler({handleUri(u) { switch (u.path) { case '/open': commands.executeCommand(${OPEN}, s) } }})`, "registerUriHandler", `case"/open":{executeCommand(${OPEN})}`,
  'registerUriHandler({handleUri(u){switch(u.path){case"/open":{executeCommand("claude-vscode.editor.open")}}}})', `registerUriHandler({handleUri(u){switch(u.path){case"/opened":{executeCommand(${OPEN})}}}})`,
  ...["case`/open`", `case"/open'`, 'case\u00a0\u2003\n"/open"', 'case\ufeff"/open"', 'Case"/open"', 'casecase "/open"', 'case "/x" case "/open"', 'case\u0085\u180e"/open"', 'case\u0085"/open"', 'case\u200b"/open"']
    .map((c) => `registerUriHandler ${c} ${OPEN}`), `registerurihandler case"/open" ${OPEN}`, ""] });
const EXT = "ext/anthropic.claude-code-1.0.0";
const ROUTE = `registerUriHandler case"/open" ${OPEN}`;
add("editorfiles", "tests", { steps: [{ write: { [EXT + "/extension.js"]: ROUTE, "ed/resources/app/product.json": '{"urlProtocol":"x-editor"}' }, route: ["{dir}/" + EXT, "{dir}/missing"],
  product: ["{dir}/ed/Editor.exe", "{dir}/ed/sub/Editor.exe", "Editor.exe", ""] },
{ write: { [EXT + "/extension.js"]: "nothing here", "missing/extension.js": ROUTE }, route: ["{dir}/" + EXT, "{dir}/" + EXT.toUpperCase(), "{dir}/missing"] }] });
add("launch", "tests", { tabs: [{ exe: VS, uri: `vscode://anthropic.claude-code/open?session=${ID}` }, { exe: "Code.exe", uri: "a b" }, { exe: "C:\\Code.exe", uri: "" }, { exe: "C:/a/b/Code.exe", uri: "x" }],
  variables: ["ELECTRON_RUN_AS_NODE", "electron_run_as_node", "VSCODE_IPC_HOOK", "VSCODE_PID", "VSCODE_ESM_ENTRYPOINT", "CLAUDE_CODE_MESSAGING_TOKEN", "CLAUDE_CODE_SESSION_ID", "CLAUDE_AGENT_SDK_VERSION",
    "CLAUDECODE", "CLAUDE_PID", "PATH", "SYSTEMROOT", "USERPROFILE", "CLAUDE_CONFIG_DIR", "ELECTRONIC", "", "claudecode", "CLAUDECODE2", "VSCODE_", "V\u017fCODE_X", "=C:"],
  debounce: [[0, "a"], [0, "a"], [0, "b"], [1900, "a"], [2000, "b"], [2100, "a"], [2100, "A"], [4099, "a"], [4100, "a"]] });
add("verbs", "all", {});

// ----- helpers inside the WPF classes -----
const D = [[31, NOW], [31.5, NOW], [0, 0], [2.5, 0], [3.5, 0], [99.5, 1790000000], [100, -5], [0.4, 1], [50, NOW + 43200], [50, NOW + 0.9], [1, 1774746000], [1, 1792976400]];
for (const culture of ["uk-UA", "en-US", "de-DE", "ja-JP"])
  add("ui", `describe-${culture}`, { culture, describe: [...D.flatMap((x) => [[x, true], [x, false]]), [null, true], ...Array.from({ length: 7 }, (_, d) => [[5, NOW + d * 86400], true])] });
add("ui", "edge-describe-out-of-range", { describe: [[[5, 1e300], true], [[5, 253402300800], false]] });
add("ui", "bars", { bars: [null, [0, 0], [0.1, 0], [1, 0], [11, 0], [13.8, 0], [13.9, 0], [25, 0], [47.2222222222222, 0], [50, 0], [52.7777777777778, 0], [79.99, 0], [80, 0], [100, 0]] });
const many = (...states) => states.map((x, i) => ({ sessionId: `s${i}`, state: x }));
const dots = (focus, sessions, hover = null) => ({ focus, sessions, hover });
add("ui", "dots", { dots: [dots("s0", many("tool")), dots("s1", many("idle", "done")), dots("s0", many("tool", "permission", "background", "thinking", "other")), dots("s0", many("idle", "idle"), "s1"),
  dots("s0", many("idle", "idle"), "gone"), dots("s5", many("idle", "done", "background", "idle", "tool", "permission")), dots("s0", many(...Array(7).fill("idle"))),
  dots("s0", many(...Array(6).fill("tool"), "idle", "permission")), dots("s5", many(...Array(5).fill("permission"), "tool"))] });
const toast = (kind, name, session) => ({ kind, name, session });
add("ui", "toasts", { toasts: [toast("PermissionRequested", "N", {}), toast("PermissionRequested", "N", { detail: "Claude needs your permission to use Bash", title: "t", project: "p" }),
  toast("PermissionRequested", "N", { detail: " ", project: "p" }), toast("Finished", "Їжак", { lastTurnSeconds: 3900, title: "t", project: "api" }),
  toast("Finished", "N", { lastTurnSeconds: 20, project: "p" }), toast("Finished", "N", { title: "t" })] });

process.stdout.write(cases.map((c) => j(c)).join("\n") + "\n");
