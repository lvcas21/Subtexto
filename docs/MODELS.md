# Modelos descargables

Whisper Base viene en el instalador, no se puede retirar y no necesita conexión.
Turbo y Parakeet se descargan solo cuando el usuario lo pide. Una vez instalados
funcionan sin red ni cuenta. La descarga únicamente pide el archivo: no envía audio,
proyectos ni datos del equipo.

El modelo se elige en el editor, para cada proyecto. El motor de Parakeet solo funciona
en Windows x64.

## Catálogo

Está fijado en `crates/subtexto-core/src/models.rs`. Ni la API ni las variables de
entorno pueden cambiar direcciones, huellas o rutas.

| Modelo | Archivo | Bytes | SHA-256 |
| --- | --- | ---: | --- |
| `turbo` | [`ggml-large-v3-turbo-q5_0.bin`](https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin) | 574 041 195 | `394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2` |
| `parakeet` | [Motor sherpa-onnx 2.0.4](https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts.tar.bz2) | 32 427 158 | `156c0bc9d11c2e487988af145b1884e52b407930e4fbe5f0ff16fb65c7a639a8` |
| `parakeet` | [Pesos v3 INT8](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2) | 488 140 948 | `45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d` |

Solo se siguen redirecciones HTTPS hacia estos sitios:

- Hugging Face: `huggingface.co` y subdominios de `huggingface.co` y `hf.co`. El
  servidor de descarga cambia según la región; se observó `us.aws.cdn.hf.co`.
- GitHub: `github.com`, `release-assets.githubusercontent.com` (observado) y
  `objects.githubusercontent.com` (anterior).

Licencias: MIT para Whisper, whisper.cpp y ONNX Runtime; Apache 2.0 para sherpa-onnx;
CC BY 4.0, con atribución a NVIDIA, para los pesos de Parakeet. Los textos están en
`crates/subtexto-core/licenses` y `resources/runtime`, y se copian en la carpeta
`licenses` de cada modelo instalado.

Del motor de Parakeet se usa la variante `MT`, que incluye las bibliotecas de Visual C++.
La variante `MD` exigiría tenerlas instaladas en Windows.

### Avisos del motor

`sherpa-onnx-offline.exe` enlaza otras bibliotecas. La lista se obtuvo de la etiqueta
[v2.0.4](https://github.com/k2-fsa/sherpa-onnx/tree/v2.0.4): `sherpa-onnx-core` en
`sherpa-onnx/csrc/CMakeLists.txt`, las versiones en `cmake/*.cmake` y, para cada una,
lo que enlaza o incluye a su vez en su propio repositorio.

| Biblioteca | Licencia |
| --- | --- |
| kaldi-native-fbank 1.23.3, kaldi-decoder 0.6.5, kaldi-hmm-gmm 1.4.0, kaldi_native_io 1.23.2, kaldifst 1.9.2, OpenFst 1.8.5, simple-sentencepiece 0.7 | Apache 2.0 |
| basic_filebuf de libc++ (en kaldifst y kaldi_native_io) | MIT o UIUC |
| darts-clone 0.32 y ThreadPool (en simple-sentencepiece) | BSD-2 y zlib |
| utf8proc 2.12.0 y datos Unicode | MIT y Unicode |
| KISS FFT febd4cae | BSD-3 |
| Eigen 5.0.1 | MPL 2.0 y BSD |
| nlohmann/json 3.12.0 | MIT |
| hclust-cpp 2026-02-25 | BSD-2 |
| Supertonic, código adaptado en `text-utils.cc` | MIT |
| ONNX Runtime 1.28.2, como DLL | MIT y avisos propios |

Se incluyen todas las que participan en la compilación, aunque el enlazador descarte
partes. Quedan fuera las de otros programas u opciones: PortAudio, websocketpp, asio,
pybind11, googletest y las voces sintéticas. Los textos están en
`licenses/sherpa-onnx-third-party.txt` y `licenses/onnxruntime-third-party.txt`.

## Carpeta

`models`, dentro de la carpeta de datos de Subtexto (`.subtexto` en desarrollo).
Las actualizaciones no la modifican.

| Nombre | Contenido |
| --- | --- |
| `turbo-<versión>`, `parakeet-<versión>` | Modelo instalado y completo |
| `.partial-<modelo>-<uuid>` | Descarga o extracción en curso |
| `.removed-<modelo>-<uuid>` | Modelo retirado, pendiente de borrar |
| `<modelo>.lock` | Coordina los procesos que comparten la carpeta |

Subtexto solo usa y borra lo que creó. La instalación escribe en cada modelo la marca
`.subtexto-modelo`, con el nombre de su carpeta, antes de activarlo. Las carpetas
temporales llevan otra distinta, `.subtexto`. Un enlace o una unión de directorio nunca
se sigue, aunque contenga las marcas.

Si en el lugar de un modelo hay una carpeta sin su marca, no se usa ni se modifica: el
modelo sigue como `available`, y `error` y las operaciones indican la ruta que hay que
mover.

## Instalación

1. Se comprueba que haya espacio para las descargas, los archivos extraídos y 100 MB más.
2. Cada archivo se descarga con su tamaño exacto como límite, mientras se calcula su
   SHA-256. Sin recibir datos durante 30 segundos, la descarga falla.
3. Solo después de comprobar todas las huellas se extraen los archivos de la lista
   fija. Una ruta no permitida, un enlace, un duplicado o un tamaño distinto descarta
   el paquete completo.
4. Los archivos se sincronizan y la carpeta se activa con un único cambio de nombre.
   Cancelar y activar usan el mismo bloqueo: ocurre una cosa o la otra.

Un fallo o una cancelación borra la carpeta parcial, y reintentar empieza desde cero.
Si la aplicación se cierra a mitad, el siguiente inicio borra solo sus propios restos.

## Comprobación

Consultar el estado solo mira que estén todos los archivos con el tamaño esperado.
Antes del primer uso de cada ejecución, y cuando cambia la fecha de un archivo, se
lee el paquete completo y se compara el SHA-256 de cada archivo con el catálogo. El
resultado se guarda en memoria. Mientras tanto el estado es `verifying` y la interfaz
sigue respondiendo.

En una compilación de release, en el equipo de desarrollo (6 núcleos, archivos ya en la
memoria caché de Windows), el primer uso tardó 4,2 s con Turbo y 3,2 s con Parakeet; los
siguientes, menos de 1 ms. Tras reiniciar el equipo se suma la lectura del disco.

Si falta un archivo o uno no coincide, el modelo aparece como `damaged`: no se usa, y se
puede descargar de nuevo o retirar. Pedir la descarga también hace esta comprobación,
así que un modelo alterado se puede reparar sin haberlo usado antes. No se detecta un
cambio que conserve el tamaño y la fecha dentro de la misma ejecución.

## API

| Método | Ruta | Resultado |
| --- | --- | --- |
| GET | /api/models | Estado, bytes, espacio libre y necesario, y licencias |
| POST | /api/models/{id}/download | Inicia la descarga (202) |
| DELETE | /api/models/{id}/download | Cancela; `cancelled` es falso si ya se activó |
| DELETE | /api/models/{id} | Retira el modelo |

Los estados son `available`, `downloading`, `extracting`, `activating`, `cancelling`,
`installed`, `verifying`, `damaged` y `removing`. Un fallo vuelve a `available` con el
motivo en `error`. Se responde 409 si el modelo está en uso, su carpeta es ajena,
tiene otra operación en curso o se está instalando una actualización; 404 si no existe
o no está instalado, y 507 si no hay espacio.

## Selector

La fila «Modelo» del panel Subtítulos reúne la elección, la descarga y la retirada. Los
textos y las acciones de cada estado están en `ui/transcription-model.js`, sin DOM, y el
panel en `ui/model-picker.js`.

- Descargar no cambia el modelo del proyecto: hay que pulsar «Usar en este proyecto».
- El estado se consulta al abrir el selector, al abrir un proyecto que no usa Base, al
  pulsar «Generar subtítulos» con otro modelo y después de cada operación. Solo se repite
  mientras hay una operación o un modelo en uso. Otra ventana lo refleja al abrir su selector.
- Hay una sola consulta en curso, y ninguna periódica fuera del editor. Una descarga
  continúa en Proyectos; su final se consulta y se avisa al volver al editor, que también
  comprueba si el modelo del proyecto sigue en el equipo.
- Una consulta sin respuesta se abandona a los 5 segundos y se puede repetir.
- El motivo de una acción rechazada se muestra y se anuncia en cualquier estado, hasta la
  siguiente acción, otro modelo o el cierre del selector.
- Si el modelo del proyecto no está o está dañado, se muestra «No disponible» y Generar
  abre el selector, que ofrece Base o volver a descargarlo. La preferencia no cambia sola.
- Con Parakeet se envía `auto` y se conserva el idioma elegido para Whisper.
- Un resultado vacío se explica junto al botón y no reemplaza los subtítulos.

`npm run test:models` prueba el flujo en el navegador con las descargas y el reconocimiento
simulados; los proyectos, la vista previa y la exportación son reales.

## Transcribir con un modelo

`POST /api/projects/{id}/transcribe` acepta `model`, junto a `language`:

```json
{"language":"es","model":"turbo"}
```

Sin `model`, o con `null`, se usa Base. Nunca se cambia un modelo por otro:

| Respuesta | Motivo |
| --- | --- |
| 202 | En curso; el estado del trabajo incluye `model` |
| 400 | El modelo no existe |
| 404 | No está instalado, está incompleto o se sabe que está dañado |
| 409 | En su lugar hay una carpeta ajena, o el proyecto tiene otro proceso en curso |
| 422 | `parakeet` con un `language` distinto de `auto` |
| 429 | Ya hay otra transcripción con un modelo descargable, o dos trabajos en curso |

El trabajo pasa por «Comprobando el modelo…», «Preparando el audio…» y «Reconociendo la
voz con Whisper Turbo…». Se puede cancelar en todas. Un daño que solo se descubre al
comprobar la huella hace fallar el trabajo con el mismo mensaje. Whisper informa del
avance cada 30 segundos de audio: hasta entonces `progress` es `null`, y la etiqueta
añade los minutos transcurridos. No hay plazo máximo.

Con Parakeet la última etapa es «Reconociendo la voz con Parakeet…». `progress` es `null`
hasta terminar el primer grupo de ventanas y después avanza con cada uno, unos 50 segundos
de audio. Un video más corto termina sin pasar por valores intermedios.

Al fallar o cancelarse, el proceso ya terminó y el modelo quedó libre cuando el trabajo
deja de estar `running`. El proyecto no cambia y se puede volver a generar con Base en
ese momento. Cerrar la aplicación también termina el proceso.

Los costos medidos están en [TRANSCRIPTION-QUALITY.md](TRANSCRIPTION-QUALITY.md).

## Parakeet

El código está en `crates/subtexto-core/src/parakeet.rs`.

**Idioma.** `sherpa-onnx-offline` 2.0.4 solo tiene opciones de idioma para otras familias
de modelos (Whisper, Canary, SenseVoice…), y su resultado no dice cuál detectó. Por eso se
omite `language` o se envía `null` o `auto`. Cualquier otro valor recibe 422 antes de
crear el trabajo, con el motivo en `error`. En fragmentos de una o dos palabras puede
equivocarse de idioma.

**Ventanas.** El motor necesita más memoria cuanto más largo es el audio (1,06 GB con 30 s
y 2,13 GB con 120 s) y, con audio largo, puede omitir frases enteras. El audio se divide en
ventanas de entre 12 y 18 segundos, que terminan en el momento más silencioso de ese margen.
Cada una incluye un segundo más por cada lado. Cada proceso recibe tres ventanas, porque
cargar el modelo cuesta unos dos segundos.

**Uniones.** Dos ventanas vecinas oyen los mismos dos segundos. Las palabras se emparejan por
texto y orden, aunque sus tiempos difieran hasta 0,6 s, y las comunes se conservan una vez.
Dos palabras iguales que no se solapan son la misma solo si también es común la anterior o la
siguiente y el desfase entre ventanas no disminuye de una a otra: el motor adelanta cada vez
más las últimas palabras de una ventana. En otro caso son una repetición real y quedan las dos.
También se conservan las que solo reconoció una ventana. Si escribieron algo distinto en el
mismo instante, decide el corte. En los bordes el motor inventa palabras con el trozo que
oye: se descartan cuando la otra ventana, que oyó el tramo completo, escribió algo distinto a
menos de 0,3 s. Por eso puede perderse una palabra real junto al borde si la otra ventana la
omitió; el motivo está en [TRANSCRIPTION-QUALITY.md](TRANSCRIPTION-QUALITY.md).

**Segundo intento.** A veces el motor se salta casi una ventana entera. Si quedan al menos
3 segundos seguidos sin palabras, o la ventana entera, y suena al menos una cuarta parte de
ese tramo, la ventana se repite: dividida en dos mitades o, si dura menos de 8 segundos, con
un segundo de silencio a cada lado. Suena lo que supera una décima parte del máximo de la
ventana. El segundo intento solo rellena esos tramos: todo lo que reconoció el primero se
conserva. Un audio corto en el que casi todo es silencio no se repite, y un ruido constante de
8 segundos o más tampoco, porque el motor inventaría palabras.

**Palabras.** Un espacio inicia una palabra, y la puntuación se une a la anterior sin
alargar su tiempo. Se descartan las marcas del modelo, como `<unk>`. Los
bytes de una letra repartidos entre tokens se unen; cualquier otro byte dañado es un error. Las palabras sin
duración reciben al menos 40 ms, y ninguna sale del video ni se cruza con otra. Una frase
termina con el punto, tras una pausa de 0,8 s o al llegar a 43 caracteres, el límite que se
usa con Whisper.

**Rutas.** El motor no abre rutas absolutas con acentos. Se ejecuta desde la carpeta del
modelo y recibe rutas relativas, así que el modelo y los trabajos deben estar en la misma
carpeta de datos.

**Ajustes descartados.** `--blank-penalty` reduce las omisiones, pero con ruido de fondo
inventa frases. `modified_beam_search` omitió casi todo el texto de la muestra. `ort.config`
no redujo la memoria en Windows x64: reservó unos 140 MB más con el mismo resultado.

Si el motor falla o su respuesta no es válida, el trabajo termina en `failed` y propone
volver a intentarlo o usar Base. El silencio no es un error: el resultado es una lista vacía.

## Usar un modelo desde Rust

```rust
let lease = studio.models.acquire(ModelId::Turbo, &cancel).await?;
let model = lease.path(models::TURBO_MODEL);
// Ejecutar el proceso y esperar a que termine, también si se cancela.
drop(lease);
```

`acquire` espera a la comprobación del primer uso, que `cancel` interrumpe. Mientras
exista el `Lease`, el modelo no se puede retirar, tampoco desde otro proceso.
`ModelId::Base` siempre se obtiene. Las rutas de cada modelo son las constantes del
inicio de `models.rs`.

`Runtime::transcribe`, en `media.rs`, elige el motor según `lease.id()`, prepara el audio
común (WAV mono de 16 kHz) y devuelve los subtítulos. Otro motor se añade en ese `match`
y se admite en `requested_model`, en `server.rs`.

## Cambiar de versión

1. Actualizar en `models.rs` la dirección, el tamaño, la huella, los archivos y
   `version`, que da nombre a la carpeta. Cambiar `version` siempre que cambie un
   archivo y añadir la anterior a `previous`: si no, su carpeta no se borrará nunca.
2. Actualizar este documento, `TERCEROS.txt` y las licencias. Si cambia el motor,
   repetir la lista de bibliotecas de «Avisos del motor».
3. Probar la extracción con los archivos descargados en una carpeta:
   `SUBTEXTO_PACKAGES=<carpeta> node scripts/cargo.cjs test -p subtexto-core published -- --ignored --nocapture`.
   Si la carpeta contiene `sample.wav` y `sample.json`, también transcribe la muestra
   con Parakeet y compara texto y tiempos con el resultado esperado.

Tras actualizar Subtexto, el modelo con la versión nueva aparece como `available`. La
versión anterior no se usa, cuenta en `installedBytes` y se borra al instalar la nueva
o al retirar el modelo.
