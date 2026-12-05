<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Lawyer / Abogada o abogado

> Draft, unreviewed, and **not legal advice**: it lists what the software does so that you can give the advice. / Borrador sin revisar; **no es asesoría legal**: describe lo que hace el programa para que usted pueda darla. [All guides / Todas las guías](README.md)

## English

**What only you can decide** ([open questions](../../open-questions-for-kamanau.md))
- Whether and when records under a duty to preserve may be shredded (Q17). Nancy has no hold feature.
- Whether crypto-shredding is deletion (Q7), what evidence of deletion counts (Q9), how a time-stamp weighs (Q10, Q39).
- Retention and destruction periods (Q15, Q66), notices after an incident (Q20).
- Every row of the [regime map](../regime-map.md) before it is published. None has been reviewed.

**What the tools can show**

| Tool | Shows | Does not show |
|---|---|---|
| Ledger with anchors | Anchored entries were not removed or changed since an outside time-stamp | That an entry is true, or who wrote it |
| A file receipt | A file existed by a time | Authorship, truth, or when it was made |
| A shred entry | Nancy recorded destroying a record's key and ciphertext | That no copy exists |
| A company's attestation | What the company states | That the data is gone. Say "attested", and "challenged" if checked |

The deletion-evidence protocol (orders, attestations, deadlines) is **not built**.

**In an incident** you are told first, and you decide about holds and notices: [incident response](../../operations/incident-response.md).

## Español

**Lo que solo usted puede decidir**
- Si pueden destruirse, y cuándo, registros sujetos a un deber de conservación (pregunta 17). Nancy no tiene una función de retención legal.
- Si la destrucción criptográfica es un borrado (7), qué prueba de borrado vale (9), cuánto pesa un sello de tiempo (10, 39).
- Los plazos de conservación y destrucción (15, 66) y los avisos tras un incidente (20).
- Cada fila del mapa regulatorio antes de publicarla. Ninguna ha sido revisada.

**Qué pueden mostrar las herramientas**

| Herramienta | Muestra | No muestra |
|---|---|---|
| Registro con anclajes | Que las entradas ancladas no se quitaron ni cambiaron desde un sello externo | Que una entrada sea verdadera, ni quién la escribió |
| Recibo de un archivo | Que el archivo existía a cierta hora | Autoría, veracidad ni fecha de creación |
| Anotación de destrucción | Que Nancy anotó haber destruido la clave y el texto cifrado | Que no exista ninguna copia |
| Declaración de una empresa | Lo que la empresa afirma | Que los datos ya no existan. Diga «declarado», y «puesto a prueba» si se comprobó |

El protocolo de evidencia de borrado (órdenes, declaraciones, plazos) **no está construido**.

**Ante un incidente** a usted se le avisa primero, y usted decide sobre la conservación y las notificaciones.
