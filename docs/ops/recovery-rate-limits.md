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

The limiter reads the client address resolved by the servlet container, not the `X-Forwarded-For` header directly.
On the stand, restrict direct access to the application, have the ingress replace forwarded headers supplied by clients,
and configure Tomcat to accept them only from the actual ingress (`server.forward-headers-strategy=native`,
`server.tomcat.remoteip.internal-proxies`). Do not enable forwarded headers from arbitrary peers. Without trusted
proxy configuration, requests forwarded through the same proxy share its limit.
