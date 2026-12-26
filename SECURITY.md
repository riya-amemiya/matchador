# Security Policy

## Supported versions

The latest version of `matchador` on crates.io receives security updates.

## Reporting a vulnerability

Do not open a public GitHub issue for a security problem.

Report it through GitHub private vulnerability reporting:

https://github.com/riya-amemiya/matchador/security/advisories/new

If that form is unavailable, email riya-amemiya+github@tokidux.com.

Include a description of the issue, steps to reproduce, affected versions, and
a proof of concept when you have one.

Please wait for a maintainer response before any public disclosure.

## What to report

Report defects in this crate, including a panic or a stack overflow on a
pattern or a haystack, a single search whose time grows faster than the
haystack, a compiled pattern or a cache that passes its limit, and a match that
is missing or wrong, because other code filters input with patterns.

`find_iter` runs one search after another, so its whole time can grow with the
square of the haystack, as in the `regex` crate. That growth is not a
vulnerability.
