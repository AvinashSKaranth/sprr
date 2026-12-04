# Operational Qualification: OpenAPI 3.1 & Health Probes (OQ-006)

---
oq_id: "OQ-006"
title: "Machine-Readable OpenAPI 3.1 Specification and Health Check Probes"
status: "QUALIFIED"
category: "HARD_BLOCKER"
created_date: "2026-11-21"
owner: "SPRR Verification Suite"
---

## 1. Qualification Item
Verify that the server exports a comprehensive, machine-readable OpenAPI 3.1 schema documenting all REST endpoints, parameters, models, and security schemes, and provides low-overhead `/health` probes suitable for Kubernetes liveness/readiness checks.

## 2. Linked Specifications & Requirements
- **User Story**: `US-006`
- **Requirements**: `NFR-003`
- **QMS Rules**: `QMS-RULE-001` (Traceability and Documentation)

## 3. Test Cases & Verification Gate
- **Test Case 1**: `test_health_check` (Queries `/health`, asserts `200 OK` and `{ status: "ok" }`).
- **Test Case 2**: `test_openapi_spec` (Queries `/openapi.json`, asserts `200 OK` and valid JSON document containing `openapi: 3.1.0` with paths for `/api/items`, `/api/tenants`, `/api/audit`).

## 4. Operational Sign-off
- **Verification Method**: Integration test with `oneshot`.
- **Status**: PASSED.
