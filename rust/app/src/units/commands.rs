//! The commands of rust/oracle/Program.cs and rust/oracle-wpf/Program.cs.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

use status_core::chat_tab::{self, ChatTab, Debounce, EditorFiles, InstalledEditorFiles};
use status_core::json::{self, Value, number as num, quote};
use status_core::sessions::{self, SessionStore};
use status_core::settings::Settings;
use status_core::state::{Session, StateStore};
use status_core::transitions::{self, Event, EventKind, Transitions};
use status_core::usage::{self, Updater, UsageFile, UsageStore, Window};
use status_core::windows::{self, Process};
use status_core::{files, ui, verbs};
use status_locale::Locale;

use super::fixture::*;

pub fn run(command: &str) -> ExitCode {
    let home = Home::create();
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .expect("a fixture in UTF-8");
    // The second oracle program, which has the ui command, has no folder.
    if command != "ui" {
        input = input.replace("{dir}", &home.with_slashes());
    }
    let input = json::parse(&input).expect("a fixture in JSON");
    let locale = Locale::named(string(&input, "culture").unwrap_or_default());
    match command {
        "state" => state(&input, &home),
        "store" => store(&input, &home),
        "focus" => focus(&input),
        "text" => texts(&input),
        "transitions" => transition_events(&input, &home),
        "policy" => policy(&input),
        "layout" => layout(&input),
        "settings" => settings(&input, &home),
        "usage" => limits(&input, &home),
        "updater" => updater(&input, &home, &locale),
        "usagefile" => usage_file(&input, &home, &locale),
        "window" => window_of(&input),
        "chattab" => chat_tabs(&input),
        "editorfiles" => editor_files(&input, &home),
        "launch" => launch(&input),
        "verbs" => print(array(verbs::ALL.iter().map(|v| quote(v)))),
        "ui" => user_interface(&input, &locale),
        _ => {
            eprint!("unknown command '{command}'\r\n");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}

fn print(line: String) {
    write!(std::io::stdout(), "{line}\r\n").expect("stdout");
}

/// Print `{"a":1,"b":2}` from names and texts that are JSON already.
fn print_object<const N: usize>(all: [(&str, String); N]) {
    print(object(all));
}

fn object<const N: usize>(all: [(&str, String); N]) -> String {
    let all = all.map(|(name, value)| format!("\"{name}\":{value}"));
    format!("{{{}}}", all.join(","))
}

fn shown(s: &Session, home: &Home) -> String {
    object([
        ("state", quote(&s.state)),
        ("label", quote(&s.label)),
        ("tool", quote(&s.tool)),
        ("project", quote(&s.project)),
        ("sessionId", quote(&s.id)),
        ("title", quote(&s.title)),
        ("transcript", quote(&home.hide(&s.transcript))),
        ("startedAt", num(s.started_at)),
        ("ts", num(s.ts)),
        ("pid", s.pid.to_string()),
        ("detail", quote(&s.detail)),
        ("lastTurnSeconds", num(s.last_turn_seconds)),
    ])
}

fn file_names(dir: &Path) -> String {
    let name = |path: &std::path::PathBuf| quote(&path.file_name().unwrap().to_string_lossy());
    array(files::files_in(dir).iter().map(name))
}

// ----- sessions -----

fn state(input: &Value, home: &Home) {
    let mut now = 0.0;
    let mut store = StateStore::new(&home.data());
    home.steps(input, |step| {
        now = step.number("now").unwrap().unwrap_or(now);
        print_object([
            ("state", shown(&store.poll(now), home)),
            ("sessionCount", store.session_count().to_string()),
        ]);
    });
}

fn store(input: &Value, home: &Home) {
    let mut now = 0.0;
    let mut gone = Vec::new();
    let mut store = SessionStore::new(&home.data());
    home.steps(input, |step| {
        now = step.number("now").unwrap().unwrap_or(now);
        gone.extend(list(step, "gone").iter().map(|pid| float(pid) as i32));
        let sessions = store.poll(now, |pid| gone.contains(&pid));
        let session = |s: &Session| {
            let conversation = s.has_conversation();
            object([
                ("session", shown(s, home)),
                (
                    "conversation",
                    conversation.map_or("null".into(), |c| c.to_string()),
                ),
            ])
        };
        print_object([
            ("anyTracked", store.any_tracked().to_string()),
            ("sessions", array(sessions.iter().map(session))),
            ("files", file_names(&home.data().join("sessions.d"))),
        ]);
    });
}

fn focus(input: &Value) {
    for call in list(input, "calls") {
        let sessions = sessions(call.get("sessions").unwrap().unwrap());
        let focus = sessions::focus(&sessions, string(call, "current"));
        print_object([("focus", quoted(focus.map(|s| s.id.as_str())))]);
    }
    for state in list(input, "ranks") {
        print_object([("rank", sessions::rank(text(state)).to_string())]);
    }
}

fn texts(input: &Value) {
    for group in list(input, "groups") {
        let sessions = sessions(group);
        let names = sessions::names(&sessions);
        let order = sessions::by_project(&sessions);
        print_object([
            (
                "names",
                array(sessions.iter().map(|s| quote(&names[&s.id]))),
            ),
            ("order", array(order.iter().map(|s| quote(&s.id)))),
        ]);
    }
    let now = number(input, "now");
    for s in list(input, "sessions").iter().map(session) {
        print_object([
            ("status", quote(&sessions::status(&s))),
            ("project", quote(sessions::project(&s))),
            ("time", quote(&sessions::time(&s, now))),
        ]);
    }
    for seconds in list(input, "durations") {
        print_object([("duration", quote(&sessions::duration(float(seconds))))]);
    }
    for detail in list(input, "subjects") {
        let subject = sessions::permission_subject(text(detail));
        print_object([("subject", quote(subject))]);
    }
}

fn transition_events(input: &Value, home: &Home) {
    let mut transitions = Transitions::default();
    for update in list(input, "updates") {
        let events = transitions.update(&sessions(update));
        print(array(events.iter().map(|e| {
            object([
                ("kind", quote(&format!("{:?}", e.kind))),
                ("session", shown(&e.session, home)),
            ])
        })));
    }
}

fn kind(call: &Value) -> EventKind {
    match string(call, "kind").unwrap() {
        "PermissionRequested" => EventKind::PermissionRequested,
        "PermissionResolved" => EventKind::PermissionResolved,
        "Finished" => EventKind::Finished,
        "Ended" => EventKind::Ended,
        other => panic!("unknown kind {other}"),
    }
}

fn policy(input: &Value) {
    for call in list(input, "calls") {
        let settings = Settings::read(call.get("settings").unwrap().unwrap()).unwrap();
        let event = Event {
            kind: kind(call),
            session: Session {
                last_turn_seconds: number(call, "lastTurnSeconds"),
                ..Session::default()
            },
        };
        let (busy, looking) = (flag(call, "busy"), flag(call, "looking"));
        let show = transitions::should_show(&event, &settings, busy, looking);
        print_object([
            ("show", show.to_string()),
            ("dismisses", transitions::dismisses(event.kind).to_string()),
        ]);
    }
}

fn layout(input: &Value) {
    for p in list(input, "place") {
        let n = |key| number(p, key);
        let places = ui::place_toasts(
            n("left"),
            n("width"),
            n("top"),
            n("count") as usize,
            n("height"),
        );
        print(array(places.into_iter().map(|(left, top, width)| {
            object([
                ("left", num(left)),
                ("top", num(top)),
                ("width", num(width)),
            ])
        })));
    }
    for t in list(input, "tops") {
        let heights: Vec<f64> = list(t, "heights").iter().map(float).collect();
        let tops = ui::toast_tops(number(t, "anchor"), &heights);
        print(array(tops.into_iter().map(num)));
    }
}

// ----- settings and usage -----

fn settings(input: &Value, home: &Home) {
    let path = home.data().join("win-settings.json");
    if let Some(file) = string(input, "file") {
        fs::write(&path, file).unwrap();
    }
    if flag(input, "save") {
        Settings::load(&home.data()).save(&home.data()).unwrap();
        print_object([("saved", quote(&files::read_text(&path).unwrap()))]);
    }
    for saved in list(input, "parse") {
        match Settings::parse(text(saved)) {
            Ok(settings) => print_object([("json", quote(&settings.to_json()))]),
            Err(_) => print_object([("error", "true".into())]),
        }
    }
}

fn limits(input: &Value, home: &Home) {
    let mut now = 0.0;
    let mut store = UsageStore::new(&home.data());
    let window = |w: Option<Window>| {
        w.map_or("null".into(), |w| {
            object([("percent", num(w.percent)), ("resetsAt", num(w.resets_at))])
        })
    };
    home.steps(input, |step| {
        now = step.number("now").unwrap().unwrap_or(now);
        let limits = store.poll(now);
        print_object([
            ("fiveHour", window(limits.five_hour)),
            ("sevenDay", window(limits.seven_day)),
            ("source", quote(&limits.source)),
            ("updatedAt", num(limits.updated_at)),
            ("hasData", limits.has_data().to_string()),
        ]);
    });
}

fn saved_usage(home: &Home) -> String {
    let text = files::read_text(&home.data().join("usage.json")).ok();
    quoted(text.as_deref())
}

fn updater(input: &Value, home: &Home, locale: &Locale) {
    let output = UsageFile::new(&home.data(), locale.decimal_point());
    let mut updater = Updater::new(home.path(), output);
    home.steps(input, |_| {
        let log = updater.tick();
        print_object([
            ("usage", saved_usage(home)),
            ("log", array(log.iter().map(|line| quote(line)))),
            ("files", file_names(&home.data())),
        ]);
    });
}

fn usage_file(input: &Value, home: &Home, locale: &Locale) {
    let mut file = UsageFile::new(&home.data(), locale.decimal_point());
    for call in list(input, "calls") {
        if let Some(existing) = string(call, "existing") {
            fs::write(home.data().join("usage.json"), existing).unwrap();
        }
        let source = string(call, "source").unwrap_or_default();
        let mut log: Vec<String> = string(call, "status")
            .and_then(|status| file.status(source, status))
            .into_iter()
            .collect();
        if let Some(response) = string(call, "response") {
            let ts = number(call, "ts") as i64;
            let line = json::parse(response)
                .and_then(|root| usage::parse_response(&root))
                .and_then(|windows| match windows {
                    Some(windows) => file.write(windows, source, ts),
                    None => Ok(Some("(nothing parsed)".into())),
                });
            log.extend(line.unwrap_or_else(|_| Some("(error)".into())));
        }
        print_object([
            ("usage", saved_usage(home)),
            ("ts", num(file.timestamp())),
            ("log", array(log.iter().map(|line| quote(line)))),
        ]);
    }
}

// ----- windows and chat tabs -----

fn window_of(input: &Value) {
    for call in list(input, "calls") {
        let int = |v: &Value| float(v) as i32;
        let processes: Vec<Process> = list(call, "processes")
            .iter()
            .map(|p| match items(p) {
                [pid, parent, exe] => Process {
                    pid: int(pid),
                    parent: int(parent),
                    exe: text(exe).to_owned(),
                },
                _ => panic!("a process is [pid, parent, exe]"),
            })
            .collect();
        let windows: Vec<windows::Window> = list(call, "windows")
            .iter()
            .map(|w| match items(w) {
                [handle, pid, title, z] => windows::Window {
                    handle: int(handle) as isize,
                    pid: int(pid),
                    title: text(title).to_owned(),
                    z: int(z),
                },
                _ => panic!("a window is [handle, pid, title, z]"),
            })
            .collect();
        let chain = windows::resolve(
            number(call, "pid") as i32,
            string(call, "project").unwrap_or_default(),
            |pid| processes.iter().find(|p| p.pid == pid).cloned(),
            |pid| windows.iter().filter(|w| w.pid == pid).cloned().collect(),
        );
        print(chain.map_or("null".into(), |chain| {
            object([
                ("sessionPid", chain.session.to_string()),
                ("parentPid", chain.parent.to_string()),
                ("window", chain.window.handle.to_string()),
                ("owner", chain.window.pid.to_string()),
            ])
        }));
    }
    for exe in list(input, "exes") {
        let is_session = windows::is_session_process(text(exe));
        print_object([("isSession", is_session.to_string())]);
    }
}

struct FakeEditor<'v> {
    call: &'v Value<'v>,
    route_checks: Vec<String>,
}

impl EditorFiles for FakeEditor<'_> {
    fn product_json(&mut self, _: &str) -> Option<String> {
        string(self.call, "product").map(str::to_owned)
    }

    fn has_open_route(&mut self, extension_dir: &str) -> bool {
        self.route_checks.push(extension_dir.to_owned());
        !flag(self.call, "noRoute")
    }
}

fn chat_tabs(input: &Value) {
    for call in list(input, "plans") {
        let mut files = FakeEditor {
            call,
            route_checks: Vec::new(),
        };
        let get = |key| string(call, key);
        let plan = chat_tab::plan(
            get("id").unwrap_or_default(),
            get("session"),
            get("parent"),
            get("owner"),
            &mut files,
        );
        let tab = |tab: &ChatTab| {
            object([
                ("editorExe", quote(&tab.editor_exe)),
                ("uri", quote(&tab.uri)),
                ("extension", quote(&tab.extension)),
            ])
        };
        print_object([
            ("reason", quote(plan.as_ref().err().unwrap_or(&"ok"))),
            ("tab", plan.as_ref().map_or("null".into(), tab)),
            (
                "routeChecks",
                array(files.route_checks.iter().map(|dir| quote(dir))),
            ),
        ]);
    }
    for product in list(input, "products") {
        let protocol = match product {
            Value::Null => None,
            product => chat_tab::url_protocol(text(product)),
        };
        print_object([("protocol", quoted(protocol.as_deref()))]);
    }
    for js in list(input, "extensions") {
        print_object([("route", chat_tab::has_open_route(text(js)).to_string())]);
    }
}

fn editor_files(input: &Value, home: &Home) {
    let mut files = InstalledEditorFiles::default();
    home.steps(input, |step| {
        let products = list(step, "product")
            .iter()
            .map(|exe| quoted(files.product_json(text(exe)).as_deref()));
        let products = array(products);
        let routes = list(step, "route")
            .iter()
            .map(|dir| files.has_open_route(text(dir)).to_string());
        print_object([("product", products), ("route", array(routes))]);
    });
}

fn launch(input: &Value) {
    for tab in list(input, "tabs") {
        let launch = chat_tab::launch(&ChatTab {
            editor_exe: string(tab, "exe").unwrap().to_owned(),
            uri: string(tab, "uri").unwrap().to_owned(),
            extension: String::new(),
        });
        print_object([
            ("fileName", quote(&launch.exe)),
            (
                "arguments",
                array(launch.arguments.iter().map(|a| quote(a))),
            ),
            ("workingDirectory", quote(&launch.folder)),
            // Not decided by the logic crate: std::process::Command never uses a shell, and the
            // widget passes CREATE_NO_WINDOW. Printed as the original's fixed values.
            ("useShellExecute", "false".into()),
            ("createNoWindow", "true".into()),
        ]);
    }
    for name in list(input, "variables") {
        let removed = chat_tab::is_session_variable(text(name));
        print_object([("removed", removed.to_string())]);
    }
    let mut gate = Debounce::new(2000);
    for entry in list(input, "debounce") {
        let [now, key] = items(entry) else {
            panic!("a debounce entry is [ms, key]");
        };
        let enter = gate.try_enter(text(key), float(now) as i64);
        print_object([("enter", enter.to_string())]);
    }
}

// ----- wording and dots -----

fn user_interface(input: &Value, locale: &Locale) {
    for call in list(input, "describe") {
        let with_day = items(call)[1] == Value::Bool(true);
        let described = ui::describe(window(&items(call)[0]), with_day, |unix| {
            locale.day_and_time(unix)
        });
        print_object([("text", quote(described.as_deref().unwrap_or("(error)")))]);
    }
    let argb = |color: u32| quote(&format!("#{color:08X}"));
    for w in list(input, "bars") {
        let (height, color) = ui::bar(window(w));
        print_object([("height", num(height)), ("color", argb(color))]);
    }
    for call in list(input, "dots") {
        let sessions = sessions(call.get("sessions").unwrap().unwrap());
        let focus = string(call, "focus").unwrap();
        let dots = ui::dots(&sessions, focus, string(call, "hover"));
        let dot = |dot: &ui::Dot| {
            object([
                ("id", quote(&dot.id)),
                ("color", argb(dot.color)),
                ("size", num(dot.size)),
                ("ring", u8::from(dot.ring).to_string()),
            ])
        };
        let more = (dots.hidden > 0).then(|| format!("+{}", dots.hidden));
        print_object([
            ("visible", (!dots.dots.is_empty()).to_string()),
            ("pulsing", dots.pulsing.to_string()),
            ("dots", array(dots.dots.iter().map(dot))),
            ("more", quoted(more.as_deref())),
        ]);
    }
    for call in list(input, "toasts") {
        let event = Event {
            kind: kind(call),
            session: session(call.get("session").unwrap().unwrap()),
        };
        let name = string(call, "name").unwrap();
        let text = format!("{name}: {}", ui::toast_detail(&event));
        print_object([("text", quote(&text))]);
    }
}
