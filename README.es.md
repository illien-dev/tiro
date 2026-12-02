<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/es/hero-dark.svg">
    <img src="assets/es/hero-light.svg" alt="Tiro, dictado por voz para Windows: pulsas Ctrl, Alt y Espacio y hablas, Tiro limpia lo que oyó, y la frase se escribe en el mensaje que estabas redactando" width="100%">
  </picture>
</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

<h1 align="center">Tiro: dictado por voz para Windows, para escribir con la voz</h1>

<p align="center"><b>Escribir con la voz en cualquier aplicación, sin que nada salga de tu PC.</b></p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20y%2011-14161a" alt="Funciona en Windows 10 y 11">
  <img src="https://img.shields.io/github/v/release/illien-dev/tiro?label=versi%C3%B3n&color=6f7d12" alt="Última versión">
  <img src="https://img.shields.io/badge/funciona-sin%20internet-14161a" alt="Funciona sin internet">
  <img src="https://img.shields.io/badge/licencia-AGPL--3.0-6f7d12" alt="Licencia AGPL-3.0">
</p>

<p align="center"><a href="#lo-que-hace-con-lo-que-dices">Antes y después</a> · <a href="#lo-que-obtienes">Lo que obtienes</a> · <a href="#cómo-funciona">Cómo funciona</a> · <a href="#instalar-tiro-en-windows">Instalar</a> · <a href="#cómo-usar-este-programa-para-dictar-por-voz">Primer dictado</a> · <a href="#tiro-el-dictado-de-windows-y-wispr-flow">Comparar</a> · <a href="#preguntas-frecuentes">Preguntas</a></p>

---

**Tiro es un programa para dictar por voz, gratuito y de código abierto.** Es dictado por voz para Windows y voz a texto para PC sin nube: pulsas un atajo, hablas, y lo que dijiste se escribe en la aplicación donde estabas, sea un correo, un chat o un documento.

Está hecho para quien escribe todo el día y preferiría hablar. Tiro quita las muletillas, las repeticiones y los cambios de idea, y no pide cuenta, suscripción ni límite de palabras.

## Lo que hace con lo que dices

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/es/readme/demo-dark.svg">
  <img src="assets/es/readme/demo-light.svg" alt="Antes y después: las palabras eh bueno o sea no puedo ir el martes este podemos pasarlo al jueves pierden sus muletillas, pasan por Tiro y se escriben como No puedo ir el martes; ¿podemos pasarlo al jueves?" width="100%">
</picture></p>

Nadie habla como escribe. Tú divagas y Tiro lo escribe limpio: antes de escribir un dictado, le hace tres cosas.

- **Se van muletillas y repeticiones.** «eh bueno o sea no puedo ir el martes este podemos pasarlo al jueves» se escribe «No puedo ir el martes; ¿podemos pasarlo al jueves?»
- **De un cambio de idea queda lo último.** «creo que nos vemos el lunes, no, espera, el miércoles a las diez» se escribe «Creo que nos vemos el miércoles a las diez.»
- **Una palabra mal oída se corrige.** «un jarabe para la toz» se escribe «un jarabe para la tos».

Cada ejemplo es un resultado real de Tiro. La limpieza es opcional: tus palabras también se pueden escribir tal como las dijiste.

## Lo que obtienes

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/es/readme/features-dark.svg">
  <img src="assets/es/readme/features-light.svg" alt="Cuatro cosas que Tiro hace además de escuchar, una a una: revisar el texto y pulsar Insertar o Descartar; decir mi correo y se escribe tu dirección; decir cambia martes por jueves y la palabra cambia; decir pulsa enter y se pulsa la tecla Enter" width="100%">
</picture></p>

- **Funciona en cualquier aplicación.** El texto aparece donde estaba el cursor: correo, chat, documentos, el navegador y hasta una terminal.
- **Ves las palabras mientras hablas.** El texto en vivo sigue tu voz, y una segunda pasada lo ordena al terminar.
- **Revisas antes de que escriba.** Insertas el texto o lo descartas. Todo queda en un historial, también lo descartado.
- **Le enseñas tus palabras.** Añade nombres que debe escribir bien y textos guardados: di «mi correo» y escribe tu dirección.
- **Corriges hablando.** «Cambia martes por jueves», «hazlo más corto», «ponlo más formal».
- **Puedes decir las teclas.** Termina un dictado con «pulsa enter» y se envía.

## Cómo funciona

<p align="center"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/es/readme/how-dark.svg">
  <img src="assets/es/readme/how-light.svg" alt="Cómo funciona: tu voz entra en tu PC y pasa por tres pasos dentro de él, donde Tiro te escucha, limpia el texto y lo escribe; una nube tachada queda aparte, sin nube y sin cuenta" width="100%">
</picture></p>

1. **Te escucha.** Un modelo de voz en tu PC convierte tu voz en texto mientras hablas. Otro, más cuidadoso, repasa después ese mismo audio.
2. **Limpia el texto.** Un modelo de lenguaje pequeño, también en tu PC, quita las muletillas y corrige las palabras mal oídas. Nunca responde a lo que dictas: una pregunta sigue siendo una pregunta.
3. **Lo escribe.** Tiro pega el texto en la aplicación donde estabas y deja tu portapapeles como estaba.

Los modelos y las mediciones detrás de cada decisión están en el [documento de diseño](docs/superpowers/specs/2026-11-26-tiro-design.md), en inglés.

## Instalar Tiro en Windows

1. Descarga el archivo `-setup.exe` de la [última versión](https://github.com/illien-dev/tiro/releases/latest).
2. Ejecútalo y abre Tiro.
3. Responde ocho preguntas cortas (el idioma de la aplicación, tu micrófono, el atajo) mientras se descargan los modelos.

| Necesitas | |
|---|---|
| Sistema | Windows 10 (versión 1809 o posterior) o Windows 11, de 64 bits |
| Disco | 1,3 GB para los modelos de voz. 5 GB más para el modelo de limpieza, que es el que quita las muletillas y es opcional |
| Internet | Solo para esa descarga |
| Tarjeta gráfica | No hace falta. Si tu PC tiene una, Tiro la usa para ir más rápido |

> [!IMPORTANT]
> El instalador todavía no está firmado con un certificado de pago, así que Windows puede mostrar «Windows protegió su PC». Elige «Más información» y luego «Ejecutar de todas formas».

Un Mac con Apple Silicon (macOS 14 o posterior) usa el archivo `-macos.zip`, aún sin probar en un Mac: mira las [preguntas](#preguntas-frecuentes). Para compilar Tiro desde su código, mira [docs/development.md](docs/development.md).

## Cómo usar este programa para dictar por voz

1. Pon el cursor donde quieres el texto.
2. Pulsa <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Espacio</kbd> y habla.
3. Púlsalo otra vez para terminar. El texto aparece para que lo revises.
4. Pulsa <kbd>Ctrl</kbd>+<kbd>Enter</kbd> para insertarlo o <kbd>Esc</kbd> para descartarlo.

| Para | Pulsa |
|---|---|
| Dictar y terminar | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Espacio</kbd> |
| Dictar sin limpieza | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>Espacio</kbd> |
| Pegar otra vez el último dictado | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> |
| Cambiar por voz el texto seleccionado | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> |

> [!TIP]
> También puedes mantener el atajo pulsado: hablas mientras lo mantienes y, al soltarlo, termina.

Puedes cambiar el atajo y saltarte la revisión en Ajustes. Tus palabras, los ajustes por aplicación y todo lo demás están en la [guía](docs/guide.es.md) ([en inglés](docs/guide.md)).

## Tiro, el dictado de Windows y Wispr Flow

| | Tiro | Dictado de Windows | Wispr Flow | Superwhisper |
|---|---|---|---|---|
| Tu voz se procesa | En tu PC | En la nube de Microsoft | En la nube de Wispr | En tu equipo o en la nube |
| Precio | Gratis, sin límite de palabras | Gratis con Windows | Gratis con un límite semanal de palabras, luego 15 $ al mes | Versión gratuita y Pro de pago |
| Funciona sin internet | Sí | No | No | Con sus modelos locales |
| Quita muletillas | Sí | Solo en PC Copilot+ | Sí | Sí |
| Código abierto | Sí | No | No | No |
| Funciona en | Windows; Mac sin probar | Windows | Windows, Mac, móviles | Windows, Mac, móviles |

### Una alternativa a Wispr Flow para Windows

El dictado de Windows (<kbd>Win</kbd>+<kbd>H</kbd>) ya viene en tu PC y sirve para una línea rápida. Wispr Flow y Superwhisper están muy pulidos y también funcionan en móviles. Si quieres que tu voz se quede en tu propio equipo y no pagar nada, Tiro es la alternativa a Wispr Flow para Windows que no necesita la nube.

> [!NOTE]
> Comprobado en diciembre de 2026 con la [página de Microsoft sobre el dictado por voz](https://support.microsoft.com/en-us/accessibility/windows/use-voice-typing-to-talk-instead-of-type-on-your-pc) y los [planes de Wispr Flow](https://docs.wisprflow.ai/articles/9559327591-flow-plans-and-what-s-included). Los precios cambian.

## Voz a texto para PC sin nube: lo que se queda en tu equipo

Todo. Tu voz se escucha, se convierte en texto y se limpia con programas que corren en tu PC. No hay cuenta que crear ni servidor nuestro al que enviar nada.

- **Tus dictados** se guardan en un historial en tu PC, para pegar uno otra vez o reintentar el que falló.
- **Internet** se usa una vez, para descargar los modelos. Después Tiro funciona con la red apagada.
- **Los modelos** son archivos en tu carpeta de usuario. Puedes borrarlos desde Tiro cuando quieras.

## Preguntas frecuentes

<details><summary><b>¿Tiro es gratis de verdad?</b></summary>

Sí. Es software de dictado por voz gratis: sin prueba, sin límite de palabras y sin plan de pago. Su código es público bajo la licencia AGPL-3.0.

</details>

<details><summary><b>¿Sirve para pasar voz a texto sin internet?</b></summary>

Sí. Con los modelos ya descargados, Tiro es un programa para pasar voz a texto que funciona con la red apagada. Nada de lo que dices se envía a ningún sitio.

</details>

<details><summary><b>¿Puedo dictar en Word, Outlook, Gmail o WhatsApp?</b></summary>

Tiro escribe donde se pueda pegar texto, así que sirve para dictar texto en Word igual que en el correo, el chat o el navegador. No instalas nada dentro de esas aplicaciones. Un límite: Windows no deja que Tiro escriba en una ventana abierta como administrador salvo que Tiro también se haya iniciado como administrador, que es una opción de Ajustes.

</details>

<details><summary><b>¿Cómo escribir hablando en el ordenador?</b></summary>

Instala Tiro, pon el cursor donde quieres el texto, pulsa <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Espacio</kbd> y habla. Es una app para dictar y que escriba por ti en cualquier programa de Windows.

</details>

<details><summary><b>¿Usa Whisper?</b></summary>

No. Tiro no usa Whisper. Escucha con NVIDIA Nemotron 3.5 ASR Streaming y Parakeet Ultra, y limpia con Google Gemma 4. En un PC con tarjeta gráfica dedicada de 12 GB o más ofrece una pareja de más calidad, Cohere Transcribe y un Gemma 4 mayor, como descarga extra de 8,5 GB.

</details>

<details><summary><b>¿Es Wispr Flow para Windows, o Superwhisper?</b></summary>

No. Tiro es un proyecto independiente y no tiene relación con Wispr Flow ni con Superwhisper. Persigue lo mismo, hablar y obtener texto limpio, pero corre entero en un PC con Windows.

</details>

<details><summary><b>El dictado por voz no funciona en mi Windows 11. ¿Funcionará Tiro?</b></summary>

Tiro no depende del dictado por voz de Windows ni del servicio de voz de Microsoft, así que funciona aunque <kbd>Win</kbd>+<kbd>H</kbd> no lo haga. Necesita un micrófono que funcione y nada más.

</details>

<details><summary><b>¿Graba reuniones o transcribe archivos de audio?</b></summary>

No. Tiro no graba reuniones ni transcribe grabaciones o vídeos. Hace una sola cosa: escribir lo que dictas, en vivo.

</details>

<details><summary><b>¿Sirve para textos largos?</b></summary>

Sí. No hay límite de tiempo ni de palabras, un dictado largo se separa en párrafos y listas si pides formato, y cada dictado queda en el historial.

</details>

<details><summary><b>¿Qué idiomas entiende?</b></summary>

Tiro reconoce los 33 idiomas que declaran sus modelos de voz, sin que elijas ninguno. Su calidad se midió en español y en inglés. La aplicación está en español o en inglés.

</details>

<details><summary><b>¿Tiro funciona en Mac?</b></summary>

Hay una versión para Mac con Apple Silicon y macOS 14 o posterior, pero nadie la ha probado aún en un Mac, así que espera asperezas y [abre una incidencia](https://github.com/illien-dev/tiro/issues) con lo que encuentres. Apple no la ha firmado, así que macOS la bloquea la primera vez que la abres: permítela en Ajustes del Sistema, en Privacidad y seguridad, con «Abrir igualmente». El atajo allí es <kbd>Control</kbd>+<kbd>Opción</kbd>+<kbd>Comando</kbd>+<kbd>Espacio</kbd>.

</details>

<details><summary><b>¿Limpia mis palabras sin la descarga de 5 GB?</b></summary>

No. Quitar muletillas y cambiar un texto por voz necesitan el modelo de limpieza. Sin él, Tiro sigue escribiendo lo que dices, y tu diccionario y tus textos guardados siguen funcionando.

</details>

## Licencia

[AGPL-3.0](LICENSE): libre de usar, estudiar, cambiar y compartir. Quien distribuya una versión cambiada, o la ofrezca como servicio, debe publicar su código bajo la misma licencia y mantener el crédito a este proyecto. El nombre Tiro y su logo no forman parte de la licencia. Mira [NOTICE.md](NOTICE.md) y, para contribuir, el [acuerdo de contribución](CLA.md).
