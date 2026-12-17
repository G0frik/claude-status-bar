# Oracle

`oracle.exe <command>` reads a JSON fixture from standard input and prints one JSON line per result
of the widget's original C# code. The source files are linked from `src/`, unchanged.

- `Environment.cs` gives those files a throwaway user profile in `%TEMP%\csb-oracle`, and refuses the
  real one. `{dir}` in a fixture is that folder.
- `ui` runs `../oracle-wpf`, which calls private helpers of the WPF classes by reflection.
- `cases.mjs` writes the fixtures.

Build: `dotnet build rust/oracle -c Release -o rust/oracle/bin/out` and the same for `oracle-wpf`.

Record: `node rust/oracle/cases.mjs > inputs.jsonl`, then
`rust-anything app record . --no-traps --name oracle --inputs inputs.jsonl -- rust/oracle/bin/out/oracle.exe`.
The `ui-describe-*` cases hold this machine's time zone and .NET's culture data.

Replay on the port: `cargo build --release` in `rust/app`, then
`rust-anything app replay . --build rust/app/target/release/oracle.exe`.

Compare both on random fixtures: `node rust/oracle/fuzz.mjs [rounds] [seed]`. "Refused" fixtures are
ones the oracle itself can't print, such as an infinite number.
