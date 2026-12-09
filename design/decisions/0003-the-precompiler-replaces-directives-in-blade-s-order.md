# 0003: The precompiler replaces directives in Blade's order

- **Status:** accepted
- **Date:** 2026-12-09

## Context

Laravel 13 compiles statements in two steps. `preg_match_all` finds every directive with the ASCII
word boundary, so an `@` after a letter, digit or underscore is text; then each directive found is
replaced at the first occurrence of its spelling after the previous replacement, wherever that is.
A spelling that follows a letter can therefore stand in for a directive found later:

```blade
x@haserror('email') @haserror('email') y @endhaserror
```

PHP replaces the first `@haserror('email')`, the one after `x`, and prints the second as text. The
engine emulates this for the directives it knows. Four forms of this package are rewritten by a
precompiler before the engine lexes the template (the inline echo, the `@mix` tag, `@pushonce`'s key
and `@haserror`), so for them the precompiler has to do it.

The engine reads the expression of an echo and the arguments of a directive as one token, and never
as a directive. PHP differs: it finds and replaces a directive inside an echo's string, which breaks
the template.

## Decision

1. The precompiler finds every directive as Blade does and walks them in order, keeping the position
   after the previous replacement.
2. A directive of this package is replaced at the first occurrence of its spelling at or after that
   position, never inside an echo's expression or another directive's arguments.
3. When that place follows a letter, where the engine would read the directive as text, an empty
   echo (`{{ '' }}`) is written in front of it: the engine accepts an echo anywhere and prints it as
   nothing. The directive that was found gets a second `@`, so the engine prints it as text, as PHP
   leaves it.
4. The blanks after a directive without arguments stay in the template, as PHP keeps them.
5. Arguments are kept as written, so the template keeps its lines and diagnostics keep their
   positions. `@pushonce` is the exception: PHP's `trim()` and its `list()` reshape the argument
   into a stack and a key, so the blanks around it and the text after the group go. The rewrite
   refuses an argument with a quote, a backslash or a NUL byte, so the marker of a masked region
   inside one is never dropped.

## Consequences

- The `haserror-spelling-after-a-letter` and `istrue-inline-spelling-after-a-letter` cases compare
  this with PHP's own output.
- A directive inside an echo or another directive's arguments is never rewritten, where PHP would
  replace it and fail.
- The `precompile` fuzz target checks that a rewrite never changes the number of lines, except
  for `@pushonce` and `@haserror`, and never removes the marker of a masked region.
