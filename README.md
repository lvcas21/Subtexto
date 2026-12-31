# Subtexto

Editor de subtítulos con reconocimiento local de voz. La migración usa Rust para el servidor y Tauri para la ventana de escritorio, conservando el editor HTML/CSS/JavaScript. FFmpeg y Whisper.cpp siguen procesando video y audio.

[Roadmap y planificación de las próximas funciones](ROADMAP.md) · [Tablero Kanban privado](https://github.com/users/lvcas21/projects/1/views/3).

Para trabajar en una tarea: [ramas por issue, PRs y revisión de código](CONTRIBUTING.md). Para publicar una versión: [procedimiento de releases](RELEASING.md).

## Subtítulos y estilo

El editor guarda los cambios de cada proyecto en disco mediante Rust. Conserva
una caché de recuperación en el navegador y migra el borrador anterior cuando
corresponde. Consulta [persistencia y recuperación de proyectos](docs/PROJECTS.md).
La aplicación arranca en **Proyectos**, donde puedes buscar, crear, abrir, renombrar,
duplicar y archivar proyectos, o enviarlos a una papelera recuperable. Cada proyecto tiene un video. Puedes
reemplazarlo explícitamente o revincularlo si falta, conservando sus datos.

En **Estilo** puedes elegir **Frase a frase**, **Palabra a palabra** o **Frase con palabra resaltada**. El último modo mantiene visible la frase y colorea únicamente la palabra que se está diciendo; el color es editable.

Arrastra el subtítulo sobre el video para moverlo libremente. También puedes indicar su posición horizontal y vertical en porcentaje, o usar las flechas con el subtítulo enfocado para ajustes finos. La ubicación se aplica a todas las frases, se guarda con el proyecto y admite deshacer/rehacer.

Selecciona un bloque en la línea de tiempo y arrastra sus bordes para cambiar inicio
o final. El centro mueve el bloque completo. Las palabras reconocidas conservan
su sincronía al recortar y volver a extender el borde. Los tiradores admiten flechas
de teclado y cada gesto puede deshacerse.

En **Explorar fuentes con mi texto** puedes comparar 16 familias incluidas y las
seis opciones del sistema sobre el mismo fotograma. La galería prioriza las fuentes
de lectura. Los diseños Compacto, Lectura con fondo, Editorial, Lectura limpia,
Cómic, Urbano, Pincel y Retro ajustan familia, tamaño y fondo sin cambiar el modo
de aparición, la posición, el texto ni los tiempos. Consulta [fuentes y licencias](docs/FONTS.md).

En el escritorio Windows, **Revisar actualizaciones** consulta GitHub Releases.
La barra superior avisa si hay una versión nueva. Puedes descargarla, cancelar o
reintentar, e instalarla tras guardar y confirmar el reinicio. La versión 1.4.0
necesita una primera instalación manual para incorporar este actualizador.
Consulta [actualizaciones firmadas](docs/UPDATES.md).

Las nuevas transcripciones guardan los tiempos de cada palabra reconocida, incluidas sus pausas. En texto manual, texto corregido o transcripciones anteriores se distribuyen tiempos aproximados y se muestra un aviso. Volver a generar obtiene tiempos nuevos de la voz. Al mover o cambiar la duración de una frase se reajustan sus tiempos de palabras.

El **MP4** conserva posición, fuente y resaltado. El **SRT** conserva texto y tiempos; en modo palabra a palabra exporta una entrada por palabra. SRT no incluye posición, tipografía ni resaltado.

## Modelo de transcripción

En **Subtítulos**, la fila **Modelo** elige con qué se transcribe cada proyecto. Whisper Base viene incluido. Parakeet, más rápido y con detección automática del idioma, y Whisper Large v3 Turbo, de mayor capacidad y muy lento en la mayoría de los equipos, se descargan desde ahí y después funcionan sin conexión. El cambio se aplica al volver a generar. Consulta [modelos descargables](docs/MODELS.md).

## Eliminar silencios

Pulsa **Eliminar silencios**, sobre la vista previa del video. Ajusta el **umbral en dB**, la **duración mínima de la pausa** y el **margen de voz**, y pulsa **Analizar**. El resultado muestra las pausas detectadas, cuánto tiempo se eliminará y la nueva duración. Puedes escuchar la vista previa saltando los silencios o desactivar la casilla para comparar con el original.

**Aplicar cortes** crea un video nuevo con los fragmentos unidos, actualiza la línea de tiempo y reajusta frases y palabras. Mantiene el estilo de los subtítulos. **Volver al original** restaura el video y el texto guardados antes del último corte; esta opción también funciona al volver a abrir la aplicación. El archivo original se conserva.

La detección se basa en el volumen, no en reconocer voz. Con ruido de fondo continuo puede ser necesario cambiar el umbral. Un valor más alto elimina más audio; el margen evita acercar demasiado los cortes a la voz. No se aplican cortes si no se detectan pausas o si todo el audio se considera silencio. Los videos sin pista de audio no admiten esta herramienta.

Los subtítulos con tiempos de palabra se dividen y reajustan con los fragmentos conservados. Si una frase no tiene tiempos de palabra, se conserva su texto completo en el tramo resultante para no descartar correcciones manuales. Puedes volver a transcribir después del corte.

## Ejecutar

Necesitas Rust estable. En Windows, para el desarrollo habitual de Tauri, instala también las herramientas C++ de Visual Studio y WebView2. Durante esta sesión se preparó un toolchain Rust GNU, LLVM-MinGW y GNU binutils aislado en `.tools`; los comandos npm lo detectan sin modificar el PATH del sistema.

```powershell
npm start       # servidor Rust en http://127.0.0.1:3000
npm run desktop # ventana Tauri con el servidor Rust integrado
npm test        # pruebas del núcleo
npm run test:media # prueba real con FFmpeg, Whisper y el video incluido
npm run test:ui  # Chrome: arrastre, guardado, modos y MP4 igual a la vista previa
npm run test:silence # cortes reales, sincronización, cancelación y restauración
npm run test:models # selector, descarga y uso de los modelos de transcripción
npm run test:projects # guardado, migración, reinicio y recuperación de proyectos
npm run check   # comprobar núcleo y escritorio
npm run build   # ejecutable de escritorio en target/release
```

Node se utiliza en desarrollo y Playwright en las pruebas de navegador. La aplicación distribuida usa Rust/Tauri. También puedes usar `cargo run -p subtexto-core` y `cargo run -p subtexto-desktop` con un toolchain instalado. Las pruebas de medios requieren los componentes de `runtime`, pueden tardar varios minutos y dejan los resultados en `test-output`.

Para las pruebas de navegador, instala las dependencias con npm ci --ignore-scripts y prepara Chrome con npx playwright install chrome. Las pruebas usan FFmpeg/FFprobe del runtime configurado o del PATH y funcionan en Windows y Linux. CI genera localmente los videos y el ruido de prueba.

Al actualizar un clon existente, Git conserva los binarios y el modelo ignorados en `resources/app/runtime`. Traslada sus carpetas de plataforma (por ejemplo `win32-x64`) y `models` a `resources/runtime`, junto a las licencias que ya aparecen en la ruta nueva. Como alternativa para desarrollo, configura `SUBTEXTO_RUNTIME` con la ruta anterior. Las pruebas de interfaz y silencios respetan esa variable y las rutas individuales `SUBTEXTO_FFMPEG` y `SUBTEXTO_FFPROBE`. Antes de empaquetar, coloca los recursos en `resources/runtime`, que es la ruta incluida por Tauri.

Los binarios de procesamiento y el modelo no se guardan en Git. En esta copia ya están presentes en `resources/runtime`. En un clon nuevo coloca:

```text
resources/runtime/
  win32-x64/ffmpeg.exe
  win32-x64/ffprobe.exe
  win32-x64/whisper-cli.exe
  models/ggml-base-q5_1.bin
```

En Linux usa `linux-x64` y ejecutables sin `.exe`. Puedes indicar rutas con `SUBTEXTO_RUNTIME`, `SUBTEXTO_FFMPEG`, `SUBTEXTO_FFPROBE`, `SUBTEXTO_WHISPER` y `SUBTEXTO_MODEL`. `SUBTEXTO_DATA` controla el almacenamiento del servidor independiente; Tauri usa su directorio de datos. `PORT` cambia el puerto del servidor. El escritorio mantiene el puerto 41631 para conservar los cambios del editor entre aperturas; cierra otra instancia de Subtexto antes de iniciarlo.

Para crear el instalador Windows, prepara los binarios y el modelo, instala la CLI de Tauri y ejecuta:

```powershell
npm install --prefix .tools/tauri-cli --no-save --package-lock=false @tauri-apps/cli@2
npm run licenses
npm run build
npm run bundle:windows
```

El instalador aparece en `target/release/bundle/nsis` e incluye `runtime` y sus licencias. Si WebView2 no está presente, el instalador lo descarga. El ejecutable suelto requiere la carpeta `runtime` junto a él; para otros equipos usa el instalador de [GitHub Releases](https://github.com/lvcas21/Subtexto/releases).

## Organización

- `crates/subtexto-core`: API HTTP local, importación, reproducción por rangos, trabajos cancelables, normalización y ASS, FFmpeg y Whisper.
- `src-tauri`: ventana nativa, instancia única y servidor integrado. La aplicación migrada no necesita Node ni Electron para ejecutarse.
- `ui`: interfaz existente y ejemplo.
- `resources/runtime`: ejecutables de medios, modelo y sus licencias.
- `scripts` y `tests`: herramientas de desarrollo y verificaciones.
- `docs/history`: atribuciones de la distribución histórica. El código anterior está disponible en Git, en la etiqueta `v1.4.0`.

La migración apunta a reducir la distribución de Chromium/Electron y su consumo de recursos. Todavía se deben medir RAM, tiempo de arranque y procesamiento; no se afirma una mejora de velocidad de Whisper o FFmpeg por cambiar el servidor. Electron y Tauri usan perfiles de navegador separados: los cambios locales del editor anterior no se transfieren automáticamente a la nueva ventana.

## GitHub MCP

El servidor MCP oficial se registra en Codex con `scripts/setup-github-mcp.ps1`. Su lanzador obtiene la credencial de Git Credential Manager en memoria; no escribe tokens en el repositorio. También admite `GITHUB_PAT_TOKEN` o `GITHUB_PERSONAL_ACCESS_TOKEN` como variables de entorno. Reinicia Codex tras instalarlo.

```powershell
./scripts/setup-github-mcp.ps1
codex mcp list
```

La configuración de proyecto en `.codex/config.toml` usa el lanzador relativo a la raíz del proyecto. La configuración global creada por el instalador utiliza la ruta absoluta de este equipo. Mover la carpeta requiere volver a ejecutar el instalador. [Documentación del servidor oficial](https://github.com/github/github-mcp-server).

## Licencias

Consulta [TERCEROS.txt](TERCEROS.txt) y las licencias de `resources/runtime` y `ui/assets`. La licencia histórica de Electron se conserva en [docs/history/LICENSE-Electron.txt](docs/history/LICENSE-Electron.txt). La licencia del código propio no se define con ese archivo. Los binarios externos, modelos y recursos conservan sus licencias originales.
