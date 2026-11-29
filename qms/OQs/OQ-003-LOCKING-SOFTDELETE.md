# Operational Qualification: Optimistic Locking & Soft Deletion (OQ-003)

---
oq_id: "OQ-003"
title: "Optimistic Concurrency Control (ETag/Version) and Compliant Soft Deletion"
status: "QUALIFIED"
category: "HARD_BLOCKER"
created_date: "2026-11-21"
owner: "SPRR Verification Suite"
---

## 1. Qualification Item
Verify that concurrent updates are governed by optimistic locking using the `version` column and `If-Match` / version body fields (returning `409 Conflict` on concurrent modifications), and that deletions flag rows as `is_deleted = true` without physical disk purging, preserving the regulatory audit trail.

## 2. Linked Specifications & Requirements
- **User Story**: `US-002`
- **Requirements**: `FR-002`, `ADR-003`, `ADR-004`
- **QMS Rules**: `QMS-RULE-001` (ALCOA+ Enduring Records), `QMS-RULE-002` (GxP Audit Trail)

## 3. Test Cases & Verification Gate
- **Test Case 1**: `test_auth_and_scoped_items_crud` (Item updated with version 1 advances to version 2).
- **Test Case 2**: Stale update with version 1 against an item at version 2 returns `409 Conflict`.
- **Test Case 3**: Soft-deleted item returns `200 OK` on delete, subsequent `GET` queries return `404 Not Found`, database row retains `is_deleted = true`.

## 4. Operational Sign-off
- **Verification Method**: Ephemeral PostgreSQL on tmpfs integration test.
- **Status**: PASSED.
