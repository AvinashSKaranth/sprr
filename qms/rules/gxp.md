# GxP Software Quality & Validation Standards (QMS-RULE-002)

This repository adheres to Good Practice (GxP / GAMP 5) software validation principles:

## 1. Change Management & Verification
- No direct mutations to production database schemas or live code.
- Every schema change must have an associated, versioned migration in `backend/src/db/migrations/`.
- Every functional change must trace back to a documented Change Request in `qms/CRs/` and a user story in the corresponding requirement folder under `.spec/`.

## 2. Traceability Matrix
Every delivered feature must maintain a bidirectional traceability chain:
```
Requirement (BRD / FR-xxx) 
  ↳ User Story (US-xxx) [Good Cases, Bad Cases, Default Behavior]
    ↳ Module Ticket (MOD-xxx)
      ↳ Source Code Changes
        ↳ Automated Test Suite (Unit + Integration + E2E)
          ↳ Audit Log & Release Note
```

## 3. Electronic Records & Auditability
- Any delete operation on business entities must be soft (`is_deleted = 1 / true`).
- Core business events emit an immutable record into `audit_logs`.
- Sensitive fields (passwords, tokens, encryption keys) are masked or omitted from audit records.
