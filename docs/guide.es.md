# Guía de Tiro

Todo lo que Tiro hace una vez instalado: los atajos, los ajustes, tus palabras y dónde guarda sus archivos. In English: [guide.md](guide.md).

## Atajos

| | Windows | macOS |
|---|---|---|
| Dictar / terminar | `Ctrl+Alt+Espacio` | `⌃⌥⌘Espacio` |
| Terminar (también el botón ■ junto a las barras; al pasar el ratón muestra las teclas) | `Esc` | `Esc` |
| Insertar el texto revisado | `Ctrl+Enter` | `⌘↩` |
| Descartar el texto revisado (queda en el historial) | `Esc` | `Esc` |
| Dictar sin limpieza | `Ctrl+Alt+Shift+Espacio` | `⌃⌥⌘⇧Espacio` |
| Pegar otra vez el último dictado | `Ctrl+Alt+Shift+V` | `⌃⌥⌘V` |
| Cambiar por voz el texto seleccionado | `Ctrl+Alt+Shift+E` | `⌃⌥⌘E` |

El atajo se cambia en **Ajustes**. En **Inicio** hay una zona de prueba que dicta igual que el atajo, pero sin insertar nada.

En Windows el atajo también sirve manteniéndolo pulsado: hablas y, al soltarlo, el dictado termina. En **Ajustes** puedes hacer que termine solo tras unos segundos de silencio, que pulse Enter después de insertar y con qué teclas pega (algunas terminales piden `Ctrl+Shift+V`).

## Limpieza

Tres modos: tal como se dijo, limpio y con formato (listas y párrafos). La limpieza quita muletillas, repeticiones y cambios de idea, y corrige palabras mal oídas. Necesita el modelo de limpieza, que es una descarga opcional.

## Revisión

Por defecto el texto te espera: `Ctrl+Enter` lo inserta y `Esc` lo descarta. Desactiva la revisión en Ajustes para que el texto se inserte al momento. Todo queda en el historial, también lo descartado. Si el texto de un dictado no se pudo generar, su audio queda en el historial con un botón **Reintentar**.

## Tus palabras

En **Vocabulario**:

- **Diccionario:** una palabra por línea. Si Tiro la oye de otra forma, escríbela después de `=` y se corregirá siempre: `Claude=clawed|cloud`.
- **Textos guardados:** `mi correo => ana@ejemplo.com`. Di solo «mi correo» y Tiro escribe el texto.
- **Teclas dichas:** «pulsa enter» al final de un dictado lo envía; «fin del dictado» lo termina; «punto y aparte» abre un párrafo; un dictado que solo dice «deshaz eso», «selecciona todo» o «pulsa tab» pulsa esa tecla.

## Cambiar un texto por voz

Con el texto en revisión, pulsa otra vez el atajo y di el cambio: «cambia martes por jueves», «hazlo más corto», «ponlo más formal». El texto anterior queda a un clic. Para un texto ya escrito en otra aplicación, selecciónalo y pulsa `Ctrl+Alt+Shift+E`. Los cambios libres necesitan el modelo de limpieza.

## Por aplicación

En Ajustes, una línea por programa cambia cómo se dicta en él: `Code: sin pulir, enter`.

Tiro escribe en terminales y en los programas que corren dentro de ellas. Una ventana abierta como administrador no acepta teclas de un programa que no lo es: Tiro te avisa, y en Ajustes hay una opción para iniciar Tiro como administrador.

## Tema

Claro, oscuro o el del sistema, en Ajustes. El indicador flotante lleva el contrario, para verse sobre cualquier fondo.

## Primer arranque y modelos

La primera vez, Tiro pregunta en ocho pasos por el idioma de la interfaz (español o inglés), el micrófono, el atajo y qué hacer con el texto, y descarga los modelos: unos 1,3 GB para la voz y 5 GB para la limpieza, que es opcional. Si el PC tiene una tarjeta gráfica dedicada con 12 GB de memoria o más, o el Mac tiene 24 GB de memoria o más, ofrece además un nivel de máxima calidad (8,5 GB más); si no, no lo ofrece. En un Mac ese nivel corre en el propio chip de Apple, que comparte la memoria del equipo con todo lo demás: por eso pide más.

Al dictar, Tiro reconoce los 33 idiomas que declaran sus modelos, sin elegir ninguno (su calidad se midió en español e inglés). La configuración se puede repetir desde **Ajustes → Sistema**, y los modelos se gestionan después en **Modelos**.

Tiro usa el procesador por defecto. Si hay tarjeta gráfica, la usa: Vulkan con tarjeta dedicada en Windows, Metal en Apple Silicon. En equipos sin tarjeta dedicada, la limpieza guarda además en disco las instrucciones que ya leyó (unos 100 MB por tipo de texto), para no releerlas en cada arranque.

Los modelos se guardan en `%LOCALAPPDATA%\Tiro\models` (Windows) o en `~/Library/Application Support/Tiro/models` (macOS).
