# Actualizaciones de escritorio

El escritorio usa `tauri-plugin-updater` oficial. La interfaz solo puede consultar,
descargar, cancelar o instalar la actualización del canal fijo:
`https://github.com/lvcas21/Subtexto/releases/latest/download/latest.json`.
No recibe URLs, ejecutables ni claves desde JavaScript.

Los permisos permiten únicamente estos comandos a la ventana `main`, desde
`http://127.0.0.1:41631`. El plugin completo no queda expuesto a la interfaz.
Los comandos comprueban también ventana, origen y plataforma Windows x64.
El servidor independiente no dispone de un endpoint de instalación.

Solo se aceptan versiones estables posteriores a la actual, instaladores x64 del
repositorio autorizado y firmas válidas. Se exige también que la versión anunciada
coincida con la versión cubierta por la firma oficial de Tauri. La descarga se
verifica antes de marcarla lista y vuelve a verificarse antes de instalar.
Las descargas fallidas o canceladas se pueden reintentar.

Instalar exige que no haya trabajos activos. Se bloquean nuevos trabajos,
importaciones, guardados y cambios de modelos durante la instalación. Una descarga de
modelo en curso también impide instalar; los modelos instalados se conservan. El
bloqueo de los modelos alcanza a otros procesos con la misma carpeta de datos; el de
proyectos y trabajos, solo a esta aplicación. La interfaz debe guardar y confirmar el
reinicio antes de llamar al comando. El instalador NSIS del plugin cierra el proceso y
vuelve a abrir la versión instalada. Si no puede iniciar el instalador, el editor
conserva el servidor operativo y permite reintentar.

## Firma y custodia

La clave pública se incluye en `src-tauri/updater.pub` y en `tauri.conf.json`.
La clave privada cifrada y su contraseña están en los secretos de GitHub Actions
`TAURI_SIGNING_PRIVATE_KEY` y `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
No forman parte de Git, la interfaz ni el instalador.

La copia local está en `.tools/updater/subtexto.key` y su contraseña en
`.tools/updater/password.txt`, con permisos limitados a las cuentas del propietario,
el entorno de trabajo y SYSTEM. Conserva una copia segura de ambos antes de borrar
herramientas locales: las versiones distribuidas necesitarán la misma clave para
aceptar actualizaciones futuras.

## Preparación de releases

El workflow manual **Signed Windows release candidate** permite validar ramas del
repositorio; únicamente desde `main` puede crear el borrador de release.
Exige una etiqueta estable que coincida con todas las versiones del proyecto y
rechaza etiquetas ya existentes. Ejecuta pruebas, prepara el runtime verificado,
compila y firma el NSIS, y crea un **borrador** con EXE, `.sig`, `latest.json` y
`SHA256SUMS.txt`. No publica automáticamente el borrador ni se dispara por merge.

El runtime reproduce los cuatro recursos de procesamiento ya distribuidos en
v1.4.0. Verifica el SHA-256 del instalador base y de cada archivo antes de copiarlos;
el manifiesto está en `resources/runtime/manifest.json`. Usa 7-Zip del runner para
extraerlos sin ejecutar ni instalar la versión antigua.

Antes de crear el borrador el workflow ejecuta una instalación y una actualización
real. La versión 1.4.0 carece de actualizador: la primera versión que lo incorpore
requiere instalación manual; las siguientes podrán actualizarse desde la app.

## Validación

Los tests usan el plugin oficial para aceptar una firma de prueba válida y rechazar
datos alterados, versión firmada diferente y descarga interrumpida. También prueban
la política de versiones/canal y el bloqueo de mutaciones del servidor.
`node scripts/test-desktop.cjs` abre Tauri/WebView2 real con ventana oculta y datos
aislados, comprueba el puente y sus permisos, rechaza instalar sin paquete y verifica
que el editor continúa guardando. Ese aislamiento solo existe en compilaciones de
depuración; las instalaciones mantienen sus rutas y perfiles anteriores.

Estas pruebas se complementan con la actualización de instalador real de Q1.

La validación de instalador instala v1.4.0 en un runner descartable, guarda un
borrador anterior y lo migra con el NSIS nuevo. Comprueba Whisper/modelo y FFmpeg
desde la carpeta instalada. Después utiliza un cliente de depuración con versión
1.4.99 para probar el primer actualizador, ya que v1.4.0 no lo tenía: descarga
interrumpida, archivo alterado, paquete correcto, instalación NSIS y reinicio.
El cliente de prueba usa un servidor loopback y exige la misma firma y versión
firmada. La excepción loopback requiere compilación de depuración, indicador de
GitHub Actions y origen explícito; no existe en los binarios de release. La prueba
comprueba además que la aplicación instalada deja de usar ese canal de prueba.

`scripts/test-installed-update.cjs` se niega a instalar fuera de un runner de
Windows Actions descartable. Conserva `validation-report.json` con commit,
versión, hash del instalador y comprobaciones superadas; ese informe acompaña el
borrador. Las validaciones desde ramas retienen artefactos de QA durante siete
días y nunca crean releases. La entrega a usuarios sigue siendo GitHub Releases.

La validación de 1.5.0 pasó en
[Actions 52200777752](https://github.com/lvcas21/Subtexto/actions/runs/52200777752).
El [release público](https://github.com/lvcas21/Subtexto/releases/tag/v1.5.0)
conserva ese mismo instalador, verificado por digest y checksums. Su informe y
procedencia enlazan el commit probado con el de integración, cuyos árboles de
código son idénticos. No se sustituyó el instalador aprobado por una reconstrucción.

## Controles del editor (U2)

El botón Revisar actualizaciones abre el estado y comprueba el canal. El escritorio
también revisa al arrancar y cada cuatro horas mientras esté visible. Una versión
nueva muestra una barra superior; Más tarde oculta esa versión hasta revisar de
nuevo. No se descargan ni instalan actualizaciones automáticamente.

La descarga muestra bytes y porcentaje si se conoce el total, permite cancelación
y reintento. La instalación se habilita al verificar el paquete y terminar todos
los trabajos, incluso los de otro proyecto. Antes de confirmar el reinicio se
guardan los cambios; cualquier error impide instalar. Durante la instalación el
editor bloquea cambios e importaciones. Un fallo al iniciar el instalador lo
habilita de nuevo. Los errores de comprobación automática no interrumpen el editor.

`npm run test:updates` prueba el flujo de interfaz con un puente simulado y un
servidor Rust real: aviso automático/manual, notas tratadas como texto, red,
progreso, cancelación/reintento, tareas activas, fallo de guardado, confirmación y
fallo del instalador. Las pruebas del plugin y del puente real siguen siendo
independientes de esa simulación.
