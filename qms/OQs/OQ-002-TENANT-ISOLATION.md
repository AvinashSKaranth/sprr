# Operational Qualification: Multi-Tenant Row-Level Security Scopes (OQ-002)

---
oq_id: "OQ-002"
title: "Multi-Tenant Isolation and Fail-Closed Row-Level Scopes"
status: "QUALIFIED"
category: "HARD_BLOCKER"
created_date: "2026-11-21"
owner: "SPRR Verification Suite"
---

## 1. Qualification Item
Verify that all workspace resources (e.g. `items`, `audit_logs`) are strictly partitioned by tenant ID using `dbmr` row-level scopes (`Scope::new([("tenant_id", json!(t))])`), ensuring that no tenant can inspect, modify, or delete another tenant's records under any condition.

## 2. Linked Specifications & Requirements
- **User Story**: `US-002`, `US-003`
- **Requirements**: `FR-002`, `ADR-002`
- **QMS Rules**: `QMS-RULE-001` (ALCOA+ Segregation of Data), `QMS-RULE-004` (OWASP BOLA Prevention)

## 3. Test Cases & Verification Gate
- **Test Case 1**: `test_auth_and_scoped_items_crud` (Tenant A creates items; Tenant B queries `/api/items` and receives `0` items).
- **Test Case 2**: Cross-tenant direct ID lookups (`GET /api/items/:id`) across tenant boundaries return `404 Not Found` rather than exposing row existence.
- **Test Case 3**: `test_tenant_management_and_switch` (Switching tenant context dynamically switches row isolation).

## 4. Operational Sign-off
- **Verification Method**: Ephemeral PostgreSQL on tmpfs integration test.
- **Status**: PASSED.
