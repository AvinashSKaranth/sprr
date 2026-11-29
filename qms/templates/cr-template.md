# Change Request Template (QMS-TMP-002)

---
cr_id: "CR-{{NUMBER}}"
title: "{{TITLE}}"
status: "DRAFT | REVIEW | APPROVED | IMPLEMENTED | CLOSED"
requested_by: "{{AUTHOR}}"
date_created: "{{YYYY-MM-DD}}"
target_release: "v{{VERSION}}"
---

## 1. Description & Business Justification
- **What is changing?** {{Summary}}
- **Why is it needed?** {{Business / technical rationale}}

## 2. Impact & Risk Assessment
- **Affected Modules:** `backend/src/modules/{{module}}`, `frontend/src/{{component}}`
- **Database Schema Impact:** {{New tables / altered columns / backward compatibility}}
- **Data Integrity / ALCOA Risk:** Low / Medium / High
- **Risk Mitigation:** {{Measures taken, rollback plan, tests required}}

## 3. Scope of Superseded & Obsolete Artifacts
- **Superseded Stories:** `US-{{OLD}}` (marked as superseded by `US-{{NEW}}`)
- **Resolved OQs:** `OQ-{{ID}}` (marked closed with justification)

## 4. Verification & Testing Requirements
- [ ] Unit tests added covering all Good, Bad, and Default cases
- [ ] Integration tests verify tenant isolation and optimistic locking
- [ ] Security headers and rate limits confirmed passing
- [ ] Coverage maintained >95%
