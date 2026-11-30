# Taxonomy v0 dry run (Patch 03, step 7)

**Status: not done yet.** This is the sheet for the dry run. The acceptance item "A dry-run coder gave feedback, and you recorded it" stays unticked until the feedback table at the bottom is filled in by a real person.

## How to run it

1. Pick one friend or Kamanau contact. Do not tell them what the "right" coding is.
2. Give them the made-up case below (English or Spanish) and a printed table of the axes with each term's label and definition, taken from `taxonomy/v0/axes/`. Run `cargo run -- taxonomy validate` first so you know the files are sound.
3. Start a timer. Ask them to pick values on each axis and say aloud anything they hesitate over.
4. Stop at five minutes and note how far they got. The target is: all ten axes in under five minutes.
5. Record the feedback in the table. Do not fix terms during the session.

The case is **entirely invented**. Company, product and facts do not refer to any real person or business. Do not replace it with a real case; real cases are Patch 04 and use public sources only.

## The made-up case (English)

*Lumina Focus* is a fictional company selling a headband that measures brain activity (EEG) to help people concentrate while studying. A 15-year-old buys one with pocket money and sets up an account by tapping "I agree" on a single screen that covers the terms of service and the privacy policy together. Without the account, the app only works for ten minutes a day. The company's policy says it may use "anonymous" recordings to train its focus-scoring model and share summaries with advertising partners.

A journalist later shows that a recording could be matched back to a user by combining it with the account's app-usage times. The company's response says all data are anonymous and refuses a deletion request from the user's parent, saying the data are "statistical". The family has sent the request in writing and has not filed anything in court. No law is mentioned in the news report.

## El caso inventado (español)

*Lumina Focus* es una empresa ficticia que vende una diadema que mide la actividad cerebral (EEG) para ayudar a concentrarse al estudiar. Un joven de 15 años compra una con su mesada y crea una cuenta tocando «Acepto» en una sola pantalla que reúne los términos del servicio y la política de privacidad. Sin la cuenta, la aplicación solo funciona diez minutos al día. La política de la empresa dice que puede usar grabaciones «anónimas» para entrenar su modelo de puntaje de concentración y compartir resúmenes con socios publicitarios.

Más tarde, un periodista muestra que una grabación podía vincularse con un usuario al combinarla con los horarios de uso de la aplicación de la cuenta. La respuesta de la empresa dice que todos los datos son anónimos y rechaza una solicitud de eliminación del padre del usuario, diciendo que los datos son «estadísticos». La familia envió la solicitud por escrito y no ha presentado nada ante un tribunal. La nota periodística no menciona ninguna ley.

## Coding sheet

| Axis | Value(s) the coder chose | Hesitated? | Missing term? |
|---|---|---|---|
| `data_layer` | | | |
| `permanence` | | | |
| `context` | | | |
| `affected_group` | | | |
| `right_affected` | | | |
| `harm_type` | | | |
| `harm_status` | | | |
| `consent_quality` | | | |
| `regime` | | | |
| `remedy_status` | | | |

Time taken: ______  Axes finished in five minutes: ______

## Feedback record (fill in after the session)

| Date | Coder (role only, no name) | Language | Confusing terms | Terms they wanted that do not exist | Changes to make |
|---|---|---|---|---|---|
| | | | | | |

## Things the author expects to be confusing (not feedback)

Written while building v0, to compare with what the coder actually says. These are guesses, not results.

- This case needs more than one value on `harm_type`, `consent_quality`, `right_affected` and `data_layer`. The patch guides say one value per axis; see question 23 in `docs/open-questions-for-kamanau.md`.
- `unauthorized_reuse` and `purpose_creep` (the model training and the advertising summaries) are hard to tell apart.
- `consent_quality`: the single "I agree" screen is both `bundled_in_terms` and `conditioned_on_service`; the ten-minute limit is what makes it conditioned.
- `affected_group`: a 15-year-old buyer who creates their own account is a `minor`, and the parent's request may matter for `guardian_consent_missing`. The case does not say whether a parent agreed, so `unclear` may be the honest value.
- `regime` is "none cited" here. The id `none_applicable` reads like a legal conclusion although the definition says it is not.
