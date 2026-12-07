# Agent Guide

This guide applies to automated and human contributors working in the public
Revia repository.

## Source Of Truth

- The public repository is authoritative for its source, specifications,
  conformance tests, and release records.
- Do not depend on private repositories, unpublished files, hidden review
  state, or local absolute paths.
- Treat files under `test/fixtures/` and checked-in experiment inputs as
  public test data; do not add real user data or credentials.

## Development Workflow

1. Read `README.md`, `CONTRIBUTING.md`, and the specification relevant to the
   change.
2. State the smallest counterexample the change addresses and its acceptance
   test.
3. Add or update a focused test before changing behavior.
4. Run the focused test, then `npm test` for shared Node behavior.
5. For Rust changes, run `npm run native:record-inputs -- --rebuild`, then
   `cargo build --workspace --release --offline` (the release-evidence test
   executes `native/target/release/revia`), then `npm run native:record-inputs`
   to finalize the pre-build snapshot, then `cargo test --workspace --offline`,
   `cargo fmt --all -- --check`, and
   `cargo clippy --workspace --offline --all-targets -- -D warnings`. The
   record is what the staleness guards read to tell a binary that answers for
   the sources from one that cannot: a release binary without
   `native/target/release/revia.build-inputs` is reported `stale` with reason
   `build-input-unrecorded` rather than assumed current.
6. Run `git diff --check`, `npm run source:manifest`, and the secret/privacy
   scan before submitting. The source-import gate refuses an allowlist or
   manifest that opens with a UTF-8 byte-order mark, reporting
   `byte-order-mark-not-allowed` in `--check`, `--write` and `--refresh` alike,
   so restore the file from Git instead of stripping the bytes by hand. The
   gate also tells a path listed in the allowlist that is not in the tree
   (`source-import-file-missing`) from one that is there but is a directory or
   a symbolic link (`source-import-file-invalid`); run `--refresh` for the
   first, and put the file back for the second. A path the selection publishes
   itself is a third case: when one is gone the gate reports
   `source-import-explicit-path-missing`, because the tree lost a file the build
   must publish rather than the list going stale, and no refresh can bring it
   back. A published path whose directory cannot be entered is neither: the
   file is there and no list edit describes it, so every mode reports
   `source-import-explicit-path-unreadable`, which is a permission to fix
   rather than a file to restore. A source root the selection walks is not
   listed anywhere, so a tree
   that lost one has no stale entry to find: the gate reports
   `source-import-source-root-missing`, and only restoring the directory fixes
   it. The manifest is compared rather than parsed, so a missing one is not
   drift — there are no bytes to disagree — and the gate says
   `source-import-manifest-missing`; `--refresh` writes it, while a manifest
   that is present and differs is still `source-import-manifest-drift`. A path
   that holds a directory where the manifest belongs is neither: it cannot be
   read, and no refresh makes a manifest out of a directory, so `--check`
   reports `source-import-manifest-unreadable`. The
   allowlist reads the same way: a tree without one is
   `source-import-allowlist-missing` in `--check` and `--write`, while
   `--refresh` writes it, so an absent list is the state that mode exists to
   fix rather than a fault; a path that holds a directory where the list
   belongs is a fault, and since nothing can be read from it there is no
   content to name, so the two modes that only read report
   `source-import-allowlist-unreadable` rather than the unnamed failure. The
   modes that write the manifest say
   `source-import-manifest-unwritable` when the write cannot land — a
   directory on the path is the case that used to report the unnamed failure
   — while `--check` still reports drift or absence, because it never writes.
   The allowlist follows: `--refresh` is the only mode that writes it, so the
   same directory is `source-import-allowlist-unwritable` there, and the two
   answers are a fact about the mode rather than two names for one fault:
   `--refresh` replaces what the path holds, so it reaches the write and names
   the write, while the reading modes never reach one. A list the process may
   not read is the other cause, and that refusal is the same in every mode,
   because `--refresh` reads the list before replacing it rather than writing
   over a file it never looked at: it reports
   `source-import-allowlist-unreadable` instead of the unnamed failure, and
   only a file-system error is mapped there, because the marked-list refusal
   has no code and must still reach the operator as
   `byte-order-mark-not-allowed`, which a marked list is refused with before
   the write rather than repaired by the refresh that would erase it. A symbolic
   link at the manifest path is neither of those: the write would land on
   whatever it points at and still report the bytes it computed, and reading
   follows the link too, so a dangling one would look exactly like an absent
   manifest — every mode reports `source-import-manifest-symlink`. The
   allowlist is checked the same way and for the same reason, reported as
   `source-import-allowlist-symlink` before any mode reads or rewrites it.
   A directory inside a walked root that the process is not allowed to enter
   stopped the walk with an error whose message carried a path, so the unnamed
   failure reached the operator: it is now
   `source-import-directory-unreadable`, and it is the same name in every mode
   because every mode walks. A root that is gone keeps
   `source-import-source-root-missing`, so a directory to restore and a
   permission to fix stay apart.
   A writing mode that repaired the tree and one that found nothing to do leave
   the same bytes and the same exit code, so every mode's receipt carries
   `allowlist_transition` and `manifest_transition`, each `created`, `replaced`
   or `unchanged`, in one vocabulary: `--check` writes nothing and reports the
   state it read as `unchanged`, because that is what it found, and
   `--refresh` names a list it had to make out of nothing as `created` rather
   than `replaced`: nothing was there to compare with. A manifest that
   already holds the bytes `--write` computed is left alone rather than
   rewritten, so `unchanged` describes the file and not just the bytes it would
   have held. The list is left alone the same way and for the same reason: a
   `--refresh` that found the order it would have written does not write it,
   so on both files the word means this mode declined to touch a correct file
   rather than rewrote it with identical bytes, and a correct list that cannot
   be written is not turned into a refusal about a list that needed no repair.
   `reordered` is the other side of that line and still writes, because it is
   the news that the order was repaired rather than found correct, and only a
   path in another place is that news: a list that was reformatted without
   moving a path publishes exactly what the refresh renders, so it is
   `replaced` and the name does not describe the wrapper. A repair
   that only reordered the list publishes exactly the same
   files as before, and `replaced` described it the same way as a list that
   gained or lost a path, so `--refresh` names it `reordered`: the reading
   modes refuse that list as `source-import-allowlist-order-invalid`, and the
   mode that fixes it says what it fixed.
   A refusal is a claim the mode could not make good, not the absence of a
   decision: the transition is computed before the write that fails, so a
   `--refresh` that cannot land the list it had to repair reports the
   transition it reached on stdout, as
   `revia.source-import-refusal@1.0.0` carrying `allowlist_transition` and the
   name it refused with in `reason`, alongside the non-zero exit and the same
   name on stderr. The document is smaller than a success receipt on purpose:
   the manifest digest describes bytes a failed write never published, so
   printing it would claim a tree state that does not exist. A refusal that
   never reached a decision prints nothing, because a fabricated `unchanged`
   would be indistinguishable from a mode that looked and agreed.
   A refresh writes two files, and it writes neither unless both can take the
   bytes: the list used to be written before the manifest was asked about, so a
   read-only manifest exited non-zero with the repair it refused already on
   disk, and the refusal described a tree it had moved. Both targets are now
   asked before either is written, with the mode bits alone and no open that
   would truncate, so a refusal still describes the tree it read and the list it
   would have written is still the list it read. The receipt names the
   transition the mode reached rather than the write that failed, because that
   decision does not depend on the answer: a list that needed its order
   repaired is `reordered` whether or not the bytes were allowed to land.
   Every mode walks the source roots, not only the one that writes the list,
   because the walk is the only thing that sees an object that is not a file
   and not a directory: a pipe, a socket or a device standing inside a root
   was refused by `--refresh` alone, so `--check` called that tree clean and
   `--write` left it as it was. Every mode now reports
   `source-import-entry-invalid` for it, and `--refresh` publishes the files
   the same walk names rather than walking a second time.
   A pipe, a socket or a device is not a list or a manifest at all, and every
   mode opens both: the gate would stop with no answer rather than a name, so
   the kind is refused before the open and reports
   `source-import-allowlist-invalid-kind` or
   `source-import-manifest-invalid-kind`. A directory keeps its own names there,
   so this refusal never renames a fault those modes already describe.
   A published path that changed kind is neither missing nor unreadable: it is
   there and it cannot be entered or read wrongly, so no permission and no
   refresh brings back the file or the directory the list means, and the gate
   reports `source-import-explicit-path-invalid`.
   A root the tree holds a file at instead of a directory has nothing to
   enter, so no permission fixes it: it is removed and replaced, not chmodded,
   and it reports `source-import-source-root-invalid` rather than the refusal
   above.
   A root that is itself a symbolic link is neither: the walk is entered before
   anything looks at the root, so it published whatever the link pointed at
   instead of the tree. It is `source-import-symlink`, the name every other
   link in the tree already reports, and the root is asked about before the
   walk so absent and file roots keep their own names.
   A listed path the process is not allowed to look at is neither of those: it
   is there, it is a file, and the directory holding it cannot be entered, so
   every mode reports `source-import-file-unreadable` rather than the unnamed
   failure the raw error became. A path removed between the check and the read
   is still `source-import-file-missing`, so the two repairs stay apart.
   A list that is present but cannot be parsed is neither stale nor shaped
   wrongly: it is a file to restore, and the reader says
   `source-import-allowlist-unparseable`. Only the parse is mapped, so a marked
   list keeps `byte-order-mark-not-allowed` and a list of the wrong shape keeps
   `source-import-allowlist-invalid`. A list that names the same path twice is that
   shape fault and not the order fault: the paths it lists can be perfectly
   sorted, so nothing about the order is wrong and the operator told to look
   there would fix nothing. `--refresh` never parses the list it
   replaces, so it still repairs this one.
   A list that omits a path the walk publishes is stale, and `--check` could
   not see it by comparing the manifest, because the manifest is built from the
   list: that tree was called clean. The walk is already there for the object
   check, so `--check` now compares the published set with the named one and
   reports `source-import-allowlist-stale`; `--refresh` is the repair for it, so
   that mode is the one that must not refuse its own input, and `--write` writes
   the manifest for the list it read rather than reporting on the tree. The
   reverse is not stale: a listed path the tree lost reports
   `source-import-file-missing`, because the file is what has to come back and
   no list edit describes it.
   The selection module is not one of those paths: it is the tracked file that
   reads and renders the list, so a tree without it cannot check anything, and
   no refresh brings a module back. Every mode reports
   `source-import-selection-missing`. A module that is there and will not
   parse is a different repair, because Git has nothing to restore from and
   the source is what has to change: it reports
   `source-import-selection-invalid`, and it used to report the unnamed
   failure because the loader's own `SyntaxError` carries neither the code
   vocabulary nor the file it came from. A module the process may not open is
   neither, and a syntax fix does not help it, so it reports
   `source-import-selection-unreadable`, which is mode bits to change.
   A directory where the module belongs is none of the three, because it is
   not a module at all: the loader refuses it with
   `ERR_UNSUPPORTED_DIR_IMPORT` before it parses anything, so no name for a
   missing, closed or broken file describes it and no one of those repairs
   applies. It reports `source-import-selection-invalid-kind`, the same word
   the gate already uses for a list or a manifest that is a pipe, a socket or
   a device, because the fault is the kind of object rather than its bytes.
   Everything above is a name the gate publishes, and it keeps
   `source-import-failed` for what is not: an error it did not classify
   reaches the operator as that word and nothing else, which is what keeps a
   path out of the refusal. The fallback used to take any lowercase word, so
   a throw that happened to be one — `eperm`, `timeout` — arrived looking
   like a code this guide documents, and it now keeps the fallback unless it
   is in the gate's own vocabulary.
   The mode decides whether the tree is written, so it is the one argument
   that may not be guessed: the gate names exactly one, and a command line
   carrying two is refused with the usage line rather than resolved by
   position. It read the first and ignored the rest, so `--refresh --check`
   rewrote the list while the operator read the word that says nothing moves.
   `--refresh` rewrites the allowlist one path per line, in the same order
   `--check` reads it, so the diff of a refresh shows the files that
   changed and nothing else; do not reformat the list by hand.
   The gate reads bytes, never the commit, so it cannot tell a file it is
   about to pin apart from what the commit holds there: `--refresh` snapshots
   the worktree, and a tree whose contents drifted while Git's stat cache still
   called it clean is written into the manifest as it stands. The comparison
   against the commit is therefore a test, not a mode:
   `test/public-source-transition.test.js` asks `git ls-tree -r HEAD` and
   `git hash-object` for the same paths the manifest names, and skips a path
   `git status` reports pending, because an uncommitted refresh is ahead of the
   commit on purpose. That comparison covers the worktree; the same test also
   walks the history, because a commit holding both the drifted file and the
   manifest that absorbed it is self-consistent and only a read of the commit
   diff catches it. It reads every commit's own manifest with
   `git cat-file --batch` and compares the post-image blob of each published
   path with the pin that commit carried, over the whole history rather than a
   window. The walk needs history, so the Node job checks the repository out
   with `fetch-depth: 0`, and a shallow clone skips the case with that reason
   instead of reporting a green it never measured; the flag and the test that
   reads it are asserted as a pair, since history nobody reads and a test that
   skips in the lane that runs it are both green for no reason. The thirteen
   disagreements the walk found are pinned in the test oldest-first and
   asserted in both directions, so repairing one and adding one each fail it.
   Do not repair a drift with `git checkout -- <path>`: it skips a path its stat
   cache believes is up to date and leaves the drift in place. Write the blob
   out — `git cat-file blob HEAD:<path> > <path>` — and then `--refresh`, since
   the manifest may already pin bytes the commit does not hold. Cargo's
   fingerprint trusts the same timestamps, so a restored source file can be
   skipped by the build until something touches it.
   `docs/work-packages/availability.md` is the acceptance record, and it holds
   one copy of the plan followed by one entry per work package, newest first; a
   second copy of either is a bad splice rather than a second record, so
   `test/work-package-log-single-plan.test.js` refuses a repeated plan heading, a
   repeated number, and a title glued onto the middle of a line.

## Public Claims

Describe the exact implementation slice and tested targets. Keep `measured`,
`verified-only`, `pending`, and `fault-observed` distinct. Do not infer
production readiness, complete A2A/MCP support, cross-platform equivalence, or
Stable V1.0 from a bounded fixture or successful build.

## Data And Security

- Do not commit personal contact details, credentials, private messages,
  local absolute paths, internal coordination, or private infrastructure
  configuration.
- Do not put tokens or signing keys in fixtures or test output.
- Use the repository's private vulnerability reporting channel for
  security-sensitive findings.
- Keep generated archives, build output, and temporary probes out of Git.
