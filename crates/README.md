# Crate layout

The workspace keeps crate roles explicit:

- `formats/` contains reusable public format libraries. These crates may be
  maintained as independent Git submodules and must not depend on Toolkit UI or
  runtime crates.
- `runtime/` contains private application support code: editor cores, renderers,
  native integration, and Web Workers. Group related crates under the format or
  feature name.
- `tools/` contains shared document models and processing services for each
  Toolkit workspace. Tool crates may depend on public format libraries, runtime
  crates, and `toolkit-ui`.
- `ui/` contains shared application logs and data for opening files across tools.
  Native Shell views are in `apps/toolkit-nsh/src/`.

New reusable libraries belong in `formats/<crate-name>`. New application-only
workers or helper crates belong in `runtime/<feature>/`; tool-specific document
state and services belong in `tools/<feature>-tool`.

The intended dependency direction is:

```text
formats -> runtime -> tools -> toolkit-nsh
    \----------------> tools
ui -----------------> tools
```
