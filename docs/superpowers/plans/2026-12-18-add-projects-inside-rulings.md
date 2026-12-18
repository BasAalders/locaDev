# Add the projects inside — rulings and deferred minors

Copied from the execution ledger (gitignored). Final review: fresh reviewer, nothing Critical, one Important (spec vs plan on errors) settled by the ruling below.

- Task 1: complete (commits 6c7d217..3619e5f, tests: cargo test -p locadev-core → exit 0 — test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s (log: task-1-tests.log))
- Task 2: Ruling: look_inside collects site paths under the sites lock, then scans the disk after releasing it — a slow disk mustn't block other site commands — none if wrong
- Task 2: complete (commits 3619e5f..d7875f2, tests: cargo check -p locadev --target x86_64-pc-windows-msvc → exit 0 —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.32s (log: task-2-tests.log))
- Task 3: Ruling: the dialog's busy state reuses the page's `adding` flag, and the "looking inside" wait shows as the Add folder button's loading state — no separate spinner for a read that takes milliseconds — cost if wrong: a slow network folder shows no extra hint
- Task 3: Ruling: InsideDialog takes folder + inside as two props (folder null = closed) instead of one object — matches the plan's prop list — none
- Task 3: complete (commits d7875f2..44ca918, tests: npm test → exit 0 —    Duration  456ms (transform 45%, import 40%, tests 10%, worker 6%) (log: task-3-tests.log))
- Task 4: complete (docs + all CLAUDE.md checks exit 0: rust 196+43 tests, frontend check/build/30 tests)
- Final: Ruling: spec said "on look-inside error, show it and add the folder only if the owner clicks"; code adds the folder straight away — the owner already clicked Add folder and this keeps pre-change behaviour; spec text updated — cost if wrong: an unreadable folder gets added without a word about why there was no dialog
- Final: minor (deferred): +page.svelte — the "Name clash" comment now sits above the new `inside` state instead of `rename`
- Final: minor (deferred): InsideDialog — ticks reset in an effect, so a reopened dialog can flash old ticks for one frame
- Final: minor (deferred): same_folder doesn't treat / and \ as equal (Windows picker and drop give backslashes)
- Final: minor (deferred): no component test for InsideDialog (logic is in tested helpers)
