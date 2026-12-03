# Building Tiro

How to build, test and package Tiro from its source, and what each part of the repository does.

## Build

You need Rust 1.99.0 (pinned in `rust-toolchain.toml`). The Windows installer also needs Inno Setup 6.

```powershell
tools\fetch-runtimes.ps1      # transcribe.cpp and llama.cpp, pinned by SHA-256
cargo test --workspace         # the client's test needs first: cargo build -p tiro-engine --features testing
tools\package.ps1              # target\package\Tiro-<version>-setup.exe and the zip
sh tools/package.sh            # on a Mac: target/package/Tiro-<version>-macos.dmg and the zip
```

The engine has tests of its own:

```powershell
cargo test -p tiro-engine --features testing
```

On macOS, `tools/fetch-runtimes.sh` and `tools/package.sh` make `Tiro.app`. GitHub builds and packs it on its macOS runners.

## The Windows installer

The installer's windows are Tiro's own, not the system's dialogs. `tools/package.ps1` first makes `Tiro-<version>-inno.exe` with Inno Setup (`tools/tiro.iss`), then builds `Tiro.exe` again with that file inside it (`TIRO_SETUP_PAYLOAD`, read by `crates/tiro/build.rs`): that build is `Tiro-<version>-setup.exe`. It asks for the language, the license, the folder and the options (`crates/tiro/src/ui/installer.rs`), and runs Inno Setup out of sight with them (`crates/tiro/src/installer.rs`). Run with `/SILENT` or `/VERYSILENT`, as an update does, it shows nothing and hands its arguments to Inno Setup.

The installed apps' entry of Tiro runs `Tiro.exe --uninstall`: a copy of Tiro in the temporary folder asks, closes Tiro and runs Inno Setup's uninstaller out of sight. A build without the payload, such as `cargo run`, is Tiro and nothing else.

## The macOS signature

macOS ties the permissions it grants an app (microphone, accessibility) to the app's signature. An ad hoc signature is the hash of one build, so every new build would be asked for them again. `tools/package.sh` therefore signs `Tiro.app` with the project's own certificate, the same for every release: the requirement macOS stores becomes `identifier "dev.tiro.app" and certificate leaf = H"…"`, which every release meets.

- The certificate is self-signed (`CN=Tiro Code Signing`, valid until November 2046). It is not Apple's: Gatekeeper still warns the first time the app is opened, which only a Developer ID and notarization remove.
- Its `.p12` in base64 and its password are the repository secrets `MACOS_SIGN_P12` and `MACOS_SIGN_PASSWORD`. Secrets cannot be read back: the maintainer keeps a copy of both outside the repository.
- Without the secrets (a pull request from a fork, a build on your Mac) the app is signed ad hoc and works the same, except that its permissions do not carry over to another build.
- The build fails when the app is not signed with the certificate whose SHA-1 is in `tools/package.sh`. A new certificate means a new hash there, and every owner granting the permissions once more.
- Someone who installed a version signed ad hoc (0.1.x, 0.2.x) grants them once more at the first version signed this way. If macOS keeps the old entry, `tccutil reset Accessibility dev.tiro.app` and `tccutil reset Microphone dev.tiro.app` clear it.

Made with:

```
openssl req -x509 -newkey rsa:2048 -nodes -keyout key.pem -out cert.pem -days 7300 \
  -subj "/CN=Tiro Code Signing" -addext "keyUsage=critical,digitalSignature" \
  -addext "extendedKeyUsage=critical,codeSigning" -addext "basicConstraints=critical,CA:false"
openssl pkcs12 -export -inkey key.pem -in cert.pem -out tiro-signing.p12 -name "Tiro Code Signing" \
  -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1
openssl x509 -in cert.pem -outform DER | sha1sum      # the hash in tools/package.sh
base64 -w0 tiro-signing.p12 | gh secret set MACOS_SIGN_P12
```

The old algorithms of the `.p12` are on purpose: the `security` tool of macOS does not read the ones OpenSSL 3 uses by default.

## The Windows signature

Antivirus programs such as Kaspersky ask the owner, each time `tiro-engine.exe` opens the microphone, whether to allow a program nobody signed. SmartScreen warns about it too. `tools/sign.ps1` therefore signs `Tiro.exe`, `tiro-engine.exe`, the installer and its uninstaller with Azure Artifact Signing (formerly Trusted Signing): they name a publisher Microsoft has verified, which SmartScreen and antivirus programs trust more than an unsigned file.

- `tools/package.ps1` signs when `WINDOWS_SIGN_ACCOUNT` is set; Inno Setup signs the installer through the `tiro` sign tool it defines (`ISCC /S`). Without the secrets (a pull request from a fork, a build on your PC) nothing is signed and the app works the same.
- The repository secrets: `WINDOWS_SIGN_ENDPOINT` (the account's regional endpoint, e.g. `https://eus.codesigning.azure.net`), `WINDOWS_SIGN_ACCOUNT` (the Artifact Signing account), `WINDOWS_SIGN_PROFILE` (its certificate profile), and `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET` of an app registration with the role *Artifact Signing Certificate Profile Signer* on that account.
- `tools/sign.ps1` downloads pinned versions of SignTool and the signing library with `nuget` into `target\sign-tools`, and .NET 10, which the library runs on, when the machine lacks it.
- The client secret expires and nothing warns before it does: renew it in the app registration and set `AZURE_CLIENT_SECRET` again before its date, or the Windows build of the next release fails.

## Structure

- `crates/tiro-engine`: the process that listens to the microphone, transcribes with transcribe.cpp and cleans up with `llama-server`. It talks to the app over stdin and stdout, one JSON object per line, and closes itself after a few minutes without use to free the memory of the models.
- `crates/tiro`: the app, written in Rust with [NSH](https://nsh.dev). It runs the tray, the shortcut, the floating indicator, the review, the dashboard, the history (`history.jsonl`) and the settings (`settings.json`).
- `docs/superpowers/specs` and `docs/superpowers/plans`: the design and the plans.
- `docs/reports`: the model tests the choices rest on.

## Driving the app from outside

`tiro --toggle`, `tiro --cancel`, `tiro --paste-last` and `tiro --edit` drive the running app from a pedal, a mouse button or a script.
