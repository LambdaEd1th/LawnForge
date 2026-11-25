# Crate layout

The workspace keeps crate roles explicit:

- `formats/` contains reusable public format libraries. These crates may be
  maintained as independent Git submodules and must not depend on Toolkit UI or
  runtime crates.
- `runtime/` contains private application support code: editor cores, renderers,
  native integration, and Web Workers. Group related crates under the format or
  feature name. `runtime/toolkit-handoff/` defines the shared in-memory file
  payload and routing rules with only the Rust standard library.
- `tools/` contains shared document models and processing services for each
  Toolkit workspace. Tool crates may depend on public format libraries and
  private runtime crates.

Native Shell views and application logging live in the app, under
`apps/toolkit-nsh/src/ui/` and `apps/toolkit-nsh/src/app_logs.rs`, respectively.

Declare dependency versions for the app, runtime, and tools in the root
`[workspace.dependencies]` table. Member manifests inherit those dependencies
and select any extra features they need. The independent format submodules keep
their own dependency declarations so they can also build outside Toolkit.

New reusable libraries belong in `formats/<crate-name>`. New application-only
workers or helper crates belong in `runtime/<feature>/`; tool-specific document
state and services belong in `tools/<feature>-tool`.

The intended dependency direction is:

```text
formats -> runtime -> tools -> toolkit-nsh
    \----------------> tools
           runtime ----------> toolkit-nsh
```
