# Account recovery request limits

The API instances share Redis for the recovery limits. Each limit is a rolling window per client IP and operation:

| Route | Requests | Window |
|---|---:|---|
| `POST /api/v1/auth/email/verify` | 30 | 15 minutes |
| `POST /api/v1/auth/password/forgot` | 10 | 1 hour |
| `POST /api/v1/auth/password/reset` | 30 | 15 minutes |

Invalid bodies count. A request over the limit returns `429 rate-limit` with `Retry-After` in seconds. The limit of
three reset emails per account per hour is separate. If Redis cannot be reached, the recovery endpoints fail closed
rather than accepting unmetered requests. This is an intentional exception to NFR-REL-02: that requirement asks the
API to degrade instead of failing, but an unmetered fallback here would allow mail flooding and token guessing.

The limiter counts requests against the address of the connected peer and ignores `X-Forwarded-For`, because a client
could set it to get a fresh window. Behind a reverse proxy, restrict direct access to the application, have the proxy
append the client address to the header and list the proxy in `TRUSTED_PROXIES` (addresses or CIDR blocks, comma
separated). The client is then the rightmost address of the header that is not a trusted proxy. Do not list arbitrary
peers. Without the setting, requests forwarded through the same proxy share its limit.
