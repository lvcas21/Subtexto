# Modelos descargables

Whisper Base viene en el instalador, no se puede retirar y no necesita conexión.
Turbo y Parakeet se descargan solo cuando el usuario lo pide. Una vez instalados
funcionan sin red ni cuenta. La descarga únicamente pide el archivo: no envía audio,
proyectos ni datos del equipo.

Por ahora el editor sigue transcribiendo con Base. Usar Turbo corresponde a #38,
Parakeet a #37 y el selector a #39.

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

## Carpeta

`models`, dentro de la carpeta de datos de Subtexto (`.subtexto` en desarrollo).
Las actualizaciones no la modifican.

| Nombre | Contenido |
| --- | --- |
| `turbo-<versión>`, `parakeet-<versión>` | Modelo instalado y completo |
| `.partial-<modelo>-<uuid>` | Descarga o extracción en curso |
| `.removed-<modelo>-<uuid>` | Modelo retirado, pendiente de borrar |
| `<modelo>.lock` | Coordina los procesos que comparten la carpeta |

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

Un modelo está instalado si están todos sus archivos con el tamaño esperado. Si falta
alguno aparece como `damaged`: no se usa, y se puede descargar de nuevo o retirar.

## API

| Método | Ruta | Resultado |
| --- | --- | --- |
| GET | /api/models | Estado, bytes, espacio libre y necesario, y licencias |
| POST | /api/models/{id}/download | Inicia la descarga (202) |
| DELETE | /api/models/{id}/download | Cancela; `cancelled` es falso si ya se activó |
| DELETE | /api/models/{id} | Retira el modelo |

Los estados son `available`, `downloading`, `extracting`, `activating`, `cancelling`,
`installed`, `damaged` y `removing`. Un fallo vuelve a `available` con el motivo en
`error`. Se responde 409 si el modelo está en uso, tiene otra operación en curso o se
está instalando una actualización; 404 si no existe o no está instalado, y 507 si no
hay espacio.

## Usar un modelo desde Rust

```rust
let lease = studio.models.acquire(ModelId::Turbo).await?;
let model = lease.path(models::TURBO_MODEL);
// Ejecutar el proceso y esperar a que termine, también si se cancela.
drop(lease);
```

Mientras exista el `Lease`, el modelo no se puede retirar, tampoco desde otro proceso.
`ModelId::Base` siempre se obtiene. Las rutas de cada modelo son las constantes del
inicio de `models.rs`.

## Cambiar de versión

1. Actualizar en `models.rs` la dirección, el tamaño, la huella, los archivos y
   `version`, que da nombre a la carpeta. Cambiar `version` siempre que cambie un
   archivo.
2. Actualizar este documento, `TERCEROS.txt` y las licencias.
3. Probar la extracción con los archivos descargados en una carpeta:
   `SUBTEXTO_PACKAGES=<carpeta> node scripts/cargo.cjs test -p subtexto-core published -- --ignored --nocapture`.
   Si la carpeta contiene `sample.wav` y `sample.json`, también transcribe la muestra
   con Parakeet y compara texto y tiempos con el resultado esperado.

Tras actualizar Subtexto, el modelo con la versión nueva aparece como `available`. La
versión anterior no se usa, cuenta en `installedBytes` y se borra al instalar la nueva
o al retirar el modelo.
