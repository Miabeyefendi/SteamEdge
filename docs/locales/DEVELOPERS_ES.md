# 🛠️ SteamEdge para desarrolladores

[English](../DEVELOPERS.md) · [Türkçe](./DEVELOPERS_TR.md) · [Deutsch](./DEVELOPERS_DE.md) · **Español** · [简体中文](./DEVELOPERS_ZH.md) · [Русский](./DEVELOPERS_RU.md)

[← Volver al README](./README_ES.md)

Cómo está organizado el código, cómo ejecutarlo y probarlo, y las costumbres que sigue el proyecto. Para saber cómo enviar un cambio (licencia, pull requests), lee antes [Contribuir](./CONTRIBUTING_ES.md).

## Preparación

Necesitas Node.js 20 o posterior (el proyecto se desarrolla con Node 24 y npm 11) y Windows 10 o posterior para la versión empaquetada.

```bash
git clone https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge
npm install
npm start
```

| Comando | Qué hace |
|---|---|
| `npm start` | Ejecuta la aplicación desde la carpeta del código |
| `npm test` | Ejecuta todas las pruebas: las de Node en `tests/unit` y las de Electron en `tests/integration` (`npm test -- unit`, `npm test -- integration` o parte del nombre de un archivo para ejecutar menos) |
| `npm run verify` | Comprobaciones estáticas: ids de elementos que faltan o se repiten, etiquetas sin cerrar, canales IPC sin pareja, guiones largos, claves de ajustes muertas |
| `npm run lang` | Revisa los cinco diccionarios de la interfaz (entradas que faltan, marcadores, claves con HTML) |
| `npm run build` | Empaqueta la versión portátil para Windows x64 en `releases/` |
| `npm run changelog` | Añade las notas de `build/changelog/<versión>.md` que aún no están en `CHANGELOG.md` |

`npm run verify` y `npm run lang` deben pasar antes de abrir un pull request.

## Organización

```
main.js                  proceso principal: ventanas, conexiones con Steam, manejadores IPC, tareas
preload.js               el puente: window.imu.* en la página, una función por canal IPC
src/core/                lógica sin ninguna página
  steamEngine.js         la conexión con Steam: inicio de sesión, inventario, mercado, logros, chat
  farmController.js      la ejecución del farmeo de cromos (modos, cola, posición)
  realisticPlan.js       Modo realista: objetivos, duraciones, momentos de desbloqueo
  resumeJobs.js          qué estaba en marcha al cerrarse la aplicación y cómo reanudarlo
  windowFit.js           cómo se adapta la página a la ventana y a la escala de la interfaz
  inventorySources.js    los inventarios de otros juegos
  localProxy.js          el pequeño proxy local que permite usar proxies SOCKS5 en la ventana
  keyMigration.js        nombres antiguos de ajustes, claves y archivos, traducidos a los nuevos
  logger.js              los registros de logs/: eventos, historial de conexión, fallos
  translation.js         traducción del texto creado en el proceso principal
src/services/            inicio de sesión, el script de comisión del mercado, la búsqueda de versiones
src/utils/               csv.js (exportar el inventario), quickNav.js (orden de la paleta de comandos)
src/main/                la interfaz: main.html, pages/, js/, style/, fonts/
src/login/               la pantalla de inicio de sesión
src/main/js/lang/        los cinco diccionarios
build/                   build.js, verify.js, lang.js, changelog.js, changelog/ (las notas de versión)
tests/                   unit/, integration/, run.js
assets/, design/         insignias y botones del README, capturas de pantalla
```

- **Una ventana, scripts sencillos.** La interfaz es HTML y scripts sencillos, sin empaquetador. Las páginas comparten un único ámbito global, así que una función de `common.js` se puede llamar desde `settings.js`. Un script que necesita algo de otra página comprueba antes `typeof fn === 'function'`.
- **El orden de carga importa.** `main.html` carga `theme.js`, `i18n.js` y `common.js` (pestañas y ayudas comunes), las partes comunes separadas de él (`format` para dinero y fechas, `modules`, `keyboard`, `rail`, `tooltip`, `notify` para los avisos breves y del escritorio), luego las partes de la ventana que usa cada página (`sounds`, `profile`, `update`, `topbar`, `connection`, `accounts`) y después un script por página. Una página puede tener ayudas propias, cargadas antes (`prices.js` y `sell.js` para el inventario) o después (`realistic-options.js`). El código que se ejecuta mientras carga un script solo puede usar lo que declaró un script anterior; el código dentro de una función o de un manejador de eventos puede usar cualquier cosa.
- **El proceso principal se divide igual.** `main.js` prepara las carpetas de datos y conecta los módulos de `src/backend/`, uno por área (`accountjobs` para lo que se ejecuta por cuenta, `cardfarm`, `connectionstate`, `hours`, `realistic`, `inventory`, `profile`, `achievements`, `market`, `sell`, `auth`, `system`, `settingsipc`...). Cada uno es una función que recibe lo que necesita como `ctx` y devuelve lo que usan los demás.
- **La página nunca toca Node.** El aislamiento de contexto está activado, la integración de Node desactivada y una Content Security Policy limita lo que se carga. Todo lo que puede hacer la página es un canal en `preload.js` con su manejador en el proceso principal; `npm run verify` falla si a un lado le falta la pareja.
- **Steam es la única fuente de verdad.** Un número que no se puede obtener se muestra como un guion, nunca se estima.
- **Los datos viven junto al ejecutable** (`settings/`, `cache/`, `logs/`). Cada archivo JSON se escribe en un archivo temporal, se vuelca al disco y se renombra sobre el anterior; la última copia buena queda como `.bak`.
- **Las tareas se ejecutan en el proceso principal,** por cuenta: farmeo de cromos (`farmController`), impulsor de horas, Modo realista, canje de claves. La página solo las inicia, las detiene y las muestra, así que una tarea sigue aunque se oculte la ventana.

## Costumbres

- **El código, en inglés:** identificadores, comentarios, mensajes de registro, ids de elementos, canales IPC, claves de ajustes y nombres de archivo. Los comentarios dicen por qué, no qué.
- **El texto de la interfaz es la excepción.** Su idioma de origen es el turco, y el texto turco es la clave de la entrada en los cinco archivos de `src/main/js/lang/` (`en`, `de`, `es`, `zh`, `ru`). Un texto nuevo necesita una entrada en los cinco y después `npm run lang`. No uses como clave una palabra corta y general (traduciría esa misma palabra en otros sitios).
- **Renombrar datos guardados.** Si renombras una clave que se escribe en `settings/` o `cache/`, añade el nombre antiguo a `src/core/keyMigration.js` para que los archivos de versiones anteriores sigan funcionando.
- **Ninguna dependencia sin motivo.** En ejecución solo hacen falta `steam-user`, `steam-session` y `qrcode`. Pregunta antes de añadir una.
- **Un secreto nunca va en un archivo que se sube.** Ni un token, ni una cookie, ni una clave. Tampoco en los registros.
- **El texto que entra en la interfaz se escapa.** Todo lo que llega de Steam (nombres, mensajes, errores) pasa por `esc()` antes de ponerse en el HTML.

## Pruebas

`npm test` lo ejecuta todo y tarda unos minutos.

- **`tests/unit`** se ejecutan en Node. Cubren la lógica pura (el farmeo, el plan del Modo realista, los archivos de reanudación, las colas del mercado y de claves, el motor de Steam contra una conexión falsa) y parte del proceso principal: la prueba recorta un bloque entre comentarios marcadores y lo ejecuta con sustitutos.
- **`tests/integration`** arrancan Electron con una capa IPC falsa creada a partir de `preload.js` y abren las páginas reales en una ventana que nunca se muestra; después hacen clic, escriben y leen la página. Una prueba que haya que mirar puede guardar capturas (`SHOTS=<carpeta>`) y mostrar su ventana (`SHOW=1`). La distribución se comprueba en varios idiomas de la interfaz, porque las palabras largas son las primeras que se quedan sin sitio.
- Un cambio en la interfaz viene con una comprobación en una de estas pruebas. Los números pueden mentir, una captura no: mírala.

## Versiones

Cada versión tiene una nota en `build/changelog/<versión>.md` (se convierte en el texto de la publicación y en una entrada de `CHANGELOG.md`), un número nuevo con `npm version`, una compilación y el SHA-256 de cada archivo publicado en el README y en la nota. Los cambios llegan a `main` mediante un pull request que pasa CodeQL.
