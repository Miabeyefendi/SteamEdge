[← Volver al README](./README_ES.md)

# Guía para contribuir

[English](../../CONTRIBUTING.md) · [Türkçe](../../CONTRIBUTING.md#part-b---türkçe) · [Deutsch](./CONTRIBUTING_DE.md) · **Español** · [简体中文](./CONTRIBUTING_ZH.md) · [Русский](./CONTRIBUTING_RU.md)

> Esta es una traducción de cortesía. **La versión que prevalece es la inglesa**, en
> [CONTRIBUTING.md](../../CONTRIBUTING.md). Si ambas difieren, vale la inglesa.

Responsable: **Mustafa Ihsan Albayrak (@miabeyefendi)** - https://github.com/Miabeyefendi

Gracias por dedicar tiempo a contribuir. Informar de un error, proponer una función o
enviar código: todo ayuda de verdad. Antes de empezar, lee las breves reglas básicas
de abajo. Existen para mantener ordenado el proyecto y proteger el trabajo que hay
detrás.

Soy un desarrollador independiente, no un equipo de ingeniería de una empresa. Valoro
las contribuciones claras y sencillas más que la burocracia, las reuniones largas y
los procesos pesados.

---

### 1. Licencia de las contribuciones (lee esto primero)

Al enviar cualquier contribución (un pull request, un parche u otro material), aceptas
que:

- Tu contribución es **una obra original tuya**, o tienes derecho a enviarla, y no
  infringe a sabiendas derechos de autor, patentes, marcas ni otros derechos ajenos.
- Tu contribución se publica con la licencia del proyecto, la **GNU Affero General
  Public License v3.0 (AGPL-3.0)**, en las mismas condiciones que el resto. Consulta
  el archivo [LICENSE](../../LICENSE).
- Conservas los derechos de autor de tu contribución; solo la licencias al proyecto (y
  a sus usuarios) con la AGPL-3.0. No hay ninguna cesión de derechos aparte.

Si no puedes aceptar estas condiciones, no envíes código.

### 2. La línea roja: tolerancia cero con el plagio

El código abierto consiste en compartir conocimiento, pero aquí no se acepta explotar
el trabajo de otros. Al contribuir:

1. **El código tiene que ser tuyo.** No copies código del repositorio de otra persona,
   ni de ningún otro sitio, sin permiso y sin la licencia adecuada para enviarlo como
   propio. Envía tu trabajo y tus soluciones.
2. **No borres la autoría.** Se rechazará cualquier PR que quite, oculte o altere la
   atribución del autor, las cabeceras de licencia o los avisos legales de los archivos
   del proyecto.
3. **Respeta el copyleft.** Una vez integrado, tu código forma parte de un proyecto
   AGPL-3.0. Si tu objetivo es tomar este proyecto, añadir un poco de código y
   convertirlo en un producto comercial cerrado o alojado, este no es el lugar.

Quien cometa plagio o abuse de la licencia quedará excluido del proyecto para siempre.

### 3. Informar de un error

Si algo no funciona, abre un issue. Los informes que solo digan "no funciona, ayuda" se
cerrarán. Sigue esta plantilla:

- **¿Cuál es el problema?** Un breve resumen del error.
- **Pasos para reproducirlo.** Lo que hiciste, en orden (por ejemplo: 1. pulsé el botón,
  2. escribí mi contraseña, 3. la pantalla falló).
- **Resultado esperado.** Lo que debería haber pasado.
- **Resultado real.** Lo que pasó. Incluye el registro del error o una captura si puedes.
- **Entorno.** Sistema operativo, versión del entorno de ejecución o del navegador y
  versión o commit del proyecto.

Si parece una vulnerabilidad de **seguridad**, NO abras un issue público: sigue la
[política de seguridad](./SECURITY_ES.md).

### 4. Proponer una función

¿Tienes una gran idea? Antes de escribir 500 líneas de código:

1. Abre un issue y describe la idea con detalle.
2. Hablemos de por qué hace falta y cómo encaja en el proyecto.
3. Si va en la dirección del proyecto, te diré "adelante, envía un PR". Así te ahorras la
   decepción de escribir algo que luego se rechaza.

### 5. Normas de código

Esto no es Google ni Microsoft. No traigas una arquitectura empresarial de 50 capas.

- **Nada de código espagueti.** Que sea sencillo y legible. La lógica directa vale más
  que las cadenas ingeniosas.
- **Los comentarios explican el "porqué".** Comenta por qué el código es así, no lo que
  hace una línea evidente.
- **Sigue el estilo del proyecto.** Respeta las reglas de `.editorconfig` y
  `.gitattributes` para sangrado, finales de línea y espacios. Si tu editor admite
  EditorConfig, es automático.
- **El código, en inglés.** Identificadores, comentarios, mensajes de registro, ids de
  elementos, nombres de canales IPC, claves de ajustes y nombres de archivo van en
  inglés. El texto que ve el usuario es la excepción: su idioma de origen es el turco, y
  el propio texto turco es la clave en los cinco diccionarios de `rust/ui/lang/`
  (`en`, `de`, `es`, `zh`, `ru`). Un texto nuevo necesita una entrada en los cinco.
- **Ejecuta las comprobaciones.** En `rust/` deben pasar `cargo test` (también compara
  los diccionarios), `cargo clippy --all-targets` y `cargo fmt --check` antes de abrir un PR.
- **Las correcciones de la versión Electron van a la rama `electron`.** Allí las
  comprobaciones son `npm run verify`, `npm run lang` y `npm test`.
- **Renombrar datos guardados.** Si renombras una clave que se escribe en un archivo de
  `settings/` o `cache/`, añade el nombre antiguo a `rust/ui/key-migration.json` para que
  los archivos de versiones anteriores sigan funcionando.

Cómo está organizado y cómo se prueba el código se explica en
[Para desarrolladores](./DEVELOPERS_ES.md).

### 6. Proceso del pull request

Cuando tu código esté listo:

1. **Fork y rama.** Haz un fork del repositorio en tu cuenta y crea una rama con un
   nombre claro, por ejemplo `fix/login-error` o `feat/dark-mode`.
2. **Mensajes de commit.** Breves, claros y centrados. Se prefiere el estilo de
   [Conventional Commits](https://www.conventionalcommits.org/).
   - Mal: "changed some stuff in the files"
   - Bien: `fix: resolve timeout in the API connection`
3. **Abre el PR.** Describe con claridad qué cambiaste y por qué. Enlaza el issue
   relacionado si lo hay. Los cambios llegan a `main` solo mediante un pull request, y la
   comprobación de CodeQL tiene que pasar antes de integrarlo.
4. **Revisión.** Revisaré tu código línea por línea en cuanto tenga un rato libre (y no
   esté jugando u ocupado). Si hay que cambiar algo, dejaré comentarios. Ten paciencia:
   aquí no hay ningún SLA.

Gracias de nuevo por tu esfuerzo y tu respeto. A construir.
