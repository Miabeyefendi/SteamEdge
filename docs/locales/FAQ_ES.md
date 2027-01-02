[← Volver al README](./README_ES.md)

# ❓ Preguntas frecuentes

<details>
<summary><b>¿Necesito el cliente de Steam abierto?</b></summary>

No. SteamEdge habla directamente el protocolo de red de Steam. El cliente nunca se abre, y tenerlo abierto no cambia nada.

</details>

<details>
<summary><b>¿Pueden banearme la cuenta?</b></summary>

Dejar juegos en marcha y desbloquear logros por el protocolo es lo que hacen muchas herramientas, y Valve nunca se ha pronunciado públicamente al respecto. Eso no significa que sea seguro. Lo ejecutas bajo tu propio riesgo. Lee el [descargo de responsabilidad](./README_ES.md#descargo-de-responsabilidad) antes de decidir.

</details>

<details>
<summary><b>¿Por qué no se convierten los precios a mi moneda?</b></summary>

Ya están en ella. Los precios llegan de Steam en la moneda de tu cartera y se muestran tal cual. Convertirlos significaría inventar un tipo de cambio, y un número inventado es peor que ninguno.

</details>

<details>
<summary><b>Un logro no se desbloquea, ¿por qué?</b></summary>

Algunos logros los escribe el servidor del juego, no el cliente, y Steam no permite que ningún cliente los toque. SteamEdge los detecta en el esquema y los omite en vez de fallar una y otra vez. Unos pocos juegos tampoco guardan estadísticas por este protocolo; en ese caso verás `0 / N` y no hay nada que hacer.

</details>

<details>
<summary><b>Dejó de funcionar tras una actualización, ¿ahora qué?</b></summary>

**Actualizar ahora** conserva `settings/`, `cache/` y `logs/` y sustituye el resto, así que no hace falta nada más. Si actualizaste a mano, asegúrate de haber extraído la nueva versión en una carpeta nueva y vacía, copiando solo `settings/`; extraer encima de la carpeta antigua mezcla archivos de dos versiones y la app lo avisa al arrancar. Mira primero la [sección de resolución de problemas](./TUTORIAL_ES.md#-resolución-de-problemas) de la guía, y luego los registros de la carpeta `logs/`. Si sigue roto, abre un informe de error y adjunta esos registros.

</details>

<details>
<summary><b>¿Cómo obtengo una corrección publicada en la misma versión 5.0.0?</b></summary>

Las correcciones de la 5.0.0 se publican en la misma versión 5.0.0, sin número nuevo, así que **Actualizar ahora** no las ofrece. Las notas de la versión las enumeran como Update 1, Update 2, etc. Para obtener una, descarga de nuevo los archivos desde la [página de versiones](https://github.com/Miabeyefendi/SteamEdge/releases/tag/5.0.0): ejecuta el Setup sobre la copia instalada, o extrae el archivo portátil en una carpeta nueva y vacía y copia `settings/` en ella.

</details>

<details>
<summary><b>¿Puedo usarla en un monitor vertical o en una pantalla auxiliar pequeña?</b></summary>

Sí. Elige una proporción en Ajustes > General > Forma de la ventana: 3:4 para un monitor vertical, 9:16 para una pantalla del tamaño de un teléfono. En una ventana estrecha las páginas se apilan y el texto conserva su tamaño real hasta los 640 píxeles de ancho; por debajo se escala toda la página.

</details>
