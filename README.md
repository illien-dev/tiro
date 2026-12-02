# Tiro

Dictado local para el escritorio. Pulsa un atajo, habla y el texto aparece en la aplicación en la que estabas escribiendo: corregido, sin muletillas y, si quieres, con formato. Todo corre en tu equipo, sin nube y sin cuentas.

- **Texto en vivo** mientras hablas (Nemotron 3.5 ASR Streaming 0.6B).
- **Pasada final** por tramos de 20 s como máximo, mientras hablas: al terminar solo falta el último (Parakeet Ultra).
- **Pulido opcional** con un modelo local (Gemma 4 E4B): quita muletillas, repeticiones y rectificaciones, y corrige palabras mal oídas. Tiene tres modos: sin pulir, limpio y con formato (listas y párrafos).
- **Máxima calidad, con GPU dedicada** (opcional, 8,5 GB más): Cohere Transcribe y Gemma 4 12B oyen y pulen mejor. Tiro solo lo ofrece si detecta una GPU dedicada; los modelos rápidos quedan de reserva.
- **Revisión antes de insertar** (desactivable en Ajustes para insertar directamente): Ctrl+Enter inserta, Esc descarta. Todo queda en el historial, también lo descartado.
- CPU por defecto. Si hay GPU, la usa: Vulkan con tarjeta dedicada en Windows, Metal en Apple Silicon.

## Uso

| | Windows | macOS |
|---|---|---|
| Dictar / terminar | `Ctrl+Alt+Espacio` | `⌃⌥⌘Espacio` |
| Terminar (también el botón ■ junto a las barras; al pasar el ratón muestra las teclas) | `Esc` | `Esc` |
| Insertar el texto revisado | `Ctrl+Enter` | `⌘↩` |
| Descartar el texto revisado (queda en el historial) | `Esc` | `Esc` |
| Dictar sin pulido | `Ctrl+Alt+Shift+Espacio` | `⌃⌥⌘⇧Espacio` |
| Pegar otra vez el último dictado | `Ctrl+Alt+Shift+V` | `⌃⌥⌘V` |
| Cambiar por voz el texto seleccionado | `Ctrl+Alt+Shift+E` | `⌃⌥⌘E` |

El atajo se cambia en **Ajustes**. En **Inicio** hay una zona de prueba que dicta igual que el atajo, pero sin insertar nada.

En Windows el atajo también sirve manteniéndolo pulsado: hablas y, al soltarlo, el dictado termina. En **Ajustes** puedes hacer que termine solo tras unos segundos de silencio, que pulse Enter después de insertar y con qué teclas pega (algunas terminales piden `Ctrl+Shift+V`).

En **Vocabulario** van tus palabras y tus textos guardados:

- **Diccionario:** una palabra por línea. Si Tiro la oye de otra forma, escríbela después de `=` y se corregirá siempre: `Claude=clawed|cloud`.
- **Textos guardados:** `mi correo => ana@ejemplo.com`. Di solo «mi correo» y Tiro escribe el texto.
- **Teclas dichas:** «pulsa enter» al final de un dictado lo envía; «fin del dictado» lo termina; «punto y aparte» abre un párrafo; un dictado que solo dice «deshaz eso», «selecciona todo» o «pulsa tab» pulsa esa tecla.

**Cambiar un texto por voz.** Con el texto en revisión, pulsa otra vez el atajo y di el cambio: «cambia martes por jueves», «hazlo más corto», «ponlo más formal». El texto anterior queda a un clic. Para un texto ya escrito en otra aplicación, selecciónalo y pulsa `Ctrl+Alt+Shift+E`. Los cambios libres necesitan el modelo de pulido.

**Tema.** Claro, oscuro o el del sistema, en Ajustes. El indicador flotante lleva el contrario, para verse sobre cualquier fondo.

**Por aplicación.** En Ajustes, una línea por programa cambia cómo se dicta en él: `Code: sin pulir, enter`.

Si el texto de un dictado no se pudo generar, su audio queda en el historial con un botón **Reintentar**.

`tiro --toggle`, `tiro --cancel`, `tiro --paste-last` y `tiro --edit` manejan la app en marcha desde un pedal, un botón del ratón o un script.

La primera vez, Tiro pregunta en ocho pasos por el idioma de la interfaz (español o inglés), el micrófono, el atajo y qué hacer con el texto, y descarga los modelos: unos 1,3 GB para la voz y 5 GB para el pulido, que es opcional. Si el equipo tiene una GPU dedicada con 12 GB de memoria o más, ofrece además un nivel de máxima calidad (8,5 GB más); sin ella no lo ofrece. La interfaz está en español o en inglés; al dictar, Tiro reconoce los 33 idiomas que declaran sus modelos, sin elegir ninguno (su calidad se midió en español e inglés). Se puede repetir desde **Ajustes → Sistema**, y los modelos se gestionan después en **Modelos**. En equipos sin GPU dedicada, el pulido guarda además en disco las instrucciones que ya leyó (unos 100 MB por tipo de texto), para no releerlas en cada arranque. Se guardan en `%LOCALAPPDATA%\Tiro\models` (Windows) o en `~/Library/Application Support/Tiro/models` (macOS).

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
