# Tiro

Dictado local para el escritorio. Pulsa un atajo, habla y el texto aparece en la aplicación en la que estabas escribiendo: corregido, sin muletillas y, si quieres, con formato. Todo corre en tu equipo, sin nube y sin cuentas.

- **Texto en vivo** mientras hablas (Nemotron 3.5 ASR Streaming 0.6B).
- **Pasada final** al terminar, sobre el audio completo (Parakeet TDT 0.6B v3).
- **Pulido opcional** con un modelo local (Gemma 4 E4B): quita muletillas, repeticiones y rectificaciones, y corrige palabras mal oídas. Tiene tres modos: sin pulir, limpio y con formato (listas y párrafos).
- **Revisión antes de insertar** (desactivable en Ajustes para insertar directamente): Ctrl+Enter inserta, Esc descarta. Todo queda en el historial, también lo descartado.
- CPU por defecto. Si hay GPU, la usa: Vulkan con tarjeta dedicada en Windows, Metal en Apple Silicon.

## Uso

| | Windows | macOS |
|---|---|---|
| Dictar / terminar | `Ctrl+Alt+Espacio` | `⌃⌥⌘Espacio` |
| Terminar (también el botón ■ junto a las barras; al pasar el ratón muestra las teclas) | `Esc` | `Esc` |
| Insertar el texto revisado | `Ctrl+Enter` | `⌘↩` |
| Descartar el texto revisado (queda en el historial) | `Esc` | `Esc` |

El atajo se cambia en **Ajustes**. En **Inicio** hay una zona de prueba que dicta igual que el atajo, pero sin insertar nada.

La primera vez, Tiro descarga los modelos desde **Modelos**: unos 1,5 GB para la voz y 5 GB para el pulido, que es opcional. Se guardan en `%LOCALAPPDATA%\Tiro\models` (Windows) o en `~/Library/Application Support/Tiro/models` (macOS).

## Compilar

Requisitos: Rust 1.99.0 (fijado en `rust-toolchain.toml`). Para el instalador de Windows, Inno Setup 6.

```powershell
tools\fetch-runtimes.ps1      # transcribe.cpp y llama.cpp, fijados por SHA-256
cargo test --workspace         # el test del cliente necesita antes: cargo build -p tiro-engine --features testing
tools\package.ps1              # target\package\Tiro-<versión>-setup.exe y el zip
```

En macOS, `tools/fetch-runtimes.sh` y `tools/package.sh` generan `Tiro.app`. Están escritos pero todavía no se han ejecutado en un Mac.

## Estructura

- `crates/tiro-engine`: el proceso que escucha el micrófono, transcribe con transcribe.cpp y pule con `llama-server`. Se comunica con la app por stdin/stdout, con un objeto JSON por línea. Se cierra solo tras unos minutos sin uso para liberar la memoria de los modelos.
- `crates/tiro`: la app, hecha en Rust con [NSH](https://nsh.dev). Gestiona la bandeja, el atajo, el widget flotante, la revisión, el dashboard, el historial (`history.jsonl`) y los ajustes (`settings.json`).
- `docs/superpowers/specs` y `docs/superpowers/plans`: el diseño y el plan. `docs/reports`: las pruebas de modelos en las que se basa la elección.

## Licencia

[AGPL-3.0](LICENSE). Las contribuciones se aceptan bajo el [CLA](CLA.md). Los modelos y runtimes de terceros tienen sus propias licencias: ver [NOTICE.md](NOTICE.md).
