# Persistencia de proyectos

El editor guarda automáticamente sus cambios mediante Rust. Cada proyecto lógico
tiene un documento editor.json, con schemaVersion 1, dentro de su carpeta de datos.
Conserva nombre, subtítulos y palabras, estilo, idioma, modelo de transcripción,
selección, posición de reproducción, fechas y la versión de medios activa.

Los archivos project.json existentes conservan los metadatos de medios. No se
reescriben para guardar las ediciones. Los cortes de silencios pueden tener un
identificador físico diferente, pero pertenecen al mismo proyecto lógico siguiendo
la relación original. La restauración selecciona de nuevo los medios anteriores.

El campo `model` es opcional: `base`, `parakeet` o `turbo`. Si falta o su valor es
desconocido se usa Whisper Base, sin reescribirlo hasta que el usuario elija otro. No
cambia schemaVersion ni necesita migración: la versión 1.5.0 abre el proyecto, ignora el
campo y lo conserva al guardar. Un guardado sin `model` mantiene el que había en el disco;
con `null` lo quita, y un valor desconocido se guarda tal cual.
Duplicar, archivar, restaurar, cortar silencios y cambiar de video también lo conservan.
Que el modelo no esté en el equipo no cambia la preferencia.

## Guardado y recuperación

- Rust serializa los guardados y comprueba la revisión y generación esperadas. La
  generación cambia al recuperar un respaldo, invalidando los clientes anteriores.
  Un cliente atrasado
  recibe HTTP 409 y no reemplaza los cambios recientes de otro cliente.
- Cada escritura prepara un archivo temporal, sincroniza su contenido y sustituye
  el documento. El estado anterior se conserva en editor.json.bak.
- Si el documento está dañado y el respaldo es válido, se conserva una copia del
  archivo dañado y se restaura el respaldo. Puede recuperarse el guardado anterior.
- Un esquema más reciente que el admitido produce un error. No se reescribe usando
  valores predeterminados. Los documentos dañados sin respaldo tampoco se reinician.
- El navegador conserva una caché por proyecto y el último borrador activo. Los
  cambios pendientes tras una interrupción se recuperan cuando su revisión coincide
  con el disco o continúan una escritura anterior del mismo editor.
- Ante un conflicto se prioriza el disco y se conserva el borrador en una entrada
  subtexto-conflict-v2 del almacenamiento del navegador. Si el video es el mismo,
  Deshacer también recupera ese borrador, con su idioma y su modelo de transcripción. Durante la edición, el conflicto se distingue
  de un fallo de guardado y ofrece cargar la versión del disco.
- Al iniciar se recuperan los borradores interrumpidos de todos los proyectos, y de
  nuevo al abrir cada uno. Si el disco rechaza un borrador, se pide confirmación antes
  de abrir la versión guardada y se conserva una copia en subtexto-recovery-v2.
- Mientras un borrador recuperado no pueda guardarse, el proyecto no se puede renombrar,
  duplicar, archivar, enviar a la papelera ni cambiar de video desde la lista: primero
  hay que abrirlo. Una apertura fallida deja el borrador donde estaba.
- Una respuesta del servidor solo reemplaza en la caché el borrador que confirma. El que
  dejó otra pestaña se conserva y, si se sigue editando, se copia aparte. Si no hay
  espacio para la copia, se mantiene el original y se avisa.
- Una importación en curso marca su carpeta con import.partial hasta quedar guardada.
  Al iniciar se eliminan solo las carpetas con esa marca y sin project.json, que
  corresponden a importaciones interrumpidas al cerrar la aplicación.

## Migración

Los proyectos de la versión anterior se reconocen desde sus carpetas y UUID.
El catálogo se reconstruye al consultar los manifiestos existentes. Las variantes
con una relación original no se convierten en proyectos separados del catálogo.

El borrador disponible en subtexto-project-v1 se importa una vez si el proyecto
todavía no tiene ediciones persistidas. Se conserva una copia en
subtexto-project-v1-backup y una copia por proyecto en el navegador. Rust conserva
el borrador recibido en legacy-browser.json, también cuando ya existe un guardado
más reciente. Un borrador diferente se conserva en un archivo adicional.
Un borrador antiguo no sobrescribe un proyecto que ya
tenga cambios guardados en disco. No se pueden recuperar correcciones que nunca
se guardaron y que tampoco permanezcan en el navegador.

La sesión activa se guarda en session.json. Una ventana nueva ofrece continuar el
proyecto activo sin depender de su localStorage. Se conservan las rutas de datos
anteriores del servidor y de Tauri. No se borran videos ni variantes al migrar.

## API de la base para la biblioteca

| Método | Ruta | Resultado |
| --- | --- | --- |
| GET | /api/projects | Documentos de proyectos lógicos, agrupando variantes |
| GET | /api/projects/{id}/editor | Documento editable del proyecto lógico |
| PUT | /api/projects/{id}/editor | Guarda con revisión esperada y versión de medios |
| GET | /api/session | Último identificador de medios abierto |
| POST | /api/session | Selecciona un identificador existente |

Las rutas de reproducción, exportación y transcripción mantienen los identificadores
físicos de medios. Los trabajos informan projectId para asociar cada respuesta a su
video y el editor evita aplicar una transcripción tardía al proyecto equivocado.

## Pruebas

npm run test:projects prueba las vistas y su navegación, la migración, guardados fallidos, reapertura tras
reiniciar Rust con un navegador sin caché, separación A/B y conflictos HTTP 409.
El mismo script se ejecuta en el check Media and browser tests. Los tests Rust
también cubren respaldos, escrituras fallidas, concurrencia, esquemas futuros y
agrupación/restauración de versiones de medios.

## Vistas y navegación (V1)

La interfaz tiene dos vistas en el mismo documento, sin enrutador:

    Proyectos ── crear, abrir, importar o continuar ──▶ Editor
        ▲                                                 │
        └────────── Volver a Proyectos o el logo ─────────┘

- La aplicación arranca siempre en Proyectos. Si la última sesión es válida ofrece
  «Continuar "nombre"»; sin proyectos ofrece crear, importar o abrir el ejemplo.
- Salir del editor termina la edición enfocada, pausa, guarda y espera al disco. Si el
  guardado falla o hay un conflicto, se permanece en el editor con los cambios.
- Los cambios de vista y de proyecto se ejecutan en orden, uno a la vez. Volver al
  mismo proyecto conserva su historial de deshacer.
- La importación, la exportación, los cortes y la restauración se quedan donde
  empezaron hasta terminar o cancelar. La transcripción permite navegar.
- Los diálogos quedan para confirmaciones y tareas acotadas. Escape solo cierra el
  diálogo activo, nunca cambia de vista.
- Una actualización puede instalarse desde cualquiera de las dos vistas.

## Biblioteca de proyectos (P2)

La vista Proyectos permite buscar por nombre, sin distinguir acentos ni mayúsculas,
crear un proyecto vacío, adjuntar un video, abrir, renombrar, duplicar, archivar y
mover a una papelera recuperable. Duplicar copia los medios:
los cambios del original no afectan a la copia. La copia comienza con el estado
actual; el historial de versiones permanece en el proyecto original.

Reemplazar video requiere confirmación y vacía los subtítulos. El medio anterior
queda conservado como original. Revincular está disponible cuando falta el archivo
administrado; exige la misma duración (tolerancia de 100 ms) y conserva texto y estilo.
Archivar y enviar a la papelera son cambios de estado, nunca borrados de videos.
Los proyectos archivados o eliminados deben restaurarse antes de editarlos.

GET /api/library devuelve resúmenes, disponibilidad y procesos activos por proyecto.
POST /api/library crea un proyecto vacío. PATCH /api/library/{id} exige revisión y
generación esperadas; POST /api/library/{id}/duplicate crea una copia independiente.
La importación admite projectId, revision y mode para reemplazar o revincular medios.

Al confirmar una transcripción se fijan su proyecto, su modelo y su idioma: cambiarlos
después solo afecta a la siguiente. Puede abrirse otro proyecto durante una
transcripción. El resultado se guarda en su proyecto de origen si sus subtítulos y
video siguen siendo los mismos. Ante un
cambio o un guardado fallido, se conserva un resultado pendiente en el navegador y se ofrece aplicarlo
al reabrir. Con el proyecto en pantalla, las correcciones hechas mientras tanto también
se conservan y se pregunta antes de reemplazarlas. El resultado se olvida solo cuando
el disco confirma su guardado, y nunca el que otra ventana escriba durante ese guardado. Guardar desde Proyectos supera cualquier resultado anterior del mismo video. Los cortes y exportaciones mantienen sus diálogos de progreso hasta
terminar; sus operaciones incompatibles se bloquean sobre el mismo proyecto.

## Ventana de subtítulos (T1)

Los bordes y los campos numéricos recortan únicamente la ventana visible. Los tiempos
reconocidos de palabras se conservan aunque queden fuera de ella, para poder extender
el borde de nuevo. Mover el bloque completo traslada también sus palabras. Las palabras
manuales continúan usando tiempos aproximados dentro de la ventana actual.

Los tiradores admiten puntero y flechas de teclado (un fotograma, Mayús: 100 ms).
El mínimo es 50 ms o un fotograma si es mayor. Cada gesto genera una sola entrada de
deshacer y cancelar el puntero restaura los tiempos anteriores. Las exportaciones SRT
por palabra y MP4 limitan cada palabra a la ventana; el resaltado conserva el reloj de voz.
