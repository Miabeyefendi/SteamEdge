<div align="center">

# 📖 Guía de SteamEdge

[English](../guides/TUTORIAL.md) · [Türkçe](./TUTORIAL_TR.md) · [Deutsch](./TUTORIAL_DE.md) · **Español** · [简体中文](./TUTORIAL_ZH.md) · [Русский](./TUTORIAL_RU.md)

[Volver al README](./README_ES.md) · [Cambios](../../CHANGELOG.md)

</div>

---

## 📑 Contenido

- [Visión general](#-visión-general)
- [Instalación](#-instalación)
- [Recorrido por la interfaz](#️-recorrido-por-la-interfaz)
- [Referencia de funciones](#-referencia-de-funciones)
- [Referencia de configuración](#️-referencia-de-configuración)
- [Resolución de problemas](#-resolución-de-problemas)
- [Preguntas frecuentes](#-preguntas-frecuentes)
- [Glosario](#-glosario)

---

## 🔭 Visión general

### Qué hace

SteamEdge mantiene tus juegos de Steam "en ejecución" sin ejecutarlos. Recoge cromos, acumula horas de juego, lee y escribe logros y valora tu inventario contra el mercado real. Normalmente cada una de esas cosas necesita el cliente de Steam abierto; aquí ninguna lo necesita.

### Cómo funciona

La aplicación habla el propio protocolo de red de Steam, el mismo que usa el cliente. Inicia sesión con un token, le dice a Steam qué juegos se están jugando y lee de vuelta las páginas de insignias, los inventarios, los datos de mercado y los esquemas de logros.

De ahí se derivan dos consecuencias, y explican casi todo el comportamiento de la aplicación:

- **Steam es la única fuente de verdad.** Nada se estima ni se inventa. Si un número no se puede obtener, la casilla muestra un guion en lugar de una suposición.
- **Los límites de Steam son los límites de la aplicación.** Las peticiones de mercado están topadas en unas 20 cada 30 segundos por cuenta, y todas las partes de la aplicación que tocan el mercado comparten ese único presupuesto. En cuentas con caídas de cromos restringidas, los cromos no empiezan a caer hasta que un juego supera cierto tiempo de juego, normalmente dos horas. Los límites en sí son de Steam; solo se puede ajustar el umbral que la aplicación supone. Publicar anuncios tiene además un límite propio por cuenta que Steam no publica.

### Estructura de archivos

Todo vive junto al ejecutable, tanto en la copia portátil como en la instalada (el Setup permite que los usuarios normales escriban en esas carpetas). `AppData` solo se usa como alternativa cuando no se puede escribir en la carpeta del ejecutable.

```
SteamEdge/
  SteamEdge.exe
  settings/
    settings.json              ajustes generales
    accounts.json              cuentas guardadas
    session.json               token de sesión activa
    window.json                tamaño, posición y estado maximizado de la ventana
    resume.json                tareas que estaban en marcha al cerrar la app; se reescribe cada medio minuto mientras haya una
    accounts/<steamID>.json    datos por cuenta: estadísticas, colas, cola de claves, presets, registro de logros
    stats.json, state.json     solo de versiones antiguas: se leen una vez y no se vuelven a escribir
    *.bak, *.corrupt           copia de seguridad automática y archivo dañado apartado
  cache/
    prices.json                precios de mercado, 24 horas de vida
    history.json               medias de ventas realizadas, 72 horas de vida
    no-achievements.json            juegos sin logros detectados
    chromium/                  caché de imágenes y páginas
  logs/
    steamedge.log              eventos al nivel elegido en Ajustes: el registro que adjuntar a un informe de fallo
    events.log                 una línea por cada cambio: visibilidad enviada y la que Steam informa, juegos enviados, tareas, logros, ajustes
    connection.log             cada caída, intento de reconexión y regreso de la conexión con Steam, una línea cada uno
    crash.log                  errores que nada más capturó, escritos con cualquier nivel
```

> **`settings/` es la carpeta sensible.** `session.json` contiene un token que basta para usar tu cuenta. No lo metas en una copia de seguridad que compartas, en un archivo que subas ni en una captura de pantalla. Con **Cifrar los tokens de inicio de sesión** activado (Ajustes > Privacidad y seguridad) los tokens se guardan cifrados, pero mantén `settings/` en privado de todos modos.

---

## 📦 Instalación

### Requisitos

Windows 10 o superior, 64 bits. Una cuenta de Steam con Steam Guard activado. Unos 300 MB de espacio en disco una vez extraído o instalado. El cliente de Steam no hace falta y no se abre en ningún momento.

### Paso a paso

1. Descarga `SteamEdge-Electron-Setup-v<versión>.exe` o el `.rar` (o `.zip`) portátil desde la [página de publicaciones](https://github.com/Miabeyefendi/SteamEdge/releases/latest).
2. Ejecuta el Setup: muestra la licencia y pregunta dónde instalar (Program Files por defecto) y en qué idioma se abre SteamEdge. Para la copia portátil, extrae el archivo en una carpeta tuya.
3. Ejecuta `SteamEdge.exe` o abre SteamEdge desde el menú Inicio.
4. Inicia sesión. La pestaña QR es el camino más cómodo: escanea el código con la app móvil de Steam y aprueba. La pestaña de contraseña pide usuario, contraseña y un código de Steam Guard.

### Verificar la instalación

Abajo a la izquierda aparece `SISTEMA: LISTO` en cuanto hay sesión, y `SISTEMA: EN MARCHA` mientras una tarea funciona, y la insignia de cuenta arriba a la derecha se rellena con tu nombre, avatar y nivel. Si la insignia sigue en blanco, la sesión no llegó a levantarse; consulta [resolución de problemas](#-resolución-de-problemas).

### Actualizar

La aplicación comprueba el número de versión publicado unos segundos después de arrancar y cada vez que pulsas el botón de actualización de la barra superior. Si existe una versión más nueva, la ventana ofrece **Actualizar ahora**: la aplicación descarga la nueva versión de la publicación de GitHub de este proyecto, comprueba su SHA-256 con el valor que indica GitHub y la instala. No se descarga nada antes de pulsar el botón. Una copia instalada con el Setup ejecuta el nuevo Setup en silencio sobre la misma carpeta; en una copia portátil se sustituyen los archivos en su sitio. En ambos casos se conservan `settings/`, `cache/` y `logs/`. Las copias anteriores a 3.0.0 no pueden actualizarse solas: pásalas una vez a mano (extrae el nuevo archivo en una **carpeta nueva y vacía** y copia `settings/` dentro).

Los archivos escritos por una versión anterior se convierten la primera vez que se leen, así que basta con copiar `settings/`. La conversión es de un solo sentido: una vez que 1.4.0 ha abierto una carpeta `settings/`, 1.3.x ya no puede usarla; guarda una copia si quieres poder volver atrás.

Las correcciones de la 5.0.0 se publican en la misma versión 5.0.0, sin número nuevo, así que **Actualizar ahora** no las ofrece. Las notas de la versión las enumeran como Update 1, Update 2, etc. Para obtener una, descarga de nuevo los archivos desde la [página de versiones](https://github.com/Miabeyefendi/SteamEdge/releases/tag/5.0.0): ejecuta el Setup sobre la copia instalada, o extrae el archivo portátil en una carpeta nueva y vacía y copia `settings/` en ella.

### Desinstalar

Copia portátil: borra la carpeta, ese es todo el procedimiento. Copia instalada: desinstala SteamEdge desde Configuración de Windows > Aplicaciones; al final pregunta si también quieres borrar tus ajustes, cuentas e inicio de sesión guardado.

---

## 🖥️ Recorrido por la interfaz

### Resumen

La página de inicio. El panel **Tarea activa** muestra lo que está realmente en marcha, un trabajo cada vez, con flechas para pasar entre ellos cuando hay varios. Iniciar, Detener y Detalles actúan sobre el trabajo que estás mirando, no sobre una página fija.

Encima, seis recuadros: cromos restantes, biblioteca, esta sesión, valor del inventario, impulsor de horas y logros. **Actividad reciente** a la izquierda lista lo ocurrido con estado y hora (las últimas 30 entradas, que se conservan entre sesiones); **Acciones rápidas** bajo el panel de tarea activa actualizan la lista de juegos, el inventario o el mercado y abren los ajustes. Un recuadro muestra un guion mientras su página no se ha cargado; eso habla de lo que se ha obtenido, no de tu cuenta.

### Farmeo de cromos

La cola de juegos con cromos pendientes, leída de tus páginas de insignias, con filtro para 1-2 o 3+ cromos. Reordena con las flechas o **Mover al principio** (el modo pasa a Prioridad), quita un juego con ✕; el orden y las exclusiones se recuerdan. A la derecha: el modo de farmeo, el temporizador por juego (cuánto funciona cada juego antes de que tome el relevo el siguiente, con atajos; el modo Rápido marca su propio ritmo y lo atenúa), **Automatización** (publicar los cromos obtenidos, avisar al obtener un cromo, desbloquear logros mientras suben las horas) y **Últimas obtenciones**. Pulsa Iniciar.

### Inventario y mercado

Tu inventario de Steam, con los duplicados en una fila, filtrable por juego, nombre, tipo, estado y precio, y agrupable por juego. **Obtener precios** carga los precios de mercado de lo que muestra el filtro actual, por defecto junto con la media de ventas de cada artículo; las medias llegan justo después de los precios, con el mismo botón, que muestra su progreso y permite cancelarlas. El panel de detalle muestra los anuncios en venta, el precio de venta inmediata y las ventas realizadas. La barra inferior suma la selección, el bruto y lo que recibes, y ofrece los modos de venta (desde la media, rebajar, igualar el más bajo, vender al instante, precio propio) antes de **Vender**. **Mis anuncios** (arriba a la derecha) abre tus anuncios activos, y los sobres de refuerzo y las gemas tienen sus propios tipos en el filtro de tipo. Un selector al principio de la barra de filtros cambia a los objetos de otros juegos (Counter-Strike 2, Dota 2 y más), que se cargan en la misma tabla con las mismas herramientas.

### Impulsor de horas

A la izquierda toda tu biblioteca, con búsqueda (se dibujan como máximo 300 filas a la vez, así que busca para acotar); en el centro la cola activa. A la derecha: **Sincronización de horas** (objetivo y método), el límite simultáneo (2, 8, 16, 32 o personalizado), la duración con atajos (6, 12, 18, 24 horas, ∞ o personalizada) e interruptores de comportamiento. Una duración fijada detiene la sesión al agotarse; ∞ sigue hasta que la detengas. Una selección se puede guardar como preajuste.

### Modo realista

Un espacio de tres columnas bajo una franja con el juego, los logros desbloqueados, el tiempo entre logros y el progreso general. A la izquierda la cola, la duración de la sesión y el objetivo AUTO; en el centro el orden de desbloqueo con el siguiente logro arriba; a la derecha los ajustes, divididos en Simple y Avanzado.

### Logros

Por juego, el estado real bloqueado y desbloqueado leído del protocolo, con totales arriba, filtros de estado y rareza, vista de cuadrícula o lista y un panel de detalle. Selecciona logros y desbloquéalos o vuelve a bloquearlos en lote; la barra inferior muestra la selección, el tiempo estimado y si el modo seguro espacia los desbloqueos. El progreso es en vivo y Detener actúa incluso a mitad de una espera.

### Claves

Pega claves de producto, una por línea o como "nombre del juego, Tab, clave", y pulsa **Añadir a la cola**. Las claves se canjean una a una en segundo plano, incluso con otra página abierta. La página muestra la cola, los contadores y la respuesta de cada clave: canjeada, ya en tu cuenta, bloqueada por región, no válida, ya utilizada, se requiere el juego base o el número de código que envió Steam. Cuando Steam indica que se probaron demasiadas claves (unas 50 por hora), la cola espera una hora por sí sola; **Probar ahora** se salta la espera. La cola y los resultados se guardan por cuenta y continúan tras reiniciar.

### Ajustes

Todo lo que se le puede pedir a la aplicación, agrupado: General, Farmeo de cromos, Mercado, Inventario, Impulsor de horas, Logros, Notificaciones, Privacidad y seguridad, Estadísticas, Avanzado y datos, Módulos y Acerca de. La columna derecha muestra la cuenta (nivel, estado de conexión, IDs de Steam para copiar) y la configuración (último guardado, cambios sin guardar). Entre ambas, **Detalles del perfil** muestra lo que Steam dice de la cuenta: miembro desde, país, nombre real, ubicación, privacidad del perfil, equipos autorizados, tipo de cuenta (limitada o completa), amigos, grupos y las horas jugadas en las últimas dos semanas. Una fila aparece solo si Steam la ha respondido; haz clic en ella para copiarla.

Los cambios esperan en la página hasta que pulses **Guardar**. Antes no se escribe nada, y salir de la página con cambios sin guardar pregunta primero. Tras guardar, el farmeo o el impulso de horas en marcha a los que afecten los ajustes cambiados se pausan unos cinco segundos y siguen desde el mismo juego con los nuevos valores; los ajustes que no afectan a una tarea en marcha se aplican al instante. **Restablecer** carga los valores predeterminados en la página y también espera a Guardar; mantiene el idioma de la aplicación.

El tema (Automático, VantaBlack, VantaWhite) está en General y se aplica también a la pantalla de inicio de sesión. Automático es VantaBlack. Ambos son las paletas de los esquemas del mismo nombre de Vantagraph. **Escala de la interfaz** (de 80 a 150 por ciento, 100 por defecto) agranda o reduce toda la interfaz; Ctrl + / - / 0 también la cambian, y la ventana del primer inicio la pregunta. Si la ventana es demasiado pequeña para el diseño a la escala elegida, la escala se reduce a lo que cabe. El texto tenue se lee a 4,5 : 1 o más sobre su fondo en todos los temas, ningún texto es menor de 11 píxeles y se siguen los temas de contraste de Windows (colores forzados).

Los interruptores y el menú lateral funcionan con el teclado: Tab pasa de uno a otro, Enter o Espacio acciona uno, y un lector de pantalla los anuncia como interruptores y botones, con la página abierta marcada como la actual.

La densidad de la interfaz es Automática por defecto: pasa a compacta mientras la ventana es baja (menos de unos 720 píxeles) y vuelve a ser cómoda cuando la haces más alta. El menú lateral se cierra solo en una ventana de menos de 1000 píxeles de ancho, y la ventana recuerda su tamaño, su posición y si estaba maximizada. En una ventana de menos de 900 píxeles de ancho las páginas se reordenan y se apilan en vez de encogerse, así que el texto conserva su tamaño real: con el ancho de un teléfono, Resumen pone la actividad reciente encima de la tarea activa, Logros pone los detalles encima de la lista y la barra superior deja solo el avatar de la cuenta. Por debajo de 640 x 560 píxeles (la pantalla de inicio de sesión, 900 x 640) toda la página se escala para caber, de modo que incluso la ventana más pequeña, 480 x 420, muestra todos los botones. Una ventana mayor de 2560 x 1440 (una pantalla 4K con la escala del sistema al 100 %) muestra la página más grande, hasta el 150 por ciento.

**Forma de la ventana** (en General) da a la ventana una proporción con el mayor tamaño que cabe con holgura en la pantalla: 16:9, 16:10 o 4:3 para una pantalla horizontal, 1:1 para una ventana cuadrada, 3:4 para una pantalla vertical y 9:16 para una pantalla auxiliar del tamaño de un teléfono. Se aplica en cuanto la eliges, sin Guardar. Al cambiar el tamaño desde un borde, la ventana se mantiene entre 9:21 y 21:9; maximizada no tiene límite.

En **Módulos** puedes desactivar páginas (cromos, horas, inventario, Modo realista, logros, claves, chat) y subir o bajar las demás. Una página desactivada desaparece del menú, del resumen y de la barra superior, no se puede abrir y no pide nada a Steam; las tareas programadas siguen en segundo plano según sus ajustes. El **modo de rendimiento** es Automático, Completo o Ligero. Ligero quita animaciones, transiciones, desenfoque y sombras; Automático lo activa cuando el sistema pide menos movimiento o el equipo es modesto, y **Ajustar para este equipo** elige un modo según los núcleos y la memoria que encuentra. La primera vez que arranca, la app pregunta qué páginas quieres. Un inventario largo se dibuja en segundo plano, así que la página sigue siendo usable mientras aparecen 3000 filas. Otras dos tarjetas desactivan funciones pequeñas (el cuadro de actividad del resumen, las estrellas de favoritos, los botones Mis anuncios y Exportar CSV, el selector de los inventarios de otros juegos) y elementos de la barra superior (el cuadro de búsqueda y los botones de notificaciones y de actualización); los botones de ajustes y de cuenta siempre se quedan.

### Chat

Se abre desde el botón Chat de arriba a la derecha, no desde el menú lateral. A la izquierda los amigos, con los conectados primero; a la derecha la conversación (al abrirla se cargan los últimos 50 mensajes). Enter envía, Shift+Enter salta de línea. Los no leídos aparecen en la fila del amigo y en el botón de la barra superior.

---

## 🧩 Referencia de funciones

### Farmeo de cromos

En cuentas con caídas de cromos restringidas, Steam no suelta cromos hasta que un juego supera cierto tiempo total, normalmente **dos horas** (Ajustes > Farmeo de cromos > **Umbral de caída de cromos**). Se informa de que algunas cuentas antiguas no tienen esa restricción y reciben cromos en los primeros minutos; en ese caso pon el umbral a 0. No es una regla fija para todos, pruébalo en tu cuenta. Todos los modos menos uno ignoran ese hecho y simplemente ejecutan juegos; el **modo Rápido** lo tiene en cuenta y sube por encima del umbral los juegos que aún están por debajo antes de empezar a rotar.

En todos los modos salvo Rápido se ejecuta un juego cada vez durante el **Tiempo por juego** que fijes (Ajustes > Farmeo de cromos, 5 minutos por defecto; el temporizador de la página de farmeo parte de ese valor y se puede cambiar en cada ejecución) y luego toma el relevo el siguiente. Un juego sin cromos pendientes sale de la cola y el siguiente empieza de inmediato. Cuando ningún juego de la cola tiene cromos, o **Pasar al siguiente al terminar un juego** está desactivado y se acaba el tiempo del juego actual o sus cromos, el farmeo se detiene y explica por qué en lugar de reiniciar el último juego. El farmeo y el impulsor de horas pueden funcionar a la vez: cada uno mantiene sus propios juegos y Steam ve ambos, hasta su límite de 32.

El **modo Rápido** funciona en dos fases. Primero el calentamiento: los juegos por debajo del umbral (`fastMinPlaytimeMin`, 120 minutos) se abren juntos, en grupos de hasta **Máx. juegos a la vez**, y siguen abiertos hasta que todo el grupo lo ha superado, porque Steam acredita tiempo a todos los juegos abiertos a la vez. Después, cada juego que aún tiene cromos permanece abierto a la vez, hasta el mismo límite, y la aplicación cambia el juego destacado cada 90 a 120 segundos, con un intervalo aleatorio cada vez.

Los modos:

| Modo | Qué hace |
|---|---|
| Uno por uno | Un juego cada vez, en el orden de la lista |
| Más cromos | Primero los juegos con más cromos pendientes |
| Menos cromos | Primero los juegos más cerca de terminar |
| Menos jugados primero | Uno por uno, primero el juego con menos tiempo jugado |
| Más jugados primero | Uno por uno, primero el juego con más tiempo jugado |
| Prioridad | Tu propio orden |
| Rápido | Calentamiento de los juegos por debajo del umbral y luego todos abiertos a la vez con un juego destacado que rota |

Los cromos no llegan según un horario y Steam no envía ningún evento de "ha caído un cromo". La aplicación vuelve a leer las páginas de insignias de cada cuenta cada tres minutos y reporta la diferencia honesta del total de cromos restantes en lugar de un contador inventado.

**Lista negra.** El botón rojo de una fila de la cola pone el juego en la lista negra: no se farmea nunca, ni a mano ni por la programación, hasta que lo quites en la pestaña **Lista negra**. La lista pertenece a la cuenta y, a diferencia del resto del estado de la cola, no caduca con el período de retención; los juegos que quitaste de la cola antes de la 1.4.5 pasaron automáticamente a la lista negra.

**Cuando se obtienen todos los cromos** también puede ser **Iniciar el impulso de horas**: arranca la lista de impulso de horas recordada de la cuenta, limitada por **Máx. juegos a la vez**. Con la lista vacía no empieza nada y el registro de actividad lo indica.

**Plazo de reembolso.** Con **Omitir juegos en el plazo de reembolso** activado (página Farmeo de cromos, o Ajustes > Farmeo de cromos), los juegos comprados en los últimos 14 días y jugados menos de 2 horas quedan fuera de la cola: Steam mantiene el derecho a reembolso hasta ese límite de horas y farmear cromos lo terminaría. La fecha de compra se lee de los registros de licencias de Steam; si no se puede leer, no se omite ningún juego. La programación usa el mismo filtro.

### Impulsor de horas

Ejecuta hasta 32 juegos a la vez. Steam cuenta el tiempo de cada juego abierto por separado, así que 32 juegos abiertos durante una hora son 32 horas de tiempo jugado. El **Modo secuencial** (un interruptor de la página) recorre en cambio la cola juego a juego, con la duración fijada aplicada a cada uno, así que ahí no se puede elegir ∞ y no se usa la sincronización de horas.

**La sincronización de horas** lleva una selección hasta el mismo total. Dos métodos:

- **Todos a la vez** - todos los juegos seleccionados corren simultáneamente y van saliendo según alcanzan el objetivo. La ruta más rápida posible: el trabajo entero dura lo que tarde el juego más rezagado.
- **Uno por uno** - el juego más rezagado avanza solo, y cuando alcanza al siguiente continúan juntos. Más lento, pero los juegos se mantienen a la par por el camino.

Las barras de progreso comparten una línea temporal: una barra es uno menos el tiempo restante del juego dividido entre la duración del trabajo completo. Un juego que termina a las cuatro horas de una tanda de treinta y cinco empieza casi lleno; uno que corre hasta el final empieza vacío. Cada uno llega al 100% exactamente cuando alcanza su objetivo.

**Igualar tiempos** (página Impulsor de horas) sube los juegos seleccionados a un total común. El objetivo **El más alto de los seleccionados** necesita dos o más juegos seleccionados: con un solo juego no hay nada que igualar, así que la duración y el límite siguen siendo tuyos. Un objetivo de horas manual o el más alto de la biblioteca sí funciona con un juego. Con **Todos a la vez**, todos los juegos seleccionados corren juntos, hasta los 32 de Steam, diga lo que diga **Límite simultáneo**, y el juego que llega al objetivo sale de la lista; **Uno por uno** sube solo al juego más atrasado y deja entrar al siguiente cuando lo alcanza. El interruptor viene activado por defecto.

### Logros

Los logros se leen y se escriben por el protocolo, no raspando tu perfil público. Que el perfil sea privado no cambia nada.

Hay dos categorías intocables, y la aplicación detecta ambas desde el esquema en vez de fallar una y otra vez:

- **Los logros protegidos** los escribe el servidor del juego. Steam rechaza a cualquier cliente que lo intente.
- **Los juegos sin estadísticas por este protocolo** (algunos títulos multijugador grandes) reportan `0 / N`. Eso es correcto, no un fallo.

Algunos juegos solo aceptan escrituras de logros mientras el juego está abierto. La aplicación abre el juego para la escritura y luego restaura lo que estuviera corriendo antes.

**Desbloquear y bloquear en lote** actúan sobre los logros seleccionados, o sobre todo lo que muestra el filtro actual si no hay selección. Siempre se envían uno a uno según el **Intervalo de desbloqueo** (Ajustes > Logros), nunca de golpe. Con el **Modo seguro** activado, cada espera varía al azar hasta un 40 % en ambos sentidos, o entre el 40 % y el 160 % del intervalo con **Repartir los desbloqueos en el tiempo**; con el modo seguro desactivado el intervalo es exacto. La confirmación muestra el intervalo y el tiempo total estimado, un lote se detiene tras tres fallos seguidos, y al terminar la aplicación vuelve a leer el juego desde Steam y corrige las marcas que Steam no guardó realmente. Un desbloqueo individual pregunta antes, salvo que marques No volver a preguntar (**Pedir confirmación en cambios individuales** en Ajustes lo reactiva); los lotes siempre preguntan. La rareza sigue el porcentaje global de desbloqueo de Steam en cinco niveles: menos del 1 % Legendario, menos del 5 % Ultra raro, menos del 10 % Raro, menos del 25 % Poco común, el resto Común. Las opciones de intervalo son 15, 30 y 45 segundos, 1, 2, 5, 10 y 30 minutos, y 1 hora. Mientras se farmean cromos, **Desbloquear logros** actúa como máximo una vez por minuto, así que los valores más cortos se comportan como 1 minuto.

### Modo realista

Va desbloqueando los logros de un juego a lo largo de la sesión, del más común al más raro. Con **Jugar los juegos a la vez** activado (por defecto), los juegos de la cola están abiertos juntos, de cinco en cinco: cada juego de un grupo tiene todo el tiempo de su grupo, y los grupos van uno tras otro. Desactivado, los juegos van uno detrás de otro. La razón es el rastro que deja: cientos de logros apareciendo en un minuto se ven a la legua en un perfil y en sitios de terceros.

**El tiempo de completado al 100%** es el número sobre el que se construye toda la página: cuántas horas cuesta terminar este juego con todos sus logros. Introdúcelo y queda recordado para ese juego. Déjalo vacío y se estima a partir del tipo de juego, pero esa estimación es tu propio tiempo jugado multiplicado por un factor, así que se infla en juegos que has jugado mucho.

**El número objetivo** y **la duración** se planifican juntos, con el mismo código que ejecuta la sesión, así que los números de los campos son los que se ejecutan. Con **Fijar la duración según los ajustes** activado y sin una duración escrita a mano, el objetivo es todo lo que queda y la sesión dura lo que necesitaría un jugador real: el tiempo de finalización al 100 %, por la proporción de logros que se desbloquearán, por la dificultad (normal es el propio tiempo de finalización), limitado entre 15 minutos y 999 horas. Un juego que se tarda 60 horas en completar recibe 60 horas para todos sus logros; con varios juegos en la cola, la duración es la suma de los juegos, cada uno con su propio tiempo de finalización. Si escribes una duración, se mantiene, y el objetivo pasa a ser lo que ganaría un jugador real en ese tiempo: lo que ya debería estar desbloqueado a tu tiempo de juego menos lo que realmente lo está, más la parte que corresponde a esas horas. El panel desglosa la aritmética para que puedas comprobarla. La dificultad sigue lo que tardan los jugadores reales, según datos de HowLongToBeat de 47 juegos: Fácil es un jugador rápido (alrededor de 0,7 del tiempo, algo menos en un juego largo: 12 horas pasan a 9, 300 a 196), Normal es el tiempo mismo, y Difícil y Muy difícil son jugadores que se toman su tiempo (Difícil entre 1,3 y 1,4 veces el tiempo, Muy difícil 1,9 veces en un juego corto y 1,6 en uno largo).

**El modelo de distribución** da forma al espaciado. Lineal es uniforme, exponencial carga la mano al principio como se ven las primeras horas de un jugador real, y Pareto pone la mayoría en el primer quinto.

**El ritmo** está ponderado por rareza. Solo los logros por debajo del 5% esperan notablemente más; todo lo que está por encima mantiene un compás uniforme y rápido. Un juego jugado más allá de su tiempo de completado comprime todo el calendario, porque ya no queda curva de aprendizaje que imitar.

**Los juegos sin logros** se retiran de la cola en cuanto se descubre, se anotan en `cache/no-achievements.json` y no se vuelven a ofrecer en esta página. La lista de juegos solo ofrece los que Steam marca como juegos con logros; esa marca no siempre acierta, así que la petición del esquema tiene la última palabra. Un juego sin nada por desbloquear también sale de la cola: cuando una ejecución desbloquea su último logro o un plan lo encuentra terminado.

Con **Intervalos aleatorios**, los intervalos varían hasta un 40 % en ambos sentidos y nunca bajan de tres segundos. Con varios juegos en la cola, el tiempo restante se reparte según el número de logros y la cola avanza sola si **Iniciar la cola automáticamente** está activado. Si se acaba el tiempo con logros pendientes, la ejecución se detiene e indica cuántos no se desbloquearon en lugar de forzarlos; un farmeo de cromos que se hubiera pausado para ella se reanuda después.

**Programación.** Con **Programación del Modo realista** activada (Ajustes > Logros), el Modo realista empieza solo dentro de su propio horario en cada cuenta conectada, repitiendo el último inicio hecho a mano en esa cuenta (juegos, duración, opciones). La ejecución se recorta a lo que queda del horario y se detiene cuando termina. Una cuenta con otra tarea en marcha se deja en paz, una ejecución iniciada a mano nunca se detiene y una cuenta sin inicio guardado recibe una nota en el registro de actividad.

### Inventario y mercado

El valor de un artículo es la **mediana ponderada por cantidad de las ventas realizadas**, no el anuncio activo más barato. Que alguien publique un cromo a 999.999 no lo mueve.

Los precios llegan en la **moneda de la cartera** de tu cuenta y se muestran exactamente como llegan. No hay conversión, deliberadamente: convertir significaría inventarse un tipo de cambio.

El precio y la media de ventas se obtienen **por artículo, juntos**, y después la cola pasa al siguiente. Ambos comparten el único presupuesto de mercado de Steam, y el límite se cuenta en peticiones, no en artículos; la aplicación envía 18 peticiones y espera el enfriamiento de Steam, de unos 32 segundos. El intervalo entre peticiones está en Ajustes > Avanzado y datos; la tolerancia de Steam varía según la cuenta.

**Vender.** Tú eliges el precio que paga el comprador; lo que recibes lo calcula el propio script de comisiones de Steam (descargado de Steam y ejecutado en una ventana aislada), así que ambos coinciden con lo que mostraría la web de Steam. La venta en lote se detiene cuando Steam indica un límite o rechaza dos anuncios seguidos, y el diálogo cita el motivo de Steam: las cuentas nuevas pueden detenerse tras 10-15 anuncios, las antiguas publican 80 o más. Los artículos que Steam dice que ahora no se pueden publicar (por ejemplo, los que ya tienen un anuncio pendiente) no detienen la ejecución: se omiten y se cuentan. **Tamaño del lote** y **Espera entre lotes** (Ajustes > Mercado) dividen una venta grande; el siguiente lote empieza solo tras la espera. Con el autenticador móvil activado, cada anuncio sigue necesitando confirmación en la aplicación de Steam.

**Alerta de bajada de precio.** Cuando el anuncio más barato de un objeto queda al menos el **Umbral de bajada de precio** (10 % por defecto) por debajo de la media de 24 horas de Steam, se marca con un ▼ rojo, la confirmación de venta avisa en rojo y, con la alerta activada, recibes una notificación como mucho una vez al día por objeto.

**Mis anuncios.** El botón de la parte superior de la página lista tus anuncios activos del mercado, los pendientes de confirmación y los retenidos, con el precio que paga el comprador y lo que recibes. Selecciona anuncios activos y retíralos; los objetos vuelven a tu inventario y este se vuelve a leer. Los anuncios pendientes de confirmación se confirman o cancelan en la aplicación de Steam, y los retenidos vuelven solos cuando termina la retención.

**Los sobres de refuerzo y las gemas** tienen tipos propios. Un sobre de refuerzo se puede abrir desde el panel de detalle; los cromos que salen se añaden al inventario. Abrir un sobre es permanente.

**Exportar CSV.** El botón de la parte superior escribe los objetos que muestra la página (el filtro actual o todos) en un archivo CSV que eliges: nombre, juego, tipo, cantidad, vendible en el mercado, intercambiable, el precio más bajo y la mediana ya obtenidos, el valor unitario y el valor del montón. Los precios no se obtienen para la exportación, así que obténlos antes si los quieres en el archivo. Los nombres de las columnas siempre están en inglés y un nombre que empieza como una fórmula se marca con un apóstrofo para que una hoja de cálculo no lo ejecute.

**Inventarios de otros juegos.** El selector del principio de la barra de filtros lista los juegos en los que la cuenta tiene objetos, leídos de la página de inventario. Elige uno y su mochila se carga en la misma tabla: los filtros de tipo y de juego se apartan, y los precios, el historial de ventas, el libro de órdenes, la venta y la exportación CSV funcionan como con los objetos de Steam; un doble clic abre la página de mercado del propio objeto. Lo que se leyó se conserva hasta que vendes o actualizas, así que ir y volver no cuesta ninguna solicitud. Los precios se obtienen con el botón y no por su cuenta, porque una mochila puede tener cientos de tipos de objeto y Steam permite unas 20 solicitudes en 30 segundos. Los objetos de un juego se valoran solo por el nombre, así que el desgaste (float), el patrón y las pegatinas no forman parte del precio; comprueba en Steam el precio de los objetos caros, la pregunta de venta lo advierte. Un inventario de más de 2000 objetos se lee página a página, y si Steam rechaza una página posterior se muestra la parte leída con un aviso. Steam no bloquea estos objetos; el selector se puede desactivar en Ajustes > Módulos.

### Claves de producto

Las claves entran en una cola por cuenta que funciona en segundo plano. Se acepta una clave con la forma habitual de tres a seis grupos de cuatro a seis letras mayúsculas o cifras separados por guiones; la línea puede llevar un nombre de juego antes de la clave. Las claves que ya están en la cola o en los resultados se omiten. Tras cada respuesta hay una breve pausa, y cuando Steam indica que se probaron demasiadas claves, toda la cola espera una hora. Una clave que Steam rechaza no se reintenta; una clave cuya respuesta no llegó (sin conexión, tiempo agotado) se queda en la cola y se prueba de nuevo enseguida. Se guardan los 1000 resultados más recientes. Las claves ya poseídas no se reenvían a tus otras cuentas.

**Reenviar claves ya poseídas.** Con **Reenviar claves ya poseídas** activado (página Claves), una clave que la cuenta ya tiene se prueba en la siguiente cuenta conectada que no la haya visto, y así sucesivamente, para no desperdiciar una clave de sobra; el resultado muestra adónde fue. **Juegos gratuitos:** un enlace de la tienda de Steam de un juego gratuito (o `app/123`) en una línea propia pide a Steam la licencia gratuita de esa aplicación; el resultado indica si se añadió a la cuenta o no se concedió licencia (ya la tenía o no es gratuito).

### Vista familiar

Si la cuenta de Steam usa la Vista familiar, Steam no sirve páginas web hasta que se introduce el PIN, y las páginas de inventario, mercado e insignias no cargan. Introduce el PIN en Ajustes > Privacidad y seguridad > **PIN de Vista familiar** y SteamEdge desbloquea con él cada nueva sesión web. El PIN se guarda como texto plano en el archivo de la cuenta bajo `settings/accounts/` y no entra en las copias exportadas. Se cifra si **Cifrar los tokens de inicio de sesión** está activado.

### Programación del farmeo de cromos

Con **Programación del farmeo de cromos** activada (Ajustes > Farmeo de cromos), el farmeo empieza solo en cada cuenta conectada cuando se abre el horario, y las tareas que inició se detienen cuando termina. El horario puede pasar de medianoche, por ejemplo 22:00 - 07:00. La cola se arma como en un inicio manual: tu **Modo de prioridad predeterminado**, los juegos que quitaste de la cola, **Omitir juegos nunca jugados** y **Tiempo por juego**.

La programación nunca detiene una tarea que iniciaste a mano, y una cuenta se inicia como máximo una vez por horario: si la detienes a mano dentro del horario, sigue detenida hasta el siguiente. Solo se inician las cuentas conectadas; la programación no inicia sesión por nadie.

### Navegación rápida

**Ctrl+K** abre la paleta de comandos: escribe para encontrar una página, una sección de los ajustes, un ajuste concreto, otra cuenta o una acción de la página abierta (Iniciar o Detener, por ejemplo) y pulsa Enter. Las flechas recorren la lista y Esc la cierra. **Ctrl+1** a **Ctrl+7** abren las páginas del menú lateral en el orden en que se muestran (si una página está desactivada, los números se corren), **Ctrl+8** abre el chat si está activado y **Ctrl+9** abre los ajustes. **?** o **Ctrl+/** lista los atajos con los números actuales. Los atajos esperan mientras haya una ventana de pregunta abierta.

En los ajustes, el cuadro **Buscar en los ajustes** sobre las secciones encuentra un ajuste concreto por su nombre o por lo que dice su ayuda, abre su sección e ilumina la fila. Una sección con cambios sin guardar lleva un punto; tras Guardar, las secciones guardadas muestran una marca unos segundos y se nombran en el mensaje.

### Reanudar tareas sin terminar

Una tarea que está en marcha cuando la app termina (el PC se apaga, la app se cierra, falla) se guarda en `settings/resume.json`, y cuando la cuenta se conecta en el siguiente inicio continúa donde lo dejó: un farmeo de cromos en su juego y su minuto, un impulso de horas (todos a la vez o uno a uno) con el tiempo que le quedaba, una ejecución del Modo realista con lo que quedaba de su objetivo durante el tiempo restante. El tiempo con la app parada no cuenta: un impulso al que le quedaban tres horas vuelve a tener tres horas. Un impulso que sincroniza horas vuelve a leer los tiempos de juego, porque se movieron mientras corría. El archivo se escribe al empezar o terminar una tarea y cada medio minuto mientras haya una en marcha, así que un corte de luz pierde como mucho medio minuto.

Las tareas que detuviste a mano o que terminaron no se reanudan. Las que inició el programador se dejan al programador (él las inicia dentro de su rango horario) y una entrada de más de una semana se descarta. Si inicias algo en la cuenta antes de que la página esté lista, la entrada antigua se descarta. El registro de actividad y una notificación dicen cuántas tareas volvieron. Se desactiva en Ajustes > General > **Reanudar al iniciar las tareas sin terminar**; el archivo se elimina entonces.

### Protección de los tokens de inicio de sesión

Los tokens de inicio de sesión guardados en `settings/accounts.json` y `settings/session.json` son texto plano por defecto. Con **Cifrar los tokens de inicio de sesión** activado (Ajustes > Privacidad y seguridad) se guardan cifrados con Windows DPAPI, de modo que una copia de la carpeta no sirve en otro equipo ni con otro usuario de Windows. Al activarlo se reescriben los dos archivos a la vez y se borran las copias `.bak` que aún tenían el texto plano; al desactivarlo se vuelve a escribir texto plano. Los tokens cifrados se leen sea cual sea el ajuste, así que no se pierde nada en ningún sentido.

La contrapartida: si mueves la carpeta a otro equipo o usuario de Windows, o reinstalas Windows, esas cuentas necesitan iniciar sesión de nuevo. El PIN de Vista familiar y la dirección del proxy (puede incluir una contraseña) en `settings/accounts/<steamID>.json` se cifran de la misma forma.

### Proxy

Cada cuenta puede tener su propio proxy en Ajustes > Privacidad y seguridad > **Servidor proxy**: `http://host:puerto`, `https://host:puerto` o `socks5://host:puerto`, con `usuario:contraseña@` delante del host si pide credenciales. La conexión de Steam de la cuenta y sus solicitudes de mercado, inventario y claves pasan por él, y con SOCKS5 el proxy resuelve los nombres de host. Si el proxy no responde, la cuenta no se conecta; nunca recurre a una conexión directa. Un cambio se aplica cuando la cuenta se vuelve a conectar.

Mientras la cuenta está en pantalla, también pasan por él las imágenes de las páginas, la descarga del script de comisiones y la comprobación de actualizaciones, mediante un pequeño proxy en 127.0.0.1 que sigue hacia tu proxy con su inicio de sesión (así un inicio de sesión SOCKS5 también sirve para las imágenes). El inicio de sesión tiene su propio ajuste **Servidor proxy para iniciar sesión**, porque el proxy de una cuenta solo se conoce cuando ya ha iniciado sesión; esa dirección se guarda como texto plano en `settings/settings.json` y no entra en la exportación de ajustes.

### Juegos favoritos

La estrella de un juego en la biblioteca del Impulsor de horas, en la lista de juegos de Logros y en la búsqueda del Modo realista lo pone al principio de esas listas, y en el Modo realista una búsqueda vacía muestra tus juegos con estrella. Los favoritos pertenecen a la cuenta.

### Chat

Los mensajes de amigos van por el mismo protocolo de red que todo lo demás, sin cliente de Steam de por medio. Abrir una conversación la marca como leída en Steam, y la persona a la que escribes ve el indicador de escritura.

**Los chats de grupo quedan fuera.** Son un concepto aparte en el protocolo (chat room groups) y piden una pantalla propia.

### Varias cuentas

Se pueden conectar varias cuentas a la vez. Cada una mantiene su propio motor, sus propias colas y su propio archivo de datos. Cambiar de cuenta no reinicia la aplicación ni interrumpe lo que están haciendo las demás. Las copias de seguridad exportadas desde Ajustes incluyen las estadísticas, la lista del impulsor de horas y la cola y preajustes del Modo realista de cada cuenta.

### Conexión

Cuando se cae la conexión, SteamEdge se reconecta solo y las tareas en marcha continúan donde estaban. **Reconectar si se pierde la conexión** (Ajustes > Avanzado y datos) fija el límite: sin límite, 10 intentos, 3 intentos o desactivado. 10 o 3 es el número de intentos rápidos: después no se rinde, sigue intentándolo cada cinco minutos, y al momento cuando el equipo despierta. Si Steam cierra la sesión definitivamente, por ejemplo porque la cuenta inició sesión en otro lugar, los intentos se detienen y un aviso ofrece un botón para reconectar. Si Steam ya no acepta el inicio de sesión guardado (cambio de contraseña, *cerrar sesión en todos los demás dispositivos*, un token revocado), SteamEdge deja de intentarlo con esa cuenta y muestra un botón **Iniciar sesión** en la lista de cuentas y en el aviso. Abre una pequeña ventana de inicio de sesión solo para esa cuenta; después la cuenta se conecta con su cola, sus estadísticas y sus ajustes como estaban, y sus tareas en marcha vuelven a empezar.

---

## ⚙️ Referencia de configuración

Los ajustes viven en `settings/settings.json`. La mayoría de las claves de abajo son controles de la página de Ajustes; las propias de una tarea (duración y método de sincronización del impulsor de horas, valores del Modo realista) están en la página de su función. Las claves marcadas con * no tienen ningún control y solo se cambian editando el archivo con la aplicación cerrada. Las tablas recogen las claves que conviene conocer; el resto son los demás controles de esas páginas, y el archivo se reescribe cada vez que pulsas Guardar.

### General

| Clave | Por defecto | Qué hace |
|---|---|---|
| `language` | `en` | Idioma de la interfaz: `tr`, `en`, `de`, `es`, `zh`, `ru` |
| `autoLaunch` | `false` | Arrancar con Windows |
| `startInTray` | `true` | Cuando Windows arranca la app (`autoLaunch`), la ventana no se abre y la app funciona en la bandeja; si la arrancas tú, la ventana siempre se abre |
| `theme` | `auto` | Tema de color: `auto` (VantaBlack), `dark` (VantaBlack), `white` (VantaWhite) |
| `density` | `auto` | Espaciado y altura de fila: `auto` (compacto mientras la ventana es baja), `comfortable`, `compact` |
| `uiScale` | `100` | Escala de la interfaz en porcentaje: `80`, `90`, `100`, `110`, `125`, `150`. Una ventana demasiado pequeña para el diseño a esa escala la reduce a lo que cabe. En una ventana mayor de 2560 x 1440 la página crece además hasta 1,5 veces |
| `perfMode` | `auto` | Rendimiento: `auto`, `full`, `light` (sin animaciones, desenfoque ni sombras) |
| `moduleCard`, `moduleInventory`, `moduleHours`, `moduleRealistic`, `moduleAchievements`, `moduleKeys`, `moduleChat` | `true` | Si la página está en uso. Una página desactivada sale del menú y no hace ninguna petición a Steam |
| `navOrder` | `overview,card,inventory,hours,realistic,achievements,keys` | Orden del menú lateral |
| `featFeed`, `featFavorites`, `featListings`, `featCsv`, `featOtherGames` | `true` | Funciones pequeñas que se pueden desactivar: el cuadro de actividad del resumen, las estrellas de favoritos, Mis anuncios, Exportar CSV, los inventarios de otros juegos |
| `topSearch`, `topNotif`, `topUpdate` | `true` | Elementos de la barra superior que se pueden desactivar: el cuadro de búsqueda y los botones de notificaciones y de actualización |
| `preventSleep` | `false` | Impide que el equipo se suspenda mientras funcionan el farmeo, el impulso de horas o el Modo realista. La pantalla puede apagarse y bloquearse igualmente |
| `resumeJobs` | `true` | Las tareas que estaban en marcha cuando la app terminó vuelven a empezar donde se quedaron (farmeo de cromos, impulso de horas, Modo realista) |
| `gpuComposition` | `false` | Componer la ventana en la tarjeta gráfica (`true`) o en el procesador (`false`: 9 MB de memoria de vídeo en lugar de 67 y la tarjeta queda para un juego). Requiere reiniciar |
| `lowMemory` | `true` | Ejecutar el código de gráficos y de red dentro del proceso principal: dos procesos menos y unos 100 MB menos de memoria. Desactívalo si ves gráficos deformados o cierres repentinos. Requiere reiniciar |

### Farmeo de cromos

| Clave | Por defecto | Qué hace |
|---|---|---|
| `autoNextGame` | `true` | Pasa al siguiente juego cuando uno termina. Desactivado: el farmeo se detiene tras el juego actual |
| `farmSkipUnplayed` | `false` | Deja fuera de la cola los juegos sin tiempo de juego registrado |
| `keyForwardOwned` | `false` | Probar una clave que la cuenta ya tiene en la siguiente cuenta conectada |
| `farmSkipRecent` | `false` | Dejar fuera los juegos comprados en los últimos 14 días y jugados menos de 2 horas |
| `farmFinishedAction` | `none` | `none` o `exit`: cierra la aplicación 20 segundos después de obtener todos los cromos, si no hay otra tarea en marcha. O `boost`: iniciar la lista de impulso de horas recordada de la cuenta. |
| `farmScheduleEnabled` | `false` | Iniciar el farmeo de cromos solo dentro del horario de abajo |
| `farmScheduleFrom` | `22:00` | Inicio del horario |
| `farmScheduleTo` | `07:00` | Fin del horario. Si el fin es anterior al inicio, el horario pasa de medianoche |
| `farmExcluded` | vacío | Lista negra del farmeo de cromos (app ids). Se guarda por cuenta, no caduca, no se exporta |
| `cardMaxGames` | `32` | Juegos abiertos a la vez |
| `farmMaxMinutes` | `5` | Minutos que funciona cada juego antes de que tome el relevo el siguiente. El modo Rápido marca su propio ritmo |
| `fastMinPlaytimeMin` | `120` | Umbral de caída de cromos en minutos. El modo Rápido sube primero por encima los juegos que están por debajo y luego rota todos. `0` omite el calentamiento |

### Mercado

| Clave | Por defecto | Qué hace |
|---|---|---|
| `priceRefreshHours`* | `24` | Cuánto sigue siendo fresco un precio obtenido |
| `historyRefreshHours`* | `72` | Cuánto sigue siendo fresca una media de ventas |
| `fetchAvgWithPrice` | `true` | Obtener la media en la misma pasada que el precio. Desactivado significa una petición por artículo y medias solo mediante el botón Media |
| `bookDepth` | `5` | Filas del libro de órdenes en el panel de detalle |
| `bulkSellLimit` | `50` | La venta en lote se divide en lotes de este número de objetos. `0` publica hasta que Steam lo detenga |
| `sellBatchWaitMin` | `5` | Minutos de espera entre lotes. El siguiente lote empieza solo |
| `priceDropThreshold` | `10` | Porcentaje por debajo de la media de 24 horas de Steam que cuenta como bajada de precio |

### Impulsor de horas

| Clave | Por defecto | Qué hace |
|---|---|---|
| `boostMaxGames` | `32` | Juegos abiertos a la vez. No se usa mientras corre la igualación de horas: ella abre hasta 32 por sí sola |
| `boostSync` | `true` | Sube la selección a un total común. El objetivo `highest` solo se aplica con dos o más juegos seleccionados |
| `boostDurationSec` | `3600` | Duración de la sesión |
| `boostSyncMode` | `highest` | Objetivo: el `highest` seleccionado, horas `manual`, o el más alto de la `library` |
| `boostSyncStrategy` | `parallel` | `parallel` es todos a la vez, `staged` es uno por uno |
| `boostAutoRestart` | `false` | Volver a lanzar la cola cuando acaba la sesión |
| `rememberBoostList` | `true` | Conservar la selección entre sesiones |
| `pauseFarmOnBoost` | `false` | Pausa el farmeo mientras funcionan el impulsor de horas o el Modo realista y luego sigue donde estaba |
| `favoriteGames` | vacío | Juegos con estrella de la cuenta, mostrados primero en las listas de Impulsor de horas, Logros y Modo realista. Se guarda por cuenta, no se exporta |

### Modo realista

| Clave | Por defecto | Qué hace |
|---|---|---|
| `grDurationSec` | `7200` | Duración de la sesión |
| `grModel` | `linear` | Modelo de distribución |
| `grTcGame` | `{}` | Tiempo de completado al 100% por juego, en horas |
| `grCatchUp` | `true` | Comprimir el atraso acumulado al principio de la sesión |
| `grSpeed` | `1` | Multiplicador de velocidad para todo el calendario |
| `grUltraMultiplier` | `3` | Cuánto más esperan los logros por debajo del 5% |
| `grCatchUpShare` | `20` | Porcentaje de la sesión que se lleva la ráfaga de recuperación |
| `grFinishedRatio` | `50` | Cuánto se comprime el calendario en un juego ya terminado |
| `grKeepHours` | `true` | Seguir acumulando horas cuando terminen los desbloqueos |
| `grParallel` | `true` | Juega los juegos de la cola a la vez, de cinco en cinco (cada juego de un grupo tiene todo el tiempo del grupo, que dura lo que su juego más largo); desactivado, van uno tras otro |
| `grSkipUltraRare` | `false` | Saltarse por completo los logros por debajo del 5% |
| `grScheduleEnabled` | `false` | Iniciar el Modo realista solo dentro del horario de abajo, repitiendo el último inicio de la cuenta |
| `grScheduleFrom` | `22:00` | Inicio del horario |
| `grScheduleTo` | `07:00` | Fin del horario. Si el fin es anterior al inicio, el horario pasa de medianoche |

### Privacidad

| Clave | Por defecto | Qué hace |
|---|---|---|
| `personaState` | `online` | Lo que tus amigos ven en Steam, elegido en la barra superior: `online`, `away` o `invisible`. Se guarda por cuenta y se envía de nuevo en cada inicio de sesión y reconexión |
| `hideGameName` | `false` | Invisible mientras hay un juego abierto, para que no se vea; al cerrarse vuelve la visibilidad elegida |
| `parentalPin` | vacío | PIN de la Vista familiar de Steam de la cuenta, para desbloquear las páginas web. Se guarda por cuenta y nunca se exporta |
| `protectTokens` | `false` | Guardar los tokens de inicio de sesión cifrados con Windows DPAPI. Es propio de este usuario de Windows y equipo, no se exporta |
| `proxyUrl` | vacío | Proxy de la cuenta: `http://`, `https://` o `socks5://`, con `usuario:contraseña@` opcional. La contraseña se guarda en el archivo de la cuenta, cifrada si **Cifrar los tokens de inicio de sesión** está activado. Se guarda por cuenta, no se exporta |
| `loginProxyUrl` | vacío | Proxy por el que pasa el inicio de sesión (`http://`, `https://` o `socks5://`). Texto plano en el archivo de ajustes, no se exporta |

> Ser invisible cambia lo que ven tus amigos. También puede cambiar si Steam te cuenta como jugando, así que pruébalo antes de confiar en ello para una sesión larga.

### Avanzado

| Clave | Por defecto | Qué hace |
|---|---|---|
| `reconnectPolicy` | `unlimited` | Reconexión tras perder la conexión: `unlimited` (sin límite), `10`, `3`, `off` (desactivado) |
| `sessionTimeout` | `never` | Cierra todas las sesiones tras estos minutos sin actividad (30, 120 o 480). Las tareas en marcha no cuentan como inactividad; solo tu propia interacción reinicia el contador. Al cumplirse, todas las cuentas se desconectan, se olvida la sesión activa y se abre la pantalla de inicio de sesión |
| `apiRequestDelayMs` | `350` | Intervalo mínimo entre peticiones al mercado. Más bajo es más rápido pero más cerca del límite de Steam (HTTP 429) |
| `logLevel` | `error` | Qué se escribe en `logs/steamedge.log`: `off`, `error`, `warn`, `info`, `debug`. `off` también detiene `logs/connection.log` |

### Dónde se guardan los ajustes

Los ajustes generales en `settings/settings.json`. Todo lo que pertenece a una cuenta, la selección del impulsor de horas, la cola y los preajustes del Modo realista, el registro de logros y las estadísticas, vive en `settings/accounts/<steamID>.json`. Las cachés van aparte, bajo `cache/`, y se pueden borrar en cualquier momento sin perder configuración. Cada archivo JSON se escribe primero en un archivo temporal y se intercambia de una vez, y la copia anterior intacta se conserva al lado como `.bak`. Si un archivo no se puede leer se usa el `.bak`; si también está dañado, el archivo no se toca, se aparta una copia como `.corrupt`, la aplicación te lo dice al arrancar y los datos afectados empiezan con los valores predeterminados. `stats.json` y `state.json` solo existen en carpetas de versiones antiguas; su contenido pasa al archivo de la cuenta la primera vez y no se vuelven a escribir.

---

## 🔧 Resolución de problemas

### La aplicación se abre y se cierra al instante

Ya hay otra copia en marcha. SteamEdge permite una sola instancia. Busca `SteamEdge.exe` en el Administrador de tareas y ciérralo primero.

### La insignia de cuenta se queda vacía y no carga nada

La sesión de Steam no llegó a levantarse. Aparece un aviso bajo la barra superior cuando la conexión se cae o se está reintentando. Si persiste, comprueba que Steam sea alcanzable y luego mira Ajustes > Avanzado y datos > **Historial de conexión** o `logs/connection.log` para ver el motivo. Si Steam cerró la sesión definitivamente, el aviso lo dice y ofrece un botón para reconectar.

### La venta en lote se detuvo a medias

Steam limita cuántos anuncios puede crear una cuenta, y el límite depende de su antigüedad, nivel y reputación. El diálogo cita lo que devolvió Steam. Confirma los anuncios pendientes en la aplicación de Steam, espera unas horas o elige un **Tamaño del lote** menor con espera entre lotes.

### Dice "quedan 40 cromos" pero solo cayeron unos pocos

En cuentas con caídas de cromos restringidas, los cromos solo caen después de que un juego supere el umbral de caída de cromos (normalmente dos horas de tiempo total), y cada juego tiene su propio número limitado de caídas. Una sesión larga en los otros modos sobre juegos que están todos por debajo de dos horas no produce nada hasta que cruzan el umbral; el modo Rápido primero los sube todos juntos por encima.

### Faltan objetos de Counter-Strike 2 o Dota 2

Elige el juego en el selector del principio de la barra de filtros de la página Inventario y mercado; solo el inventario de Steam se abre por sí solo. Si falta el selector, comprueba que Ajustes > Módulos > Inventarios de otros juegos esté activado y que el juego tenga objetos en la cuenta. Un aviso de que solo se pudo leer una parte del inventario significa que Steam rechazó una página posterior (límite de solicitudes): espera unos minutos y elige el juego de nuevo.

### Los precios muestran un guion, o se rellenan muy despacio

Steam permite unas 20 peticiones de mercado cada 30 segundos por cuenta, compartidas entre precios, medias de ventas y listados. Un inventario grande tarda por diseño. Con `fetchAvgWithPrice` activado cada artículo cuesta dos peticiones, así que un inventario completo tarda el doble, pero no esperas una segunda pasada para las medias.

### Un logro no se desbloquea

O bien está protegido, es decir lo escribe el servidor del juego y ningún cliente puede, o bien el juego no lleva estadísticas por este protocolo. Ambos casos se detectan y se informan en vez de reintentarse. La operación en bloque se detiene tras tres fallos consecutivos y te dice por qué, en lugar de parecer que se ha colgado.

### El Modo realista solo propone uno o dos desbloqueos

El tiempo de completado es demasiado alto. Si se deja vacío se estima a partir de tu tiempo jugado, así que un juego al que has dedicado mucho tiempo se lee como un juego larguísimo. Introduce el tiempo real de completado al 100% en la casilla del panel principal.

### SteamEdge dice que no se pudo leer un archivo

Si un archivo de ajustes o de datos se daña, SteamEdge restaura la copia automática `.bak`. Si esta también está dañada, el archivo se deja tal cual, se aparta una copia junto a él con la extensión `.corrupt`, los datos afectados empiezan con los valores predeterminados y la aplicación te lo indica al arrancar. No se sobrescribe nada, así que puedes devolver el archivo a mano.

### Las páginas de inventario, mercado o insignias quedan vacías en una cuenta con Vista familiar

Steam mantiene bloqueadas las páginas web hasta que se introduce el PIN de la Vista familiar. Escríbelo en Ajustes > Privacidad y seguridad > **PIN de Vista familiar** y vuelve a conectar.

### Una clave vuelve como "Rechazada (código N)"

Steam envió un motivo de rechazo que la aplicación no conoce por su nombre. Los motivos habituales (ya en tu cuenta, bloqueada por región, no válida, ya utilizada, se requiere el juego base) se muestran con su nombre. Prueba la clave en la web de Steam; una clave rechazada no se reintenta.

### Una cuenta dice que su sesión está cifrada para otro usuario de Windows

La carpeta de ajustes se copió a otro equipo o usuario de Windows con **Cifrar los tokens de inicio de sesión** activado. Las claves de cifrado de Windows no se trasladan, así que los tokens guardados no se pueden abrir. Inicia sesión de nuevo en la cuenta; el token nuevo se guarda para el usuario actual.

### Una cuenta pide volver a iniciar sesión

Steam dejó de aceptar el inicio de sesión guardado de esa cuenta, normalmente tras un cambio de contraseña o tras *cerrar sesión en todos los demás dispositivos*. SteamEdge no sigue intentándolo, porque solo acabaría en el límite de peticiones de Steam. Pulsa **Iniciar sesión** en la lista de cuentas o en el aviso y escanea el código QR o escribe la contraseña de esa misma cuenta. No hace falta quitar la cuenta y volver a añadirla; un código QR escaneado con otra cuenta se rechaza.

### Un juego sin cromos pendientes se queda en la cola del farmeo de cromos

Al pulsar **Iniciar**, SteamEdge vuelve a leer la página de insignias, así que un juego cuyos cromos ya han caído todos queda fuera. Durante el farmeo, un juego que falta en dos lecturas completas seguidas de la página de insignias (unos seis minutos) sale de la cola, y el farmeo de cromos termina como completado cuando no queda ningún juego. Una lectura incompleta no quita nada, así que un corte breve de Steam no recorta la cola.

### Recoger un registro para informar de un fallo

Los registros están en la carpeta `logs/`, junto al ejecutable; Ajustes > Avanzado y datos > **Archivo de registro** > Abrir la abre. `steamedge.log` guarda los eventos, `events.log` una línea por cada cambio (visibilidad, juegos, tareas, logros, ajustes), `connection.log` cada caída y regreso de la conexión con Steam, `crash.log` los errores que nada más capturó. Recogen eventos de conexión, decisiones de cola y errores. **No** contiene tu contraseña ni tu token de sesión, así que es seguro adjuntarlo; aun así, échale un vistazo antes de publicarlo. Por defecto solo se escriben errores; pon Ajustes > Avanzado y datos > **Archivo de registro** en **Detallado (depuración)**, reproduce el problema y adjunta los archivos. Cada archivo tiene tope: al pasar de 2 MB (1 MB los otros dos) se aparta como `<nombre>.1` y empieza un archivo nuevo, de modo que siempre se conserva una parte anterior.

---

## ❓ Preguntas frecuentes

<details>
<summary><b>¿Necesita el cliente de Steam?</b></summary>

No, y nunca lo abre.

</details>

<details>
<summary><b>¿Puedo usar varias cuentas a la vez?</b></summary>

Sí. Cada una mantiene su conexión y sus datos, y las cuentas en segundo plano siguen trabajando mientras miras otra.

</details>

<details>
<summary><b>¿Hay actualizador automático?</b></summary>

Sí, desde la 3.0.0. Cuando existe una versión más nueva, la ventana de actualización tiene un botón **Actualizar ahora** y la aplicación descarga, verifica e instala la nueva versión por sí misma. No se descarga nada hasta que lo pulses.

</details>

<details>
<summary><b>¿Por qué está todo en la moneda de mi cartera?</b></summary>

Porque así es como lo envía Steam. Convertir significaría inventarse un tipo de cambio.

</details>

<details>
<summary><b>¿Puedo llevarme mi configuración a otro equipo?</b></summary>

Copia la carpeta (en una copia instalada, la carpeta de instalación). Está todo dentro. Recuerda que `settings/` incluye tu token de sesión, así que cópiala en privado. La sección Copia de seguridad de Ajustes > General también puede exportar ajustes y datos por cuenta a un único archivo, sin el token de sesión. Con **Cifrar los tokens de inicio de sesión** activado, los tokens no se abren en otro equipo ni con otro usuario de Windows; inicia sesión de nuevo allí.

</details>

---

## 📕 Glosario

| Término | Significado |
|---|---|
| **AppID** | El identificador numérico de Steam para un juego, por ejemplo 1091500 para Cyberpunk 2077 |
| **Página de insignia** | La página de Steam que indica cuántas caídas de cromos le quedan a un juego |
| **Caída** | Un cromo concedido por tiempo jugado |
| **market_hash_name** | El nombre exacto que usa el mercado para un artículo |
| **Libro de órdenes** | La tabla en vivo de órdenes de compra y anuncios de venta de un artículo |
| **Logro protegido** | Uno que solo el servidor del juego puede fijar; ningún cliente puede |
| **Venta realizada** | Una transacción completada, frente a un anuncio activo |
| **Esquema** | La definición que hace Steam de los logros y estadísticas de un juego |
| **Token de sesión** | La credencial que te mantiene con la sesión iniciada. Trátala como una contraseña |
| **Tc** | Tiempo de completado al 100%: horas para terminar un juego con todos sus logros |

---

<div align="center">

[Volver al README](./README_ES.md) · [Informar de un fallo](https://github.com/Miabeyefendi/SteamEdge/issues/new?template=bug_report.yml)

</div>
