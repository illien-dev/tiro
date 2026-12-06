# Codecs Tiro leaves out

NSH 0.7.1 links a WebP codec and a Brotli decompressor (for WOFF2 fonts) into every app,
with no feature to leave them out. Tiro shows no WebP image and loads no WOFF2 font, so
`[patch.crates-io]` in the workspace's `Cargo.toml` puts these two crates in their place.
Each has the part of the real crate's API that `image` and `wuff` call, and answers that the
format is not supported. NSH's own crates are the published ones, untouched.

When NSH is updated:

- If `image` or `wuff` asks for a newer major version, Cargo says the patch is unused and
  links the real crate: nothing breaks, the app is larger. Raise the version here.
- If one of them calls something these do not have, the build fails naming it: add it, or
  remove the `[patch.crates-io]` entry.
- If NSH gains features for these codecs, remove this folder and turn the features off.

Measured on `tiro.exe` (Windows, release, 2026-12-05): 7,362,560 bytes with the real crates,
6,871,040 with these.
