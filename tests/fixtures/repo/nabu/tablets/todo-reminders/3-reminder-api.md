# Blueprint todo-reminders-3

## Decisions

- **Module `reminder-api`** at `server/src/reminder-api/` — controller for `POST`, `GET`, `PATCH`, `DELETE` under `/todos/:todoId/reminders`; imports `RemindersModule`, `ReminderDeliveryModule`, `TodosModule`.
- **Create flow** — `ReminderApiService.create(todoId, input)`:
  1. Check todo access (auth done in controller first).
  2. Parse local time + zone; reject times in the past.
  3. `ReminderScheduleService.create` from slice 1.
  4. If `sendTest` is set, call `ReminderDeliveryService.sendNow` from slice 2.
  5. Map to response DTO; return.
- **Input shape** — `{ at: "2026-10-24T09:00", timeZone: "Europe/Prague", sendTest?: boolean }`. The client sends local time; the server converts.
- **Snooze is PATCH** — `PATCH /todos/:todoId/reminders/:reminderId` with a new `at`. Only `pending` reminders can be snoozed.
- **Auth** — Owner or editor of the list may write; viewers may only GET (404 if no access).
- **No admin routes here** — scanner admin stays in slice 1.
- **Cancel is DELETE** — Sets `state = cancelled`; the row stays for history.
- **Pending only on GET** — GET lists `pending` reminders ordered by `fireAt`.
- **Validation** — Zod at the boundary; unknown time zone → 400.
- **Todo deleted** — All its pending reminders are cancelled in the same transaction.
- **Rate model** — No per-user limit in v1 (out of scope).
- **Response times** — `fireAt` in UTC only in v1.

## Flow

1. `POST /todos/:todoId/reminders` → auth
2. Parse and validate input
3. If time in the past → 400
4. Create the reminder (slice 1); optional test send (slice 2)
5. Build `ReminderResponseDto` → return 201
6. `GET` → list pending reminders for the todo or 404

## Contracts

- [x] `POST` with a future time returns 201 and a pending reminder. A past time or an unknown zone returns 400.
- [x] `PATCH` on a claimed reminder returns 409.
- [x] `DELETE` cancels the reminder, and `GET` no longer lists it.
- [x] Deleting the todo cancels its pending reminders.

## Completion gates
- [x] Use skill `nabu-verify` and follow verbatim. Cannot be skipped or made up.
- [x] `## Out of scope` holds the follow-up work. Items already done are removed.

## Boundaries

- **In scope:** Reminder API service, controller, DTOs/Zod, snooze, cancel, cascade on todo delete, composite tests (create, past time, bad zone, snooze, cancel, viewer access, test send).
- **Out of scope:** Reminder history UI, recurring reminders, snooze presets, bulk endpoints, local time on the response.
- **Depends on:** `ReminderScheduleService.create`, `ReminderScheduleService.findDue`, `ReminderDeliveryService.sendNow`.

## Out of scope

- Sent reminder retention. Deferred: history API not in v1; acceptable table growth until operator feedback.
- POST idempotency. Deferred: v1 accepts duplicates; clients can debounce.
- Live scanner state in the response. Deferred: in-process status is enough for single-instance v1; slice 1 blueprint documents the multi-instance caveat.
- Partial success on bulk create. Deferred: simpler failure contract for v1; all-or-nothing specified in spec.
- Snooze presets. Deferred: stack v1 takes an explicit time so clients own the presets.
- Local time on the response. Deferred: Clients format time themselves in v1.
- Reminder count cap per todo. Deferred: until real usage data exists.
- POST rate limiting. Deferred: v1 relies on auth + the delivery cap item; add when abuse data warrants.
- Bulk snooze. Deferred: single snooze is enough for v1.
- Web reminder picker. Deferred: stack v1 is the JSON API; the mobile app ships the picker first.

## Gotchas

- **Snooze a claimed reminder** — A reminder the scanner already claimed cannot be snoozed; return 409.
- **Past time check** — Compare in UTC after conversion, not on the raw local string.
- **Shared lists** — Editors can add reminders, but delivery goes to the reminder's creator only.
- **Test send** — `sendTest` must not change the reminder state.
- **Cascade** — Cancel reminders in the same transaction as the todo delete, or the scanner may fire one in between.
- **Large reminder lists** — Many reminders ⇒ long GET; acceptable v1; cap deferred, see Out of scope.
