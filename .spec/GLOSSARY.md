# SPRR glossary

The shared language of this app. The base app (REQ-001) owns the terms under **Platform**. Every later requirement reuses them: never coin a synonym for a platform concept. `/grill` adds product terms as they are resolved.

## Platform

**Workspace**:
The isolation boundary for all business data; every tenant-scoped record belongs to exactly one **Workspace**. Stored as `tenants`.
_Avoid_: Tenant (in UI copy), Organization, Organisation, Company

**User**:
A person who can sign in. One **User** can be a **Member** of many **Workspaces**. Stored as `users`.
_Avoid_: Account (for a person), Login, Profile (as the entity)

**Member**:
A **User**'s membership in one **Workspace**, carrying one or more **Roles**. Stored as `memberships` + `membership_roles`.
_Avoid_: Team member, Seat, Collaborator, Workspace user

**Invite**:
A pending, expiring offer for an email address to become a **Member** with preset **Roles**. Stored as `invites`.
_Avoid_: Invitation, Guest invite

**Role**:
A named set of per-module permissions and scopes (all or own records) within a **Workspace**. **Tenant Admin** is built in. Stored as `roles` + `role_permissions`.
_Avoid_: Group, Permission set, Profile

**Module**:
A permission unit (for example `jobs`, `audit`); each new product area registers one. Stored as `modules`.
_Avoid_: Feature flag, App

**Tenant Admin**:
The built-in **Role** with full control of one **Workspace**; its creator receives it.
_Avoid_: Owner, Workspace admin

**Platform Superadmin**:
A **User** with platform authority across **Workspaces**, such as identity provider setup.
_Avoid_: Root, System admin

**API key**:
A secret bound to one **Role** in one **Workspace** for automation; shown once.
_Avoid_: Token, Integration key

**Job**:
A durable unit of background work with attempts and checkpoints; a **Schedule** can enqueue it. Stored as `jobs`.
_Avoid_: Task (for background work), Worker run

**Schedule**:
A cron rule that enqueues a **Job** type in one **Workspace**. Stored as `job_schedules`.
_Avoid_: Recurring task, Timer

**File**:
An uploaded binary with metadata, scoped to a **Workspace**. Stored as `files`.
_Avoid_: Attachment, Upload, Document (for raw uploads)

**Audit record**:
An immutable, attributable entry of who did what to which resource and when, in the **Audit trail**. Stored as `audit_logs` (`platform_auth_audit` for platform actions).
_Avoid_: Activity log, Activity entry, Activity event, History, Event log

**Email outbox**:
The durable queue of outgoing emails, delivered by the worker. Stored as `email_outbox`.
_Avoid_: Mailer queue

## Product

Terms added by `/grill`, one requirement at a time. Same format as above; "Stored as" names the planned or built table.
