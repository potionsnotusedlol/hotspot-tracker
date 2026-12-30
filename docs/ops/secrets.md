# Secrets policy

Secrets never go into git, logs, issues, PR comments or AI assistants (NFR-SEC-02). Use placeholders such as `<TOKEN>` in examples.

## Where secrets live

| Environment | Storage |
|---|---|
| Local development | One `.env` file for the whole repository: `ops/compose/.env`, ignored by git. All compose profiles read it; `ops/compose/.env.example` lists the variables with placeholder values |
| GitHub Actions | Repository secrets or Environments, read through `${{ secrets.NAME }}` |
| Stand | Environment variables on the host, readable only by the deploy user |

## Known secrets

| Secret | Used by | Local | CI | Stand |
|---|---|---|---|---|
| PostgreSQL passwords (superuser, migration role, application role) | Database, server | yes | no: the placeholders of `.env.example` for a throwaway database | yes |
| JWT signing keys | Server | yes | no | yes |
| `TELEGRAM_BOT_TOKEN` | Telegram bot of the server | test bot only | no: tests use a local stand-in | yes |
| `BOT_TOKEN` | Demo bot in `tgbot/` | test bot only | no | no |
| LLM provider API key | Chat bot | own key if needed | no: tests use a fake model | yes |
| OAuth client secret | Server | if needed | no | yes |
| `MAIL_PASSWORD` | Server, SMTP relay | only for a test relay | no: tests use a local SMTP server | when SMTP is enabled |
| `SONAR_TOKEN` | SonarCloud | no | yes | no |
| Android signing key and passwords | Release build | no | yes | no |

Add a new secret to this table and to `ops/compose/.env.example`, with a placeholder value. Do not add other `.env.example` files.

## Recovery email (SMTP)

- Set `MAIL_HOST`, `MAIL_PORT` (usually `587`), `MAIL_USERNAME`,
  `MAIL_PASSWORD` and `MAIL_FROM` to a mailbox the relay accepts as sender.
  Compose passes these variables to the `app` service. When running the server without Compose, set
  them in the server process environment.
- SMTP authentication and required STARTTLS are on by default. For implicit TLS on port `465`,
  set `MAIL_SSL=true`, `MAIL_STARTTLS=false` and `MAIL_PORT=465`. Only for an isolated local
  SMTP test sink without credentials, set `MAIL_AUTH=false` and `MAIL_STARTTLS=false`.
- Leave `MAIL_HOST` empty to keep the logging fallback. It records only the message kind,
  never addresses, credentials or tokens. Do not require email verification until the relay has
  been configured and tested.
- Verify with a test address you control: register, read the confirmation token from the email
  and POST it as `token` to `/api/v1/auth/email/verify`. Then POST the address to
  `/api/v1/auth/password/forgot` and use the new token and password at `/api/v1/auth/password/reset`.
  Check that a password-change notice arrives without a token. Do not paste tokens into logs or issue comments.
- Delivery is best-effort. The worker sends only after the token transaction commits. The queue is
  bounded and in memory; messages are not retained across restarts. Relay errors or a full queue
  are logged without message content and do not change HTTP responses. If delivery fails, check
  the relay and request a new reset email (subject to the account's limit).

## Rules

- Each person uses their own local values and test bot. Don't share production values in chats.
- Grant CI workflows only the secrets they need. Pull requests from forks don't receive repository secrets.
- Keep GitHub secret scanning and push protection enabled.

## If a secret leaks

1. **Revoke or rotate it first.** For a Telegram token: `/revoke` in @BotFather.
2. Replace the value everywhere it is used.
3. Remove it from the branch, and tell the repository owner and the team.

Deleting the file is not enough: the value stays in git history, and a public repository can be copied within minutes. Only rotation makes a leaked secret useless.
