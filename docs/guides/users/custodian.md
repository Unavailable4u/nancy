<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Custodian / Persona custodia

> Draft, unreviewed. / Borrador sin revisar. [All guides / Todas las guías](README.md)

## English

You hold a copy of the KEK, the master key. **There are two of you, so that no single person can lose it or be the only one who has it.**

**Your duties**
- Keep your medium apart from the key store, the payload store and all their backups. Never photograph, print, send or upload the key.
- Take part in the quarterly [escrow check and restore drill](../../operations/backups-and-restore.md#restore-drill) and the [rotation](../../operations/key-management.md#rotating-the-kek).
- Purge old key store backups and check that the purge ran.
- **Before you shred: ask whether a legal hold applies.** Nancy does not check.
- After any restore, run `nancy shred replay` before anything else.
- Read overrides monthly with `nancy promote audit`, and follow up every problem it reports.

**Shredding one record**
```bash
nancy shred record LEDGER --keystore KS --payloads PL --kek KEK --record-id <case-id>:<seq>
```
This destroys the record's key, salt and ciphertext and writes it in the ledger. Call it crypto-shredding. Do not tell anyone it is deletion in law, and remember that copies elsewhere are not reached.

**If your medium is lost or may have been seen**, tell the maintainer and the lawyer the same day: [incident response](../../operations/incident-response.md#a-kek-may-have-been-seen).

**If you may be ordered to use the key**, talk to the lawyer. Do not promise anyone that you cannot be compelled.

## Español

Usted tiene una copia de la clave maestra (KEK). **Son dos personas custodias, para que ninguna pueda perderla sola ni ser la única que la tiene.**

**Sus tareas**
- Guarde su soporte separado del almacén de claves, del almacén de contenidos y de todas sus copias de respaldo. Nunca fotografíe, imprima, envíe ni suba la clave.
- Participe en la comprobación trimestral de la copia de resguardo, en el ensayo de restauración y en la rotación de la clave.
- Elimine las copias antiguas del almacén de claves y compruebe que la eliminación se hizo.
- **Antes de destruir una clave: pregunte si existe un deber de conservación.** Nancy no lo comprueba.
- Después de cualquier restauración, ejecute `nancy shred replay` antes que nada.
- Revise cada mes las excepciones con `nancy promote audit` y dé seguimiento a cada problema que informe.

**Destruir un registro** (comando en la sección en inglés). Se destruyen la clave, la sal y el texto cifrado del registro, y queda anotado. Llámelo destrucción criptográfica. No diga que es un borrado ante la ley, y recuerde que las copias en otras partes no se alcanzan.

**Si pierde su soporte o alguien pudo verlo**, avise el mismo día a quien mantiene el sistema y a la abogada o el abogado.

**Si podrían ordenarle usar la clave**, hable con la abogada o el abogado. No prometa a nadie que no pueden obligarle.
