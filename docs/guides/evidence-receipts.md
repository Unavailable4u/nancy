# Evidence receipts / Recibos de evidencia

**English first, then Spanish (Español más abajo).**

> **Review status.** Written for people who are not technical. **No non-technical reader has reviewed it yet** (Patch 14 acceptance box 3). The Spanish was written by an AI assistant and has **not** been read by a native speaker or a lawyer. Treat both as drafts. Anyone who reviews it: mark every sentence you had to read twice.

---

# English

## What this is for
You have a file (a photo, a screenshot, a PDF, a recording). Later, someone may ask: *did you already have this on that day?* A **receipt** lets you answer with proof from outside your own computer.

**The file never leaves your computer.** Only a short code made from it does. Nancy does not receive the file, does not keep it and does not write down its name.

## Two ideas

**1. A hash is a fingerprint of a file.**
A program reads the file and produces a code of 64 letters and digits, for example `94123a0c616ed331…`. Two properties matter:
- The same file always gives the same code.
- Change **one letter, one pixel, one comma** and the code is completely different.
- The code cannot be turned back into the file.

**2. A receipt is a fingerprint with a stamp from someone else.**
An outside service (a time-stamping authority, or the Bitcoin network through OpenTimestamps) receives *only the code* and answers, in effect: "I saw this code at this time." You keep the answer. That answer is the receipt.

## What a receipt shows, and what it does not

| A receipt **shows** | A receipt **does not show** |
|---|---|
| A file with exactly this fingerprint **existed by** the time on the receipt. | That what is **in** the file is **true**. A lie, stamped, is still a lie. |
| The file you hold now is **the same, byte for byte,** as the one stamped. | **Who made** the file, or who owned it. Anyone can stamp any file they hold. |
| | **When** the file was made. Only that it was there *no later than* the stamp. It may be much older. |
| | That the file is **complete or unedited before** it was stamped. A file edited on Monday and stamped on Tuesday has a Tuesday receipt. |
| | That a court will **accept** it. How much weight it gets is for the court (see "The legal question"). |

In one sentence: **a receipt shows that a file existed by a time. It does not show that the file is true.**

## How to get a receipt
These steps use the `nancy` program on your own computer. If you are not comfortable typing commands, ask someone you trust to sit with you, and keep the original file yourself: they do not need to have it.

1. **Make the fingerprint.**
   ```
   nancy receipt hash my-photo.jpg
   ```
   It prints the 64-character code. It says how many bytes it read, and that the file was not copied or stored.
2. **Ask for a stamp.** Two ways. Pick one (the table below helps).
   - *Time-stamping authority (answer in seconds):*
     ```
     nancy receipt stamp <the code> --method tsa
     ```
     This writes a small request file and shows you one command to send it to the authority you chose. The authority answers with a file ending in `.tsr`. Then:
     ```
     nancy receipt stamp <the code> --method tsa --response answer.tsr --out my-photo.receipt.tsr
     ```
   - *OpenTimestamps (answer in a few hours, no single company to trust):*
     ```
     nancy receipt stamp <the code> --method ots
     ```
     It shows how to run the `ots` program on the file. After a few hours, run `ots upgrade` on the result, then keep it with the same command as above (`--method ots --response … --out my-photo.receipt.ots`).
3. **Keep three things together:** the **file**, the **receipt**, and a note of when you made it. Keep copies in two places. If the file changes by one byte, the receipt stops fitting it.
4. **Check it** (now, and again whenever you need to show it):
   ```
   nancy receipt verify my-photo.receipt.tsr my-photo.jpg
   ```
   It says `MATCH` if the file is the stamped one, and `MISMATCH` (and stops with an error) if it is not.

Nancy sends nothing over the internet at any point. **You** (or a script you run) do the sending.

| | Time-stamping authority | OpenTimestamps |
|---|---|---|
| Speed | Seconds | A few hours, until it is written into Bitcoin |
| Who you trust | The company running the authority | Nobody in particular, once finished |
| Cost | Depends on the service. Some are free; legally recognised ones are paid | Free |
| Needed to check it fully | The authority's certificate (`--ca-file`) | A Bitcoin node (`ots verify`) |
| The service sees | The code, and your internet address | The code, and your internet address (as any website does) |

## Checking the signature
`nancy receipt verify` on its own checks that **the file matches the receipt**. It then says `signature: NOT CHECKED`, and that is honest: someone who can edit the receipt file could change the date inside it, and only the authority's signature would show that. To check the signature, add the authority's certificate:
```
nancy receipt verify my-photo.receipt.tsr my-photo.jpg --ca-file authority-ca.pem
```
For OpenTimestamps proofs, Nancy checks only the shape of the file. The check that counts is `ots verify`, which needs a Bitcoin node.

## Things to be careful with
- **A short or guessable file is not hidden by its code.** If the file is something someone could guess (a one-line message, a known public document), anyone holding the code can test their guess against it. A receipt for a photo or recording is safe in practice; a receipt for "yes" is not. If in doubt, stamp a copy that is wrapped with something only you know (for example, put the file in a zip together with a text file holding a long random phrase), and keep that exact zip.
- **The stamping service learns that you stamped something at that time**, and, like any website, your internet address. It does not learn what.
- **The receipt can be public.** It contains the code and a time, not the file. Do not put your name or the file's name in it, and Nancy does not.
- **Keep the original file unchanged.** Opening it in some programs and saving it can change its bytes. Work on copies.
- **A free service gives no promise** that it will keep running or that a court will accept it.
- **A pending OpenTimestamps proof is not finished.** Until it has been upgraded, it does not yet show a time.

## The legal question
How a Chilean court would weigh a receipt in a *recurso de protección* (where evidence is weighed by *sana crítica*) is **not known to us yet**. It was asked of Kamanau's lawyers and is **still open** (see `docs/open-questions-for-kamanau.md`, questions 10 and 39). A bill on time-stamping in the electronic-signature law is pending; we have not been able to read its text. Until a lawyer answers: **treat a receipt as supporting evidence you can explain, not as a guarantee.**

---

# Español

> **Estado de la revisión.** Escrito para personas no técnicas. **Todavía no lo ha leído nadie que no sea técnico** y el texto en español **no ha sido revisado por una persona hablante nativa ni por un abogado**. Es un borrador.

## Para qué sirve
Tienes un archivo (una foto, una captura de pantalla, un PDF, una grabación). Más adelante alguien puede preguntar: *¿ya tenías esto ese día?* Un **recibo** te permite responder con una prueba que viene de fuera de tu propio computador.

**El archivo nunca sale de tu computador.** Solo sale un código corto calculado a partir de él. Nancy no recibe el archivo, no lo guarda y no anota su nombre.

## Dos ideas

**1. Un *hash* es la huella de un archivo.**
Un programa lee el archivo y produce un código de 64 letras y números, por ejemplo `94123a0c616ed331…`. Importan tres cosas:
- El mismo archivo siempre da el mismo código.
- Si cambias **una letra, un píxel o una coma**, el código es totalmente distinto.
- El código no permite reconstruir el archivo.

**2. Un recibo es una huella con el sello de un tercero.**
Un servicio externo (una autoridad de sellado de tiempo, o la red Bitcoin mediante OpenTimestamps) recibe *solo el código* y responde, en la práctica: «vi este código a esta hora». Tú guardas esa respuesta. Esa respuesta es el recibo.

## Qué demuestra un recibo y qué no

| Un recibo **demuestra** | Un recibo **no demuestra** |
|---|---|
| Que un archivo con exactamente esta huella **existía a más tardar** a la hora del recibo. | Que lo que **dice** el archivo sea **verdad**. Una mentira sellada sigue siendo mentira. |
| Que el archivo que tienes ahora es **idéntico, byte por byte,** al que se selló. | **Quién hizo** el archivo ni de quién es. Cualquiera puede sellar cualquier archivo que tenga. |
| | **Cuándo se creó** el archivo. Solo que ya estaba *a más tardar* en el momento del sello. Puede ser mucho más antiguo. |
| | Que el archivo esté **completo o sin editar antes** del sello. Un archivo editado el lunes y sellado el martes tiene un recibo del martes. |
| | Que un tribunal lo **acepte**. El peso que se le dé lo decide el tribunal (véase «La pregunta legal»). |

En una frase: **un recibo demuestra que un archivo existía a más tardar en una fecha. No demuestra que el archivo sea verdadero.**

## Cómo obtener un recibo
Estos pasos usan el programa `nancy` en tu propio computador. Si no te sientes cómoda o cómodo escribiendo comandos, pide a alguien de confianza que te acompañe, y guarda tú el archivo original: esa persona no necesita tenerlo.

1. **Crea la huella.**
   ```
   nancy receipt hash mi-foto.jpg
   ```
   Imprime el código de 64 caracteres. Indica cuántos bytes leyó y que el archivo no se copió ni se guardó.
2. **Pide un sello.** Hay dos formas. Elige una (la tabla de más abajo ayuda).
   - *Autoridad de sellado de tiempo (respuesta en segundos):*
     ```
     nancy receipt stamp <el código> --method tsa
     ```
     Escribe un archivo de solicitud y te muestra un comando para enviarlo a la autoridad que elijas. La autoridad responde con un archivo que termina en `.tsr`. Luego:
     ```
     nancy receipt stamp <el código> --method tsa --response respuesta.tsr --out mi-foto.recibo.tsr
     ```
   - *OpenTimestamps (respuesta en unas horas, sin depender de una sola empresa):*
     ```
     nancy receipt stamp <el código> --method ots
     ```
     Te muestra cómo usar el programa `ots` sobre el archivo. Pasadas unas horas, ejecuta `ots upgrade` sobre el resultado y guárdalo con el mismo comando de arriba (`--method ots --response … --out mi-foto.recibo.ots`).
3. **Guarda juntas tres cosas:** el **archivo**, el **recibo** y una nota de cuándo lo hiciste. Haz copias en dos lugares. Si el archivo cambia un solo byte, el recibo deja de corresponderle.
4. **Compruébalo** (ahora, y cada vez que necesites mostrarlo):
   ```
   nancy receipt verify mi-foto.recibo.tsr mi-foto.jpg
   ```
   Dice `MATCH` si el archivo es el que se selló y `MISMATCH` (y termina con error) si no lo es.

Nancy no envía nada por internet en ningún momento. **Tú** (o un script que tú ejecutes) haces el envío.

| | Autoridad de sellado de tiempo | OpenTimestamps |
|---|---|---|
| Rapidez | Segundos | Unas horas, hasta que se escribe en Bitcoin |
| En quién confías | En la empresa que opera la autoridad | En nadie en particular, una vez terminado |
| Costo | Depende del servicio. Algunos son gratuitos; los reconocidos legalmente son de pago | Gratuito |
| Para comprobarlo por completo | El certificado de la autoridad (`--ca-file`) | Un nodo de Bitcoin (`ots verify`) |
| El servicio ve | El código y tu dirección de internet | El código y tu dirección de internet (como cualquier sitio web) |

## Comprobar la firma
`nancy receipt verify` por sí solo comprueba que **el archivo corresponde al recibo**. Después dice `signature: NOT CHECKED` (firma sin comprobar), y es lo correcto: quien pueda editar el archivo del recibo podría cambiar la fecha que lleva dentro, y solo la firma de la autoridad lo delataría. Para comprobar la firma, añade el certificado de la autoridad:
```
nancy receipt verify mi-foto.recibo.tsr mi-foto.jpg --ca-file ca-de-la-autoridad.pem
```
En las pruebas de OpenTimestamps, Nancy solo revisa la forma del archivo. La comprobación que vale es `ots verify`, que necesita un nodo de Bitcoin.

## Cosas a tener en cuenta
- **El código no oculta un archivo corto o adivinable.** Si el archivo es algo que alguien podría adivinar (un mensaje de una línea, un documento público conocido), quien tenga el código puede probar su suposición. Un recibo de una foto o de una grabación es seguro en la práctica; uno de «sí» no lo es. En caso de duda, sella una copia envuelta en algo que solo tú conozcas (por ejemplo, el archivo dentro de un zip junto con un archivo de texto con una frase larga y aleatoria) y guarda ese zip exacto.
- **El servicio de sellado sabe que sellaste algo a esa hora** y, como cualquier sitio web, tu dirección de internet. No sabe qué.
- **El recibo puede ser público.** Contiene el código y una hora, no el archivo. No pongas tu nombre ni el nombre del archivo; Nancy tampoco lo hace.
- **Conserva el archivo original sin cambios.** Abrirlo y guardarlo en algunos programas puede cambiar sus bytes. Trabaja con copias.
- **Un servicio gratuito no promete** que seguirá funcionando ni que un tribunal lo acepte.
- **Una prueba de OpenTimestamps «pendiente» no está terminada.** Mientras no se actualice, todavía no demuestra una hora.

## La pregunta legal
Cómo valoraría un tribunal chileno un recibo en un *recurso de protección* (donde la prueba se aprecia conforme a la *sana crítica*) **todavía no lo sabemos**. Se la planteamos a los abogados de Kamanau y **sigue abierta** (véase `docs/open-questions-for-kamanau.md`, preguntas 10 y 39). Hay un proyecto de ley pendiente sobre sellado de tiempo en la ley de firma electrónica; no hemos podido leer su texto. Mientras un abogado no responda: **considera el recibo como prueba de apoyo que puedes explicar, no como una garantía.**
