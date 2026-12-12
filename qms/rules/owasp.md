# OWASP Top 10 Web Security Standards (QMS-RULE-004)

All code in this repository enforces standard OWASP Top 10 web application defenses:

## 1. Injection Prevention (A03:2021)
- **Zero raw SQL concatenation**: All database queries must use parameterized statements or `dbmr` Query builders.
- Dynamic table names and column names must be checked against an explicit allowlist.

## 2. Broken Authentication & Session Management (A07:2021)
- Passwords must be hashed using **Argon2id** with high-entropy salts. Plaintext passwords never reach storage or logs.
- Session IDs must use cryptographically secure UUID v4 tokens with a 7-day maximum TTL.
- Session tokens must be stored in PostgreSQL; distributed rate-limit counters must be stored in Redis.
- Cookies must carry `HttpOnly; SameSite=Lax; Secure` flags (in production).

## 3. Broken Access Control & Tenancy (A01:2021)
- Row-level multitenant scopes (`require_scope(["tenant_id"])`) must be enforced at the model layer.
- RBAC roles (`admin`, `manager`, `user`, `viewer`) must be validated via middleware on privileged endpoints.
- Viewers are prohibited from write verbs (`POST`, `PUT`, `PATCH`, `DELETE` return `403 Forbidden`).

## 4. Security Headers (A05:2021)
All HTTP responses must carry:
- `Strict-Transport-Security: max-age=31536000; includeSubDomains`
- `Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; img-src 'self' data: https:;`
- `X-Content-Type-Options: nosniff`
- `X-Frame-Options: DENY`
- `Referrer-Policy: strict-origin-when-cross-origin`
- `Permissions-Policy: camera=(), microphone=(), geolocation=()`

## 5. Rate Limiting & DoS Protection (A04:2021)
- Sliding-window rate limiting (100 requests per minute per IP / token).
- Returns `429 Too Many Requests` with `Retry-After` header when threshold is exceeded.
